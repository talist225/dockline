//! Hides the bars on a monitor while a game or video fills it, exactly like
//! the Windows taskbar does. Works for exclusive and borderless full screen.

use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::Mutex;

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetWindowLongW, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsZoomed,
    KillTimer, SetTimer, GWL_STYLE, WS_CAPTION,
};

use super::monitors;

static LAST: Mutex<Option<String>> = Mutex::new(None);
static RECHECK_TIMER: AtomicUsize = AtomicUsize::new(0);
static RECHECKS_LEFT: AtomicU32 = AtomicU32::new(0);

fn class_of(hwnd: HWND) -> String {
    let mut buf = [0u16; 64];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..len.max(0) as usize])
}

fn covers(window: &RECT, monitor: &RECT) -> bool {
    window.left <= monitor.left && window.top <= monitor.top && window.right >= monitor.right && window.bottom >= monitor.bottom
}

/// Device name of the monitor that currently shows a full-screen app.
pub fn fullscreen_monitor() -> Option<String> {
    unsafe {
        let foreground = GetForegroundWindow();
        if foreground.is_invalid() || IsIconic(foreground).as_bool() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(foreground, Some(&mut pid));
        if pid == std::process::id() {
            return None;
        }
        // The desktop itself also covers the screen; it doesn't count.
        let class = class_of(foreground);
        if class == "Progman" || class == "WorkerW" {
            return None;
        }
        // An ordinary maximized window (with a title bar) is never "full
        // screen", whatever its size: you still need your taskbar there.
        let style = GetWindowLongW(foreground, GWL_STYLE) as u32;
        if IsZoomed(foreground).as_bool() && style & WS_CAPTION.0 == WS_CAPTION.0 {
            return None;
        }
        let monitor = monitors::of_window(foreground)?;
        // Full screen (exclusive or borderless) means the window covers the
        // whole monitor, the same test the Windows taskbar uses.
        let mut rect = RECT::default();
        if GetWindowRect(foreground, &mut rect).is_ok() && covers(&rect, &monitor.rect) {
            return Some(monitor.device);
        }
        None
    }
}

/// The monitor currently hidden for full screen, if any.
pub fn current() -> Option<String> {
    LAST.lock().ok().and_then(|last| last.clone())
}

/// Re-check and tell the bars if the answer changed.
pub fn evaluate() {
    let now = fullscreen_monitor();
    let changed = match LAST.lock() {
        Ok(mut last) => {
            if *last == now {
                false
            } else {
                *last = now.clone();
                true
            }
        }
        Err(_) => false,
    };
    if changed {
        super::bars::set_fullscreen_monitor(now);
    }
}

unsafe extern "system" fn on_timer(_hwnd: HWND, _msg: u32, _id: usize, _time: u32) {
    evaluate();
    if RECHECKS_LEFT.fetch_sub(1, Ordering::SeqCst) <= 1 {
        let id = RECHECK_TIMER.swap(0, Ordering::SeqCst);
        if id != 0 {
            unsafe {
                let _ = KillTimer(None, id);
            }
        }
    }
}

/// Called when the foreground window changes. Games often switch to full
/// screen a moment after they appear, so we look again a few times.
pub fn on_foreground_change() {
    evaluate();
    RECHECKS_LEFT.store(5, Ordering::SeqCst);
    if RECHECK_TIMER.load(Ordering::SeqCst) == 0 {
        let id = unsafe { SetTimer(None, 0, 700, Some(on_timer)) };
        RECHECK_TIMER.store(id, Ordering::SeqCst);
    }
}
