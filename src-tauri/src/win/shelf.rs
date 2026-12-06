//! The shelf: the strip Windows keeps free for the dock, across the whole
//! screen edge. Beside the dock it would show bare wallpaper; a window
//! behind the dock fills it with a clean fade from the edge, so the dock
//! sits on something. (No frosted glass: Windows' blur fills the whole
//! window rectangle and can't fade, so it showed as a hard-edged band.)
//!
//! The shelf never takes the mouse or the focus and is not always on top:
//! the dock stays above it, and it simply goes away under anything that
//! covers the strip.

use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::WindowsAndMessaging::{
    KillTimer, SetTimer, SetWindowPos, ShowWindow, SWP_NOACTIVATE, SWP_NOZORDER, SW_HIDE, SW_SHOWNOACTIVATE,
};

use super::{bars, monitors, to_hwnd, window_style};
use crate::config::{self, BarEdge, MonitorMode, ShelfStyle};

struct Shelf {
    device: String,
    label: String,
    /// 0 until the window exists.
    hwnd: isize,
    /// Where it is now (None: hidden).
    placed: Option<RECT>,
}

static APP: OnceLock<AppHandle> = OnceLock::new();
static SHELVES: Mutex<Vec<Shelf>> = Mutex::new(Vec::new());
static NEXT_ID: AtomicU32 = AtomicU32::new(0);
static LATER: AtomicUsize = AtomicUsize::new(0);

/// Windows settles the work area a moment after a bar reserves its room.
const SETTLE_MS: u32 = 400;
/// Thinner than this and there is no strip to fill.
const MIN_STRIP: i32 = 8;

pub fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
}

/// The strip the dock keeps on this monitor, if any.
fn strip(monitor: &monitors::Monitor, edge: BarEdge) -> Option<RECT> {
    let (m, w) = (monitor.rect, monitor.work);
    let rect = match edge {
        BarEdge::Bottom => RECT { left: m.left, top: w.bottom, right: m.right, bottom: m.bottom },
        BarEdge::Top => RECT { left: m.left, top: m.top, right: m.right, bottom: w.top },
    };
    (rect.bottom - rect.top >= MIN_STRIP && rect.right > rect.left).then_some(rect)
}

/// Create, place, show or hide the shelves to match the docks. Main thread.
pub fn sync() {
    let Some(app) = APP.get() else { return };
    let cfg = config::current();
    let on = cfg.dock.enabled && cfg.dock.shelf != ShelfStyle::Off;
    let wanted: Vec<(String, Option<RECT>)> = if on {
        monitors::list()
            .into_iter()
            .filter(|m| cfg.monitors == MonitorMode::All || m.primary)
            .map(|m| {
                // Only while the dock there shows (not under a full-screen app).
                let place = strip(&m, cfg.dock.position).filter(|_| bars::dock_visible(&m.device));
                (m.device.clone(), place)
            })
            .collect()
    } else {
        Vec::new()
    };

    let mut create: Vec<String> = Vec::new();
    let mut remove: Vec<String> = Vec::new();
    let mut apply: Vec<(isize, Option<RECT>)> = Vec::new();
    if let Ok(mut shelves) = SHELVES.lock() {
        shelves.retain(|shelf| {
            let keep = wanted.iter().any(|(device, _)| *device == shelf.device);
            if !keep {
                remove.push(shelf.label.clone());
            }
            keep
        });
        for (device, place) in &wanted {
            match shelves.iter_mut().find(|shelf| shelf.device == *device) {
                Some(shelf) => {
                    if shelf.hwnd == 0 {
                        continue;
                    }
                    if shelf.placed != *place {
                        shelf.placed = *place;
                        apply.push((shelf.hwnd, *place));
                    }
                }
                None => {
                    let label = format!("shelf-{}", NEXT_ID.fetch_add(1, Ordering::SeqCst));
                    shelves.push(Shelf { device: device.clone(), label: label.clone(), hwnd: 0, placed: None });
                    create.push(label);
                }
            }
        }
    }

    for label in remove {
        if let Some(window) = app.get_webview_window(&label) {
            let _ = window.destroy();
        }
    }
    for label in create {
        // Building a window waits for the event loop: never on the main thread.
        let app = app.clone();
        std::thread::spawn(move || build(app, label));
    }
    for (raw, place) in apply {
        let hwnd = to_hwnd(raw);
        unsafe {
            match place {
                Some(r) => {
                    let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE | SWP_NOZORDER);
                    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                }
                None => {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
            }
        }
    }
}

unsafe extern "system" fn on_later(_hwnd: HWND, _msg: u32, id: usize, _time: u32) {
    unsafe {
        let _ = KillTimer(None, id);
    }
    LATER.store(0, Ordering::SeqCst);
    sync();
}

/// Sync now and once more when Windows has settled the work area. Main thread.
pub fn sync_soon() {
    sync();
    if LATER.load(Ordering::SeqCst) == 0 {
        let id = unsafe { SetTimer(None, 0, SETTLE_MS, Some(on_later)) };
        LATER.store(id, Ordering::SeqCst);
    }
}

fn build(app: AppHandle, label: String) {
    let built = WebviewWindowBuilder::new(&app, &label, WebviewUrl::App("index.html".into()))
        .additional_browser_args(super::BROWSER_ARGS)
        .title("Dockline shelf")
        .inner_size(400.0, 40.0)
        .decorations(false)
        .transparent(true)
        .always_on_top(false)
        .skip_taskbar(true)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .closable(false)
        .shadow(false)
        .focused(false)
        .visible(false)
        .build();
    match built {
        Ok(window) => {
            let _ = app.run_on_main_thread(move || setup(window));
        }
        Err(_) => {
            if let Ok(mut shelves) = SHELVES.lock() {
                shelves.retain(|shelf| shelf.label != label);
            }
        }
    }
}

fn setup(window: WebviewWindow) {
    let Ok(handle) = window.hwnd() else { return };
    let raw = handle.0 as isize;
    window_style::no_activate(to_hwnd(raw));
    // Clicks go through to the desktop.
    let _ = window.set_ignore_cursor_events(true);
    let found = SHELVES
        .lock()
        .map(|mut shelves| match shelves.iter_mut().find(|shelf| shelf.label == window.label()) {
            Some(shelf) => {
                shelf.hwnd = raw;
                true
            }
            None => false,
        })
        .unwrap_or(false);
    if !found {
        // Removed while it was being built.
        let _ = window.destroy();
        return;
    }
    sync();
}

#[cfg(test)]
mod tests {
    use super::{strip, MIN_STRIP};
    use crate::config::BarEdge;
    use crate::win::monitors::Monitor;
    use windows::Win32::Foundation::RECT;

    fn monitor(work_bottom: i32, work_top: i32) -> Monitor {
        Monitor {
            device: "\\\\.\\DISPLAY1".into(),
            rect: RECT { left: 0, top: 0, right: 1920, bottom: 1080 },
            work: RECT { left: 0, top: work_top, right: 1920, bottom: work_bottom },
            scale: 1.0,
            primary: true,
        }
    }

    #[test]
    fn strip_is_the_room_the_dock_keeps() {
        let bottom = strip(&monitor(1008, 0), BarEdge::Bottom).unwrap();
        assert_eq!((bottom.left, bottom.top, bottom.right, bottom.bottom), (0, 1008, 1920, 1080));
        let top = strip(&monitor(1080, 72), BarEdge::Top).unwrap();
        assert_eq!((top.top, top.bottom), (0, 72));
    }

    #[test]
    fn no_strip_when_nothing_is_kept() {
        assert!(strip(&monitor(1080, 0), BarEdge::Bottom).is_none());
        assert!(strip(&monitor(1080 - MIN_STRIP + 1, 0), BarEdge::Bottom).is_none());
    }
}
