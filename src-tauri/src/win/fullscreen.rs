//! Hides the bars on a monitor while a full-screen window fills it (a game,
//! a video, a browser in F11), like the Windows taskbar does. Works for
//! exclusive and borderless full screen.
//!
//! Each monitor is judged on its own, by the window on top of it, not by
//! which window has focus: a video in full screen on one monitor keeps its
//! dock away while you work on the other. Resting the mouse on the screen
//! edge still brings the bar up over it (bars.rs, the reveal watch).

use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::Mutex;

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetTopWindow, GetWindow, GetWindowLongW, GetWindowRect, GetWindowThreadProcessId, IsIconic,
    IsWindowVisible, IsZoomed, KillTimer, SetTimer, GWL_EXSTYLE, GWL_STYLE, GW_HWNDNEXT, WS_CAPTION, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT,
};

use super::monitors;

static LAST: Mutex<Vec<String>> = Mutex::new(Vec::new());
static RECHECK_TIMER: AtomicUsize = AtomicUsize::new(0);
static RECHECKS_LEFT: AtomicU32 = AtomicU32::new(0);
static SOON_TIMER: AtomicUsize = AtomicUsize::new(0);

/// How long a burst of window moves is gathered before one check. F11 and
/// games resize their window in a few steps.
const SOON_MS: u32 = 120;
/// Never walk more windows than this (there are rarely more than a few hundred).
const MAX_WINDOWS: usize = 2000;

fn class_of(hwnd: HWND) -> String {
    let mut buf = [0u16; 64];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..len.max(0) as usize])
}

fn covers(window: &RECT, monitor: &RECT) -> bool {
    window.left <= monitor.left && window.top <= monitor.top && window.right >= monitor.right && window.bottom >= monitor.bottom
}

fn intersects(a: &RECT, b: &RECT) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

fn cloaked(hwnd: HWND) -> bool {
    let mut value = 0u32;
    unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut value as *mut u32 as *mut core::ffi::c_void,
            std::mem::size_of::<u32>() as u32,
        )
        .is_ok()
            && value != 0
    }
}

/// What a window on top of a monitor says about it.
enum Verdict {
    /// Not a real window there (hidden, see-through, a tooltip, our own bar): look below it.
    Skip,
    /// The desktop or an ordinary window: not full screen.
    Normal,
    /// Fills the monitor with no title bar: full screen.
    Full,
}

fn judge(hwnd: HWND, rect: &RECT, monitor: &RECT) -> Verdict {
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() || cloaked(hwnd) {
            return Verdict::Skip;
        }
        if rect.right - rect.left <= 1 || rect.bottom - rect.top <= 1 {
            return Verdict::Skip;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == std::process::id() {
            return Verdict::Skip;
        }
        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        // Click-through overlays (FPS counters, recording frames) and tool
        // windows (tooltips, floating palettes) never decide.
        if ex_style & (WS_EX_TRANSPARENT.0 | WS_EX_TOOLWINDOW.0) != 0 {
            return Verdict::Skip;
        }
        let class = class_of(hwnd);
        if class == "Progman" || class == "WorkerW" {
            return Verdict::Normal;
        }
        if class == "Shell_TrayWnd" || class == "Shell_SecondaryTrayWnd" {
            return Verdict::Skip;
        }
        let full = covers(rect, monitor) && {
            // An ordinary maximized window (with a title bar) is never "full
            // screen", whatever its size: you still need your bar there.
            let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
            !(IsZoomed(hwnd).as_bool() && style & WS_CAPTION.0 == WS_CAPTION.0)
        };
        if full {
            return Verdict::Full;
        }
        // Always-on-top bits that don't fill the screen (picture in
        // picture, notifications, other docks) sit over whatever is there.
        if ex_style & WS_EX_TOPMOST.0 != 0 {
            return Verdict::Skip;
        }
        Verdict::Normal
    }
}

/// Device names of the monitors a full-screen window fills right now.
pub fn fullscreen_monitors() -> Vec<String> {
    let monitors = monitors::list();
    let mut decided = vec![false; monitors.len()];
    let mut full = Vec::new();
    // Top to bottom: on each monitor, the first real window decides.
    let mut hwnd = unsafe { GetTopWindow(None) }.ok();
    let mut walked = 0;
    while let Some(current) = hwnd.filter(|h| !h.is_invalid()) {
        walked += 1;
        if walked > MAX_WINDOWS || decided.iter().all(|d| *d) {
            break;
        }
        let mut rect = RECT::default();
        if unsafe { GetWindowRect(current, &mut rect) }.is_ok() {
            for (index, monitor) in monitors.iter().enumerate() {
                if decided[index] || !intersects(&rect, &monitor.rect) {
                    continue;
                }
                match judge(current, &rect, &monitor.rect) {
                    Verdict::Skip => {}
                    Verdict::Normal => decided[index] = true,
                    Verdict::Full => {
                        decided[index] = true;
                        full.push(monitor.device.clone());
                    }
                }
            }
        }
        hwnd = unsafe { GetWindow(current, GW_HWNDNEXT) }.ok();
    }
    full
}

/// A monitor that shows a full-screen window, if any (the first one).
pub fn current() -> Option<String> {
    LAST.lock().ok().and_then(|last| last.first().cloned())
}

/// Whether this monitor shows a full-screen window.
pub fn is_fullscreen(device: &str) -> bool {
    LAST.lock().map(|last| last.iter().any(|d| d == device)).unwrap_or(false)
}

/// Re-check and tell the bars if the answer changed.
pub fn evaluate() {
    let now = fullscreen_monitors();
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
        super::bars::set_fullscreen_monitors(now);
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

unsafe extern "system" fn on_soon(_hwnd: HWND, _msg: u32, id: usize, _time: u32) {
    unsafe {
        let _ = KillTimer(None, id);
    }
    SOON_TIMER.store(0, Ordering::SeqCst);
    evaluate();
}

/// A window moved, resized, appeared or went away (F11 changes none of the
/// focus): check once, after the burst of such events settles.
pub fn evaluate_soon() {
    if SOON_TIMER.load(Ordering::SeqCst) != 0 {
        return;
    }
    let id = unsafe { SetTimer(None, 0, SOON_MS, Some(on_soon)) };
    if id == 0 {
        evaluate();
    } else {
        SOON_TIMER.store(id, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::Foundation::RECT;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT { left, top, right, bottom }
    }

    #[test]
    fn covers_needs_the_whole_monitor() {
        let monitor = rect(0, 0, 1920, 1080);
        assert!(super::covers(&rect(0, 0, 1920, 1080), &monitor));
        // Exclusive full screen often reaches a little past the edges.
        assert!(super::covers(&rect(-8, -8, 1928, 1088), &monitor));
        // A maximized window stops above the dock.
        assert!(!super::covers(&rect(0, 0, 1920, 1000), &monitor));
    }

    #[test]
    fn intersects_only_overlapping_monitors() {
        let left = rect(0, 0, 1920, 1080);
        let right = rect(1920, 0, 3840, 1080);
        assert!(super::intersects(&rect(100, 100, 500, 500), &left));
        assert!(!super::intersects(&rect(100, 100, 500, 500), &right));
        // Touching edges is not overlapping.
        assert!(!super::intersects(&rect(1920, 0, 3840, 1080), &left));
    }
}
