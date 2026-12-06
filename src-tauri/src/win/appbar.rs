//! Registers our bars as Windows AppBars, so maximized windows stop at
//! their edges, and keeps them in place when the screen, DPI or Explorer
//! changes. Supports several bars (top bar + dock).

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::UI::Shell::{
    DefSubclassProc, SHAppBarMessage, SetWindowSubclass, ABE_BOTTOM, ABE_TOP, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE,
    ABM_SETPOS, ABN_FULLSCREENAPP, ABN_POSCHANGED, APPBARDATA,
};
use windows::Win32::UI::WindowsAndMessaging::{
    RegisterShellHookWindow, RegisterWindowMessageW, SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, WM_APP, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_SETTINGCHANGE,
};

use super::{monitors, native_taskbar};

pub const CALLBACK_MSG: u32 = WM_APP + 0x51;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Edge {
    Top,
    Bottom,
}

/// Sizes in logical pixels (96 DPI). Converted to physical pixels per monitor.
#[derive(Clone, Debug)]
pub struct Layout {
    /// Device name of the monitor (\\.\DISPLAY1 ...).
    pub monitor: String,
    pub edge: Edge,
    /// Height of the visible bar.
    pub bar_height: f64,
    /// Gap between the bar and the screen edges.
    pub margin: f64,
    /// `None` = full width (minus margins). `Some(w)` = centered, `w` wide.
    pub width: Option<f64>,
    /// Distance from the screen edge where this bar's strip starts
    /// (used when a second bar is stacked on the same edge).
    pub offset: f64,
    /// `Some(total)` = reserve `total` from the screen edge as an AppBar so
    /// maximized windows stop there. `None` = another bar reserves for us.
    pub reserve: Option<f64>,
}

static LAYOUTS: Mutex<Vec<(isize, Layout)>> = Mutex::new(Vec::new());
static REGISTERED: Mutex<Vec<isize>> = Mutex::new(Vec::new());
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static SHELL_HOOK: AtomicU32 = AtomicU32::new(0);

fn appbar_data(hwnd: HWND) -> APPBARDATA {
    APPBARDATA {
        cbSize: std::mem::size_of::<APPBARDATA>() as u32,
        hWnd: hwnd,
        uCallbackMessage: CALLBACK_MSG,
        ..Default::default()
    }
}

fn is_registered(hwnd: HWND) -> bool {
    REGISTERED.lock().map(|list| list.contains(&(hwnd.0 as isize))).unwrap_or(false)
}

fn ensure_registered(hwnd: HWND) {
    if is_registered(hwnd) {
        return;
    }
    let mut abd = appbar_data(hwnd);
    unsafe {
        SHAppBarMessage(ABM_NEW, &mut abd);
    }
    if let Ok(mut list) = REGISTERED.lock() {
        list.push(hwnd.0 as isize);
    }
}

fn ensure_unregistered(hwnd: HWND) {
    if !is_registered(hwnd) {
        return;
    }
    let mut abd = appbar_data(hwnd);
    unsafe {
        SHAppBarMessage(ABM_REMOVE, &mut abd);
    }
    if let Ok(mut list) = REGISTERED.lock() {
        list.retain(|raw| *raw != hwnd.0 as isize);
    }
}

/// The bar is going away: give its screen space back.
pub fn remove(hwnd: HWND) {
    ensure_unregistered(hwnd);
    if let Ok(mut layouts) = LAYOUTS.lock() {
        layouts.retain(|(raw, _)| *raw != hwnd.0 as isize);
    }
}

fn remember(hwnd: HWND, layout: Layout) {
    if let Ok(mut layouts) = LAYOUTS.lock() {
        let key = hwnd.0 as isize;
        match layouts.iter_mut().find(|(raw, _)| *raw == key) {
            Some(entry) => entry.1 = layout,
            None => layouts.push((key, layout)),
        }
    }
}

fn layout_of(hwnd: HWND) -> Option<Layout> {
    let key = hwnd.0 as isize;
    LAYOUTS
        .lock()
        .ok()
        .and_then(|layouts| layouts.iter().find(|(raw, _)| *raw == key).map(|(_, layout)| layout.clone()))
}

/// Reserve screen space (if this bar owns the reservation) and place the
/// bar window in its strip. Does not show a hidden bar.
pub fn apply(hwnd: HWND, layout: Layout) {
    remember(hwnd, layout.clone());
    let Some(target) = monitors::find(&layout.monitor).or_else(monitors::primary) else { return };
    let scale = target.scale;
    let px = |logical: f64| (logical * scale).round() as i32;
    let margin = px(layout.margin);
    let own = px(layout.bar_height + layout.margin * 2.0);
    let offset = px(layout.offset);

    // The area our bars use on this edge, measured from the screen edge.
    let mut base = target.rect;
    match layout.reserve {
        Some(total) => {
            ensure_registered(hwnd);
            let thickness = px(total);
            let fix = |rc: &mut RECT| match layout.edge {
                Edge::Top => rc.bottom = rc.top + thickness,
                Edge::Bottom => rc.top = rc.bottom - thickness,
            };
            let mut abd = appbar_data(hwnd);
            abd.uEdge = match layout.edge {
                Edge::Top => ABE_TOP,
                Edge::Bottom => ABE_BOTTOM,
            };
            abd.rc = target.rect;
            fix(&mut abd.rc);
            unsafe {
                SHAppBarMessage(ABM_QUERYPOS, &mut abd);
            }
            // QUERYPOS may move the rect away from other apps' bars; keep our size.
            fix(&mut abd.rc);
            unsafe {
                SHAppBarMessage(ABM_SETPOS, &mut abd);
            }
            base = abd.rc;
        }
        None => ensure_unregistered(hwnd),
    }

    // This bar's own strip inside that area.
    let strip = match layout.edge {
        Edge::Top => RECT { top: base.top + offset, bottom: base.top + offset + own, ..base },
        Edge::Bottom => RECT { top: base.bottom - offset - own, bottom: base.bottom - offset, ..base },
    };
    let strip_width = strip.right - strip.left;
    let (x, width) = match layout.width {
        None => (strip.left + margin, strip_width - margin * 2),
        Some(logical) => {
            let width = px(logical).min(strip_width - margin * 2);
            (strip.left + (strip_width - width) / 2, width)
        }
    };
    let y = strip.top + margin;
    let height = own - margin * 2;
    unsafe {
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), x, y, width, height, SWP_NOACTIVATE);
    }
}

/// Change only the width of a centered bar (the dock grows with its apps).
pub fn set_width(hwnd: HWND, logical_width: f64) {
    if let Some(mut layout) = layout_of(hwnd) {
        layout.width = Some(logical_width);
        apply(hwnd, layout);
    }
}

fn reapply(hwnd: HWND) {
    if let Some(layout) = layout_of(hwnd) {
        apply(hwnd, layout);
    }
}

unsafe extern "system" fn subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    if msg == CALLBACK_MSG {
        match wparam.0 as u32 {
            ABN_POSCHANGED => reapply(hwnd),
            // A game or video went (or left) full screen somewhere.
            ABN_FULLSCREENAPP => super::fullscreen::evaluate(),
            _ => {}
        }
        return LRESULT(0);
    }

    let shell_hook = SHELL_HOOK.load(Ordering::Relaxed);
    if shell_hook != 0 && msg == shell_hook {
        // An app flashes its taskbar button to ask for attention.
        super::windows_tracker::on_shell_hook(wparam.0, lparam.0);
        return LRESULT(0);
    }

    let taskbar_created = TASKBAR_CREATED.load(Ordering::Relaxed);
    if taskbar_created != 0 && msg == taskbar_created && !super::tray_host::is_own_broadcast() {
        // Explorer restarted: it forgot every AppBar. Hide its taskbar again
        // and re-register.
        native_taskbar::rehide();
        if let Ok(mut list) = REGISTERED.lock() {
            list.retain(|raw| *raw != hwnd.0 as isize);
        }
        reapply(hwnd);
    }

    let result = unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };

    if msg == WM_DPICHANGED {
        reapply(hwnd);
    }
    if msg == WM_SETTINGCHANGE && lparam.0 != 0 {
        // Light/dark mode or the accent color changed.
        let text = unsafe { PCWSTR(lparam.0 as *const u16).to_string() }.unwrap_or_default();
        if text == "ImmersiveColorSet" {
            super::on_colors_changed();
        }
    }
    // SPI_SETWORKAREA: the room the bars keep is settled (or changed): the
    // strip beside the dock can be filled now.
    if msg == WM_SETTINGCHANGE && wparam.0 == 0x002F {
        super::shelf::sync_soon();
    }
    if msg == WM_DISPLAYCHANGE {
        // A monitor was added, removed or changed: rebuild the bar set.
        native_taskbar::rehide();
        super::bars::schedule_display_refresh();
    }
    result
}

pub fn install_subclass(hwnd: HWND) {
    unsafe {
        TASKBAR_CREATED.store(RegisterWindowMessageW(w!("TaskbarCreated")), Ordering::Relaxed);
        SHELL_HOOK.store(RegisterWindowMessageW(w!("SHELLHOOK")), Ordering::Relaxed);
        let _ = SetWindowSubclass(hwnd, Some(subclass_proc), 1, 0);
        let _ = RegisterShellHookWindow(hwnd);
    }
}
