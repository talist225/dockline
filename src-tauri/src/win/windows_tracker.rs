//! Tracks the windows that belong on a taskbar, driven by Windows events
//! (no polling). Publishes a snapshot only when something actually changed.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Mutex, OnceLock};

use serde::Serialize;
use windows::core::{BOOL, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetAncestor, GetClassNameW, GetForegroundWindow, GetWindow, GetWindowLongPtrW, GetWindowTextLengthW,
    GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, EVENT_OBJECT_CLOAKED, EVENT_OBJECT_DESTROY,
    EVENT_OBJECT_HIDE, EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_SHOW, EVENT_OBJECT_UNCLOAKED, EVENT_SYSTEM_FOREGROUND,
    EVENT_SYSTEM_MINIMIZEEND, EVENT_SYSTEM_MINIMIZESTART, GA_ROOT, GWL_EXSTYLE, GW_OWNER, OBJID_WINDOW,
    WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WindowInfo {
    pub hwnd: isize,
    pub title: String,
    /// The app: its exe path, or `shell:AppsFolder\<id>` for Store,
    /// packaged and web apps. Windows of the same app share it.
    pub exe: String,
    pub minimized: bool,
    /// Device name of the monitor the window is on.
    pub monitor: String,
    /// The app flashed its button to ask for attention.
    pub attention: bool,
}

#[derive(Serialize, Clone, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub windows: Vec<WindowInfo>,
    /// The last focused app window (never one of our own bars).
    pub active: Option<isize>,
}

type Listener = Box<dyn Fn(&Snapshot) + Send + Sync>;

static LISTENER: OnceLock<Listener> = OnceLock::new();
static LAST: Mutex<Option<Snapshot>> = Mutex::new(None);
static LAST_ACTIVE: AtomicIsize = AtomicIsize::new(0);
static EXE_CACHE: Mutex<Option<HashMap<u32, String>>> = Mutex::new(None);
static ATTENTION: Mutex<Option<HashSet<isize>>> = Mutex::new(None);

const HSHELL_FLASH: usize = 0x8006;

fn needs_attention(hwnd: isize) -> bool {
    ATTENTION.lock().map(|set| set.as_ref().is_some_and(|s| s.contains(&hwnd))).unwrap_or(false)
}

fn set_attention(hwnd: isize, on: bool) -> bool {
    ATTENTION
        .lock()
        .map(|mut set| {
            let set = set.get_or_insert_with(HashSet::new);
            if on { set.insert(hwnd) } else { set.remove(&hwnd) }
        })
        .unwrap_or(false)
}

/// Shell hook messages (from any of our bars).
pub fn on_shell_hook(code: usize, hwnd: isize) {
    if code == HSHELL_FLASH && set_attention(hwnd, true) {
        refresh();
    }
}

const IGNORED_CLASSES: [&str; 6] = [
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "Windows.UI.Core.CoreWindow",
    "XamlExplorerHostIslandWindow",
];

fn to_hwnd(raw: isize) -> HWND {
    HWND(raw as *mut core::ffi::c_void)
}

fn class_of(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..len.max(0) as usize])
}

fn title_of(hwnd: HWND) -> String {
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; len as usize + 1];
        let copied = GetWindowTextW(hwnd, &mut buf);
        String::from_utf16_lossy(&buf[..copied.max(0) as usize])
    }
}

fn pid_of(hwnd: HWND) -> u32 {
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    pid
}

pub(crate) fn exe_of_pid(pid: u32) -> String {
    if let Ok(mut cache) = EXE_CACHE.lock() {
        if let Some(path) = cache.get_or_insert_with(HashMap::new).get(&pid) {
            return path.clone();
        }
    }
    let path = unsafe {
        match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            Ok(handle) => {
                let mut buf = [0u16; 1024];
                let mut len = buf.len() as u32;
                let ok = QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
                let _ = CloseHandle(handle);
                if ok { String::from_utf16_lossy(&buf[..len as usize]) } else { String::new() }
            }
            Err(_) => String::new(),
        }
    };
    if let Ok(mut cache) = EXE_CACHE.lock() {
        cache.get_or_insert_with(HashMap::new).insert(pid, path.clone());
    }
    path
}

fn is_cloaked(hwnd: HWND) -> bool {
    let mut cloaked = 0u32;
    unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut core::ffi::c_void,
            std::mem::size_of::<u32>() as u32,
        )
        .is_ok()
            && cloaked != 0
    }
}

/// The same rules the Windows taskbar and Alt+Tab use.
fn belongs_on_taskbar(hwnd: HWND, own_pid: u32) -> bool {
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() || is_cloaked(hwnd) {
            return false;
        }
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        if ex_style & WS_EX_TOOLWINDOW.0 != 0 || ex_style & WS_EX_NOACTIVATE.0 != 0 {
            return false;
        }
        let has_owner = GetWindow(hwnd, GW_OWNER).map(|owner| !owner.is_invalid()).unwrap_or(false);
        if has_owner && ex_style & WS_EX_APPWINDOW.0 == 0 {
            return false;
        }
    }
    let has_title = unsafe { GetWindowTextLengthW(hwnd) } > 0;
    if !has_title || pid_of(hwnd) == own_pid {
        return false;
    }
    let class = class_of(hwnd);
    !IGNORED_CLASSES.contains(&class.as_str())
}

unsafe extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let list = unsafe { &mut *(lparam.0 as *mut Vec<isize>) };
    list.push(hwnd.0 as isize);
    BOOL(1)
}

/// Builds the list in Z-order (most recently used first).
pub fn snapshot() -> Snapshot {
    let own_pid = std::process::id();
    let mut all: Vec<isize> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&mut all as *mut Vec<isize> as isize));
    }
    let windows = all
        .into_iter()
        .map(to_hwnd)
        .filter(|hwnd| belongs_on_taskbar(*hwnd, own_pid))
        .map(|hwnd| {
            let pid = pid_of(hwnd);
            let exe = exe_of_pid(pid);
            // Store, packaged and web apps: the app's id, not the host exe.
            let exe = super::app_ids::key_for(hwnd, pid, &exe).unwrap_or(exe);
            (hwnd, exe)
        })
        .map(|(hwnd, exe)| WindowInfo {
            hwnd: hwnd.0 as isize,
            title: title_of(hwnd),
            exe,
            minimized: unsafe { IsIconic(hwnd).as_bool() },
            monitor: super::monitors::of_window(hwnd).map(|m| m.device).unwrap_or_default(),
            attention: needs_attention(hwnd.0 as isize),
        })
        .collect::<Vec<_>>();

    super::app_ids::prune(&windows.iter().map(|w| w.hwnd).collect());
    let last_active = LAST_ACTIVE.load(Ordering::Relaxed);
    let active = windows.iter().any(|w| w.hwnd == last_active).then_some(last_active);
    Snapshot { windows, active }
}

/// The last app window the user focused (ignores clicks on our bars).
pub fn last_active() -> Option<isize> {
    let raw = LAST_ACTIVE.load(Ordering::Relaxed);
    (raw != 0).then_some(raw)
}

pub fn refresh() {
    let next = snapshot();
    let changed = match LAST.lock() {
        Ok(mut last) => {
            if last.as_ref() == Some(&next) {
                false
            } else {
                *last = Some(next.clone());
                true
            }
        }
        Err(_) => true,
    };
    if changed {
        if let Some(listener) = LISTENER.get() {
            listener(&next);
        }
    }
}

/// The latest published snapshot, for a window that just loaded.
pub fn current() -> Snapshot {
    LAST.lock().ok().and_then(|last| last.clone()).unwrap_or_else(snapshot)
}

unsafe extern "system" fn on_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _thread: u32,
    _time: u32,
) {
    // Only whole top-level windows; ignore cursors, carets, child controls.
    if hwnd.is_invalid() || id_object != OBJID_WINDOW.0 || id_child != 0 {
        return;
    }
    if unsafe { GetAncestor(hwnd, GA_ROOT) } != hwnd {
        return;
    }
    if event == EVENT_SYSTEM_FOREGROUND && pid_of(hwnd) != std::process::id() {
        LAST_ACTIVE.store(hwnd.0 as isize, Ordering::Relaxed);
        // You looked at it: no more attention needed.
        set_attention(hwnd.0 as isize, false);
        super::popup::on_foreground_change();
    }
    if event == EVENT_SYSTEM_FOREGROUND || event == EVENT_SYSTEM_MINIMIZESTART || event == EVENT_SYSTEM_MINIMIZEEND {
        super::fullscreen::on_foreground_change();
    } else if event != EVENT_OBJECT_NAMECHANGE {
        // A window appeared, went away or hid: what is on top of a monitor
        // may have changed.
        super::fullscreen::evaluate_soon();
    }
    if event == EVENT_OBJECT_DESTROY {
        set_attention(hwnd.0 as isize, false);
        // The process may be gone; its pid can be reused by another app.
        if let Ok(mut cache) = EXE_CACHE.lock() {
            if let Some(map) = cache.as_mut() {
                if map.len() > 256 {
                    map.clear();
                }
            }
        }
    }
    // Focus changes show at once; everything else (titles change many
    // times a second in some apps) is gathered into one scan.
    if event == EVENT_SYSTEM_FOREGROUND {
        refresh();
    } else {
        refresh_soon();
    }
    super::focus_frame::on_window_event(event, hwnd.0 as isize);
}

static REFRESH_TIMER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
/// How long a burst of window events is gathered before one scan.
const COALESCE_MS: u32 = 60;

unsafe extern "system" fn on_refresh_timer(_hwnd: HWND, _msg: u32, id: usize, _time: u32) {
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::KillTimer(None, id);
    }
    REFRESH_TIMER.store(0, Ordering::SeqCst);
    refresh();
}

/// Scan once, shortly. Calls within the wait add nothing.
fn refresh_soon() {
    if REFRESH_TIMER.load(Ordering::SeqCst) != 0 {
        return;
    }
    let id = unsafe { windows::Win32::UI::WindowsAndMessaging::SetTimer(None, 0, COALESCE_MS, Some(on_refresh_timer)) };
    if id == 0 {
        refresh();
    } else {
        REFRESH_TIMER.store(id, Ordering::SeqCst);
    }
}

/// Starts listening. Must run on the UI thread (it owns the message loop).
pub fn start(listener: Listener) {
    let _ = LISTENER.set(listener);
    let foreground = unsafe { GetForegroundWindow() };
    if pid_of(foreground) != std::process::id() {
        LAST_ACTIVE.store(foreground.0 as isize, Ordering::Relaxed);
    }
    let events = [
        EVENT_SYSTEM_FOREGROUND,
        EVENT_SYSTEM_MINIMIZESTART,
        EVENT_SYSTEM_MINIMIZEEND,
        EVENT_OBJECT_SHOW,
        EVENT_OBJECT_HIDE,
        EVENT_OBJECT_DESTROY,
        EVENT_OBJECT_NAMECHANGE,
        EVENT_OBJECT_CLOAKED,
        EVENT_OBJECT_UNCLOAKED,
    ];
    for event in events {
        unsafe {
            SetWinEventHook(event, event, None, Some(on_event), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
        }
    }
    // F11 and games going full screen only resize their window; nothing else
    // tells us. Its own light handler: this event also fires for the cursor.
    unsafe {
        SetWinEventHook(
            EVENT_OBJECT_LOCATIONCHANGE,
            EVENT_OBJECT_LOCATIONCHANGE,
            None,
            Some(on_location),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        );
    }
    refresh();
}

unsafe extern "system" fn on_location(
    _hook: HWINEVENTHOOK,
    _event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _thread: u32,
    _time: u32,
) {
    if hwnd.is_invalid() || id_object != OBJID_WINDOW.0 || id_child != 0 {
        return;
    }
    if unsafe { GetAncestor(hwnd, GA_ROOT) } != hwnd {
        return;
    }
    super::fullscreen::evaluate_soon();
    super::focus_frame::on_location(hwnd.0 as isize);
}
