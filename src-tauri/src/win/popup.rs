//! One small popup window above (or below) the dock, shared by the live
//! window previews and the app folders. It never takes focus.

use std::sync::atomic::{AtomicIsize, AtomicU8, AtomicUsize, Ordering};
use std::sync::OnceLock;

use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::WindowsAndMessaging::{
    KillTimer, SetTimer, SetWindowPos, ShowWindow, HWND_TOPMOST, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE,
};

use super::{bars, media, thumbs, to_hwnd, tray_host, window_style, windows_tracker};
use crate::config::BarEdge;

pub const LABEL: &str = "popup";

// Preview layout in logical px. The popup page draws the same grid.
const PAD: f64 = 10.0;
const CARD_PAD: f64 = 10.0;
const TITLE: f64 = 26.0;
const TITLE_GAP: f64 = 6.0;
const THUMB_W: f64 = 212.0;
const THUMB_H: f64 = 132.0;
const CARD_GAP: f64 = 8.0;
const MAX_PREVIEWS: usize = 6;
const CARD_W: f64 = CARD_PAD * 2.0 + THUMB_W;
const CARD_H: f64 = CARD_PAD * 2.0 + TITLE + TITLE_GAP + THUMB_H;

// Folder layout in logical px.
const FOLDER_PAD: f64 = 14.0;
const FOLDER_HEADER: f64 = 30.0;
const CELL_W: f64 = 76.0;
const CELL_H: f64 = 84.0;
const CELL_GAP: f64 = 6.0;

static APP: OnceLock<AppHandle> = OnceLock::new();
static HWND_RAW: AtomicIsize = AtomicIsize::new(0);
static HIDE_TIMER: AtomicUsize = AtomicUsize::new(0);
/// 0 = hidden, 1 = previews, 2 = folder, 3 = control center, 4 = tray,
/// 5 = the collapsed top bar's panel, 6 = a name label.
static SHOWING: AtomicU8 = AtomicU8::new(0);

const CONTROL_W: f64 = 360.0;
const CONTROL_H: f64 = 352.0;
const CONTROL_MEDIA_H: f64 = 104.0;

/// Where the control center was opened from, to resize it in place.
static CONTROL_ANCHOR: std::sync::Mutex<Option<(String, f64)>> = std::sync::Mutex::new(None);

fn control_height() -> f64 {
    if media::current().is_some() { CONTROL_H + CONTROL_MEDIA_H } else { CONTROL_H }
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PreviewItem {
    pub hwnd: isize,
    pub title: String,
    pub exe: String,
    pub minimized: bool,
    pub active: bool,
}

#[derive(Serialize, Clone, Debug)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Payload {
    Previews { windows: Vec<PreviewItem>, edge: BarEdge },
    Folder { folder: Value, edge: BarEdge },
    ControlCenter { edge: BarEdge },
    Tray { edge: BarEdge, pinned: Vec<String> },
    Panel { edge: BarEdge },
    Label { edge: BarEdge, text: String },
    None,
}

/// Build the (hidden) popup window once, at startup.
pub fn create(app: &AppHandle) {
    let _ = APP.set(app.clone());
    let app = app.clone();
    std::thread::spawn(move || {
        let built = WebviewWindowBuilder::new(&app, LABEL, WebviewUrl::App("index.html".into()))
            .additional_browser_args(super::BROWSER_ARGS)
            .title("Dockline popup")
            .inner_size(300.0, 200.0)
            .decorations(false)
            .transparent(true)
            .always_on_top(true)
            .skip_taskbar(true)
            .resizable(false)
            .shadow(false)
            .focused(false)
            .visible(false)
            .build();
        if let Ok(window) = built {
            let _ = app.run_on_main_thread(move || setup(window));
        }
    });
}

fn setup(window: WebviewWindow) {
    let Ok(handle) = window.hwnd() else { return };
    let raw = handle.0 as isize;
    window_style::no_activate(to_hwnd(raw));
    window_style::round_corners(to_hwnd(raw));
    HWND_RAW.store(raw, Ordering::SeqCst);
    apply_material(&crate::config::current());
}

/// Real frosted glass behind every pop-up (previews, folders, panels):
/// Windows draws it, the page only tints it. Main thread.
pub fn apply_material(cfg: &crate::config::Config) {
    let Some(app) = APP.get() else { return };
    let Some(window) = app.get_webview_window(LABEL) else { return };
    match cfg.theme.material {
        crate::config::Material::Acrylic => {
            let tint = if super::is_light(cfg) { (246, 245, 250, 130) } else { (16, 17, 20, 90) };
            let _ = window_vibrancy::apply_acrylic(&window, Some(tint));
        }
        crate::config::Material::Solid => {
            let _ = window_vibrancy::clear_acrylic(&window);
        }
    }
}

fn popup_hwnd() -> Option<HWND> {
    let raw = HWND_RAW.load(Ordering::SeqCst);
    (raw != 0).then(|| to_hwnd(raw))
}

fn emit(payload: Payload) {
    if let Some(app) = APP.get() {
        let _ = app.emit("popup", payload);
    }
}

/// Place a popup of `width` x `height` (logical) next to a bar (above it
/// when the bar is at the bottom, below it when at the top), centered on
/// `anchor_x` (px inside the bar window). Returns its scale.
fn place(bar_label: &str, anchor_x: f64, width: f64, height: f64) -> Option<(HWND, f64, BarEdge)> {
    let popup = popup_hwnd()?;
    let (dock, monitor, scale, edge) = bars::bar_geometry(bar_label)?;
    let w = (width * scale).round() as i32;
    let h = (height * scale).round() as i32;
    let gap = (6.0 * scale).round() as i32;
    let center = dock.left + (anchor_x * scale).round() as i32;
    let edge_pad = (8.0 * scale).round() as i32;
    let x = (center - w / 2).clamp(monitor.left + edge_pad, (monitor.right - edge_pad - w).max(monitor.left));
    let y = match edge {
        BarEdge::Bottom => dock.top - h - gap,
        BarEdge::Top => dock.bottom + gap,
    };
    unsafe {
        // Twice: moving to another monitor can change the DPI, and Windows
        // then resizes the window; the second call sets the exact size.
        let _ = SetWindowPos(popup, Some(HWND_TOPMOST), x, y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        let _ = SetWindowPos(popup, Some(HWND_TOPMOST), x, y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    }
    Some((popup, scale, edge))
}

/// Live previews of an app's windows, above its dock icon.
pub fn show_previews(dock_label: &str, anchor_x: f64, hwnds: &[isize]) {
    cancel_hide();
    let snapshot = windows_tracker::current();
    let items: Vec<PreviewItem> = hwnds
        .iter()
        .filter_map(|hwnd| snapshot.windows.iter().find(|w| w.hwnd == *hwnd))
        .take(MAX_PREVIEWS)
        .map(|w| PreviewItem {
            hwnd: w.hwnd,
            title: w.title.clone(),
            exe: w.exe.clone(),
            minimized: w.minimized,
            active: snapshot.active == Some(w.hwnd),
        })
        .collect();
    if items.is_empty() {
        hide();
        return;
    }
    let n = items.len() as f64;
    let width = PAD * 2.0 + n * CARD_W + (n - 1.0) * CARD_GAP;
    let height = PAD * 2.0 + CARD_H;
    let Some((popup, scale, edge)) = place(dock_label, anchor_x, width, height) else { return };

    // Where each live image goes, matching the cards the page draws.
    let px = |logical: f64| (logical * scale).round() as i32;
    let slots: Vec<(HWND, RECT)> = items
        .iter()
        .enumerate()
        .filter(|(_, item)| !item.minimized)
        .map(|(i, item)| {
            let left = PAD + i as f64 * (CARD_W + CARD_GAP) + CARD_PAD;
            let top = PAD + CARD_PAD + TITLE + TITLE_GAP;
            let rect = RECT { left: px(left), top: px(top), right: px(left + THUMB_W), bottom: px(top + THUMB_H) };
            (to_hwnd(item.hwnd), rect)
        })
        .collect();
    emit(Payload::Previews { windows: items, edge });
    thumbs::show(popup, &slots);
    SHOWING.store(1, Ordering::SeqCst);
}

/// The apps inside a dock folder.
pub fn show_folder(dock_label: &str, anchor_x: f64, folder: Value) {
    cancel_hide();
    thumbs::clear();
    let count = folder.get("apps").and_then(Value::as_array).map(Vec::len).unwrap_or(0).max(1);
    let cols = count.min(4) as f64;
    let rows = count.div_ceil(4) as f64;
    let width = FOLDER_PAD * 2.0 + cols * CELL_W + (cols - 1.0) * CELL_GAP;
    let height = FOLDER_PAD * 2.0 + FOLDER_HEADER + rows * CELL_H + (rows - 1.0) * CELL_GAP;
    let edge = bars::bar_geometry(dock_label).map(|g| g.3).unwrap_or(BarEdge::Bottom);
    emit(Payload::Folder { folder, edge });
    place(dock_label, anchor_x, width, height);
    SHOWING.store(2, Ordering::SeqCst);
}

/// Volume, media, network and system at a glance, next to the clicked widget.
/// Clicking the same widget again closes it.
pub fn toggle_control_center(bar_label: &str, anchor_x: f64) {
    if SHOWING.load(Ordering::SeqCst) == 3 {
        hide();
        return;
    }
    cancel_hide();
    thumbs::clear();
    let edge = bars::bar_geometry(bar_label).map(|g| g.3).unwrap_or(BarEdge::Top);
    emit(Payload::ControlCenter { edge });
    place(bar_label, anchor_x, CONTROL_W, control_height());
    if let Ok(mut anchor) = CONTROL_ANCHOR.lock() {
        *anchor = Some((bar_label.to_string(), anchor_x));
    }
    SHOWING.store(3, Ordering::SeqCst);
}

/// Something started or stopped playing: the media card appears or goes,
/// so the open control center grows or shrinks. Call on the main thread.
pub fn on_media_changed() {
    if SHOWING.load(Ordering::SeqCst) != 3 {
        return;
    }
    let anchor = CONTROL_ANCHOR.lock().ok().and_then(|a| a.clone());
    if let Some((label, anchor_x)) = anchor {
        place(&label, anchor_x, CONTROL_W, control_height());
    }
}

// Tray overflow grid. Must match src/popup/TrayOverflow.tsx.
const TRAY_PAD: f64 = 10.0;
const TRAY_CELL_W: f64 = 64.0;
const TRAY_CELL_H: f64 = 58.0;
const TRAY_GAP: f64 = 4.0;
const TRAY_COLUMNS: usize = 5;
const TRAY_FOOTER: f64 = 34.0;
const TRAY_MIN_W: f64 = 220.0;

/// Where the tray overflow was opened, to resize it as icons come and go.
static TRAY_ANCHOR: std::sync::Mutex<Option<(String, f64, Vec<String>)>> = std::sync::Mutex::new(None);

fn tray_size(pinned: &[String]) -> Option<(f64, f64)> {
    let count = tray_host::list().iter().filter(|icon| !pinned.contains(&icon.key)).count();
    if count == 0 {
        return None;
    }
    let columns = count.min(TRAY_COLUMNS) as f64;
    let rows = count.div_ceil(TRAY_COLUMNS) as f64;
    let width = (TRAY_PAD * 2.0 + columns * TRAY_CELL_W + (columns - 1.0) * TRAY_GAP).max(TRAY_MIN_W);
    let height = TRAY_PAD * 2.0 + rows * TRAY_CELL_H + (rows - 1.0) * TRAY_GAP + TRAY_FOOTER;
    Some((width, height))
}

/// The tray icons that aren't shown on the bar, in a small grid.
/// Clicking the same button again closes it.
pub fn toggle_tray(bar_label: &str, anchor_x: f64, pinned: Vec<String>) {
    if SHOWING.load(Ordering::SeqCst) == 4 {
        hide();
        return;
    }
    cancel_hide();
    thumbs::clear();
    let Some((width, height)) = tray_size(&pinned) else { return };
    let edge = bars::bar_geometry(bar_label).map(|g| g.3).unwrap_or(BarEdge::Top);
    emit(Payload::Tray { edge, pinned: pinned.clone() });
    place(bar_label, anchor_x, width, height);
    if let Ok(mut anchor) = TRAY_ANCHOR.lock() {
        *anchor = Some((bar_label.to_string(), anchor_x, pinned));
    }
    SHOWING.store(4, Ordering::SeqCst);
}

/// Icons were added or removed: grow or shrink the open overflow.
/// Call on the main thread.
pub fn on_tray_changed() {
    if SHOWING.load(Ordering::SeqCst) != 4 {
        return;
    }
    let anchor = TRAY_ANCHOR.lock().ok().and_then(|a| a.clone());
    let Some((label, anchor_x, pinned)) = anchor else { return };
    match tray_size(&pinned) {
        Some((width, height)) => {
            place(&label, anchor_x, width, height);
        }
        None => hide(),
    }
}

const PANEL_W: f64 = 540.0;
/// First guess; the panel then reports its real height (popup_fit).
const PANEL_H: f64 = 460.0;

static PANEL_ANCHOR: std::sync::Mutex<Option<(String, f64)>> = std::sync::Mutex::new(None);

/// Hovering the collapsed top bar: everything it holds, in one panel.
pub fn show_panel(bar_label: &str, anchor_x: f64) {
    cancel_hide();
    if SHOWING.load(Ordering::SeqCst) == 5 {
        return;
    }
    thumbs::clear();
    let edge = bars::bar_geometry(bar_label).map(|g| g.3).unwrap_or(BarEdge::Top);
    emit(Payload::Panel { edge });
    place(bar_label, anchor_x, PANEL_W, PANEL_H);
    if let Ok(mut anchor) = PANEL_ANCHOR.lock() {
        *anchor = Some((bar_label.to_string(), anchor_x));
    }
    SHOWING.store(5, Ordering::SeqCst);
}

/// The panel measured itself: size the window to fit exactly.
pub fn fit(height: f64) {
    if SHOWING.load(Ordering::SeqCst) != 5 {
        return;
    }
    let anchor = PANEL_ANCHOR.lock().ok().and_then(|a| a.clone());
    if let Some((label, anchor_x)) = anchor {
        place(&label, anchor_x, PANEL_W, height.clamp(120.0, 900.0));
    }
}

/// A small name tag above (or below) a dock icon.
pub fn show_label(bar_label: &str, anchor_x: f64, text: String) {
    cancel_hide();
    thumbs::clear();
    let chars = text.chars().count().min(40) as f64;
    let width = (chars * 7.4 + 28.0).clamp(64.0, 320.0);
    let edge = bars::bar_geometry(bar_label).map(|g| g.3).unwrap_or(BarEdge::Bottom);
    emit(Payload::Label { edge, text });
    place(bar_label, anchor_x, width, 30.0);
    SHOWING.store(6, Ordering::SeqCst);
}

/// Any pop-up open right now (previews, folder, panel...).
pub fn is_open() -> bool {
    SHOWING.load(Ordering::SeqCst) != 0
}

/// Another app came to the front (you clicked somewhere else): close
/// folders and the control center.
pub fn on_foreground_change() {
    if matches!(SHOWING.load(Ordering::SeqCst), 2..=6) {
        hide();
    }
}

pub fn hide() {
    cancel_hide();
    SHOWING.store(0, Ordering::SeqCst);
    thumbs::clear();
    if let Some(popup) = popup_hwnd() {
        unsafe {
            let _ = ShowWindow(popup, SW_HIDE);
        }
    }
    emit(Payload::None);
}

unsafe extern "system" fn on_hide_timer(_hwnd: HWND, _msg: u32, _id: usize, _time: u32) {
    hide();
}

/// The pointer left the icon or the popup: hide unless it comes back soon
/// (moving from the icon up into the popup takes a moment).
pub fn hide_soon() {
    cancel_hide();
    // Panels you work in (control center) get a little more slack.
    let delay = match SHOWING.load(Ordering::SeqCst) {
        3 | 4 => 600,
        5 => 450,
        _ => 220,
    };
    let id = unsafe { SetTimer(None, 0, delay, Some(on_hide_timer)) };
    HIDE_TIMER.store(id, Ordering::SeqCst);
}

/// The pointer is over the popup (or a dock icon again): keep it open.
pub fn cancel_hide() {
    let id = HIDE_TIMER.swap(0, Ordering::SeqCst);
    if id != 0 {
        unsafe {
            let _ = KillTimer(None, id);
        }
    }
}
