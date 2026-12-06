//! Hide and restore the native Windows taskbar.
//!
//! We never kill or patch Explorer. We hide its windows. By default we
//! leave its screen space reserved ("keep desktop"): the desktop's work
//! area then never changes, so Explorer never moves desktop icons, and our
//! bars live in that space. Otherwise we switch it to auto-hide so the
//! space is freed for our own bars. `restore` puts everything back.

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::Mutex;

use windows::core::BOOL;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT};
use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, INFINITE, PROCESS_SYNCHRONIZE};
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::Shell::{SHAppBarMessage, ABM_GETSTATE, ABM_SETSTATE, ABS_ALWAYSONTOP, ABS_AUTOHIDE, APPBARDATA};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetWindowRect, GetWindowThreadProcessId, ShowWindow, EVENT_OBJECT_SHOW, OBJID_WINDOW,
    SW_HIDE, SW_SHOWNOACTIVATE, WINEVENT_OUTOFCONTEXT,
};

static HIDING: AtomicBool = AtomicBool::new(false);
/// The space Windows' own taskbar took on each monitor before we hid it:
/// (monitor device, at the bottom?, thickness in pixels).
static SPACE: Mutex<Vec<(String, bool, i32)>> = Mutex::new(Vec::new());
/// Keep the native taskbar's reserved space (don't switch it to auto-hide).
static KEEP: AtomicBool = AtomicBool::new(true);
static TRAYS: Mutex<Vec<isize>> = Mutex::new(Vec::new());
static GUARD_HOOK: AtomicIsize = AtomicIsize::new(0);

fn to_hwnd(raw: isize) -> HWND {
    HWND(raw as *mut core::ffi::c_void)
}

fn class_of(hwnd: HWND) -> String {
    let mut buf = [0u16; 64];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..len.max(0) as usize])
}

unsafe extern "system" fn collect_trays(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let class = class_of(hwnd);
    // Our own tray window has the same name; it's not Explorer's taskbar.
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    if pid == std::process::id() {
        return BOOL(1);
    }
    if class == "Shell_TrayWnd" || class == "Shell_SecondaryTrayWnd" {
        let list = unsafe { &mut *(lparam.0 as *mut Vec<isize>) };
        list.push(hwnd.0 as isize);
    }
    BOOL(1)
}

/// Every native taskbar window: the primary one and one per extra monitor.
fn find_trays() -> Vec<isize> {
    let mut list: Vec<isize> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(collect_trays), LPARAM(&mut list as *mut Vec<isize> as isize));
    }
    list
}

fn primary_tray() -> Option<HWND> {
    super::tray_host::explorer_tray()
}

/// Explorer has created its taskbar (it may still be starting at login).
pub fn explorer_ready() -> bool {
    primary_tray().is_some()
}

fn new_appbar_data() -> APPBARDATA {
    APPBARDATA {
        cbSize: std::mem::size_of::<APPBARDATA>() as u32,
        ..Default::default()
    }
}

pub fn is_autohide() -> bool {
    let mut abd = new_appbar_data();
    let state = unsafe { SHAppBarMessage(ABM_GETSTATE, &mut abd) } as u32;
    state & (ABS_AUTOHIDE as u32) != 0
}

fn set_autohide(on: bool) {
    let Some(tray) = primary_tray() else { return };
    let mut abd = new_appbar_data();
    abd.hWnd = tray;
    abd.lParam = LPARAM(if on { ABS_AUTOHIDE as isize } else { ABS_ALWAYSONTOP as isize });
    unsafe {
        SHAppBarMessage(ABM_SETSTATE, &mut abd);
    }
}

fn hide_windows() {
    let trays = find_trays();
    for raw in &trays {
        unsafe {
            let _ = ShowWindow(to_hwnd(*raw), SW_HIDE);
        }
    }
    if let Ok(mut stored) = TRAYS.lock() {
        *stored = trays;
    }
}

/// Explorer sometimes shows its taskbar again (Win key, notifications).
/// This event-driven guard hides it again the moment it appears. No polling.
unsafe extern "system" fn on_show(
    _hook: HWINEVENTHOOK,
    _event: u32,
    hwnd: HWND,
    id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    if !HIDING.load(Ordering::Relaxed) || id_object != OBJID_WINDOW.0 {
        return;
    }
    let key = hwnd.0 as isize;
    let is_tray = TRAYS.lock().map(|list| list.contains(&key)).unwrap_or(false);
    if is_tray {
        unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
    }
}

fn install_guard() {
    remove_guard();
    let Some(tray) = primary_tray() else { return };
    let mut explorer_pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(tray, Some(&mut explorer_pid));
        let hook = SetWinEventHook(
            EVENT_OBJECT_SHOW,
            EVENT_OBJECT_SHOW,
            None,
            Some(on_show),
            explorer_pid,
            0,
            WINEVENT_OUTOFCONTEXT,
        );
        GUARD_HOOK.store(hook.0 as isize, Ordering::Relaxed);
    }
}

fn remove_guard() {
    let raw = GUARD_HOOK.swap(0, Ordering::Relaxed);
    if raw != 0 {
        unsafe {
            let _ = UnhookWinEvent(HWINEVENTHOOK(raw as *mut core::ffi::c_void));
        }
    }
}

/// Hide the native taskbar. Returns whether auto-hide was on before,
/// so `restore` can put the user's own setting back.
/// Must run on the UI thread (the guard hook needs its message loop).
pub fn hide(keep_space: bool) -> bool {
    let was_autohide = is_autohide();
    KEEP.store(keep_space, Ordering::Relaxed);
    if !keep_space {
        set_autohide(true);
    }
    hide_windows();
    HIDING.store(true, Ordering::Relaxed);
    install_guard();
    was_autohide
}

/// Measure where Windows' taskbar sits on each monitor and how thick it
/// is, from its own windows (their size stays known even while hidden).
/// Call before hiding. With auto-hide on it reserved nothing: empty.
pub fn measure_space() {
    let mut found = Vec::new();
    if !is_autohide() {
        for raw in find_trays() {
            let hwnd = to_hwnd(raw);
            let mut rect = RECT::default();
            if unsafe { GetWindowRect(hwnd, &mut rect) }.is_err() {
                continue;
            }
            let Some(monitor) = super::monitors::of_window(hwnd) else { continue };
            let m = monitor.rect;
            let width = rect.right - rect.left;
            let height = rect.bottom - rect.top;
            // Only horizontal taskbars (Windows 11 has no other kind).
            if width < (m.right - m.left) * 9 / 10 || height <= 0 || height > (m.bottom - m.top) / 3 {
                continue;
            }
            let bottom = (rect.bottom - m.bottom).abs() <= (rect.top - m.top).abs();
            found.push((monitor.device, bottom, height));
        }
    }
    if let Ok(mut space) = SPACE.lock() {
        // Keep an earlier measurement if this one found nothing (for
        // example after monitors changed while the taskbar was hidden).
        if !found.is_empty() || space.is_empty() {
            *space = found;
        }
    }
}

/// Where Windows' taskbar was on this monitor: (at the bottom?, pixels).
pub fn space_for(device: &str) -> Option<(bool, i32)> {
    SPACE.lock().ok()?.iter().find(|(d, _, _)| d == device).map(|(_, bottom, px)| (*bottom, *px))
}

/// Called after Explorer restarts or monitors change.
pub fn rehide() {
    if !HIDING.load(Ordering::Relaxed) {
        return;
    }
    if !KEEP.load(Ordering::Relaxed) {
        set_autohide(true);
    }
    hide_windows();
    install_guard();
}

/// Switch "keep desktop" while running. `was_autohide` is the user's own
/// setting from before we started.
pub fn set_keep_space(keep_space: bool, was_autohide: bool) {
    KEEP.store(keep_space, Ordering::Relaxed);
    set_autohide(if keep_space { was_autohide } else { true });
    hide_windows();
}

/// Show the native taskbar again and restore the user's auto-hide setting.
pub fn restore(was_autohide: bool) {
    HIDING.store(false, Ordering::Relaxed);
    remove_guard();
    for raw in find_trays() {
        unsafe {
            let _ = ShowWindow(to_hwnd(raw), SW_SHOWNOACTIVATE);
        }
    }
    set_autohide(was_autohide);
}

/// Runs in a tiny separate process. Waits for the main process to end
/// (normally or by a crash) and then brings the native taskbar back.
pub fn watch_and_restore(pid: u32, was_autohide: bool) {
    unsafe {
        if let Ok(handle) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            WaitForSingleObject(handle, INFINITE);
            let _ = CloseHandle(handle);
        }
    }
    restore(was_autohide);
}
