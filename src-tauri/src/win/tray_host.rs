//! Tray icons (the notification area): the icons apps add with
//! Shell_NotifyIcon, like Discord, Steam or OneDrive.
//!
//! Apps send their icons to the window called "Shell_TrayWnd". We open one
//! more window with that name, kept first in line, so apps reach us. Every
//! message is also passed on to Explorer's own taskbar, so Windows keeps
//! working exactly as before, and when we exit Explorer already has every
//! icon. This is the same approach other replacement shells use.
//!
//! The window lives on its own thread with its own message loop, so apps
//! are never held up by the bars' UI.

use std::sync::atomic::{AtomicIsize, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::Serialize;
use windows::core::{w, GUID, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowExW,
    FindWindowW, GetMessageW, GetWindowRect, GetWindowThreadProcessId, InSendMessage, IsWindow, PostMessageW,
    PostQuitMessage, RegisterClassW, RegisterWindowMessageW, SendMessageTimeoutW, SendNotifyMessageW, SetTimer,
    SetWindowPos, TranslateMessage, HICON, HWND_BROADCAST, HWND_TOPMOST, MSG, SMTO_ABORTIFHUNG, SWP_NOACTIVATE,
    WM_CLOSE, WM_COMMAND, WM_CONTEXTMENU, WM_COPYDATA, WM_DESTROY, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MBUTTONDOWN, WM_MBUTTONUP, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_TIMER, WM_USER, WNDCLASSW, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};

use super::{icons, to_hwnd, windows_tracker};

// Shell_NotifyIcon messages and flags.
const NIM_ADD: u32 = 0;
const NIM_MODIFY: u32 = 1;
const NIM_DELETE: u32 = 2;
const NIM_SETVERSION: u32 = 4;
const NIF_MESSAGE: u32 = 0x01;
const NIF_ICON: u32 = 0x02;
const NIF_TIP: u32 = 0x04;
const NIF_STATE: u32 = 0x08;
const NIF_GUID: u32 = 0x20;
const NIS_HIDDEN: u32 = 0x01;
const NIN_SELECT: u32 = WM_USER;
/// WM_COPYDATA kind for tray icon messages.
const COPYDATA_TRAY: usize = 1;

/// What shell32 puts in WM_COPYDATA. Handles are always 32-bit here.
#[repr(C)]
#[derive(Clone, Copy)]
struct NotifyIconData {
    cb_size: u32,
    hwnd: u32,
    uid: u32,
    flags: u32,
    callback_message: u32,
    hicon: u32,
    tip: [u16; 128],
    state: u32,
    state_mask: u32,
    info: [u16; 256],
    version: u32,
    info_title: [u16; 64],
    info_flags: u32,
    guid: GUID,
    balloon_icon: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct TrayMessage {
    magic: u32,
    message: u32,
    data: NotifyIconData,
}

/// What the UI gets.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TrayIcon {
    /// For clicks, this session.
    pub id: String,
    /// Stays the same across restarts (for "always show" choices).
    pub key: String,
    pub exe: String,
    pub tip: String,
    pub icon: Option<String>,
}

struct Entry {
    owner: isize,
    uid: u32,
    guid: Option<GUID>,
    callback: u32,
    version: u32,
    pid: u32,
    hidden: bool,
    icon: TrayIcon,
}

type Listener = Box<dyn Fn(Vec<TrayIcon>) + Send + Sync>;

static ENTRIES: Mutex<Vec<Entry>> = Mutex::new(Vec::new());
static HOST: AtomicIsize = AtomicIsize::new(0);
static EXPLORER: AtomicIsize = AtomicIsize::new(0);
static STARTED_AT: OnceLock<Instant> = OnceLock::new();
/// When we last told apps to re-add their icons (ms after start).
static BROADCAST_AT: AtomicU64 = AtomicU64::new(u64::MAX);
static CHANGES: OnceLock<Mutex<Sender<()>>> = OnceLock::new();

fn millis() -> u64 {
    STARTED_AT.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// True for a moment after we asked apps to re-add icons: the
/// "TaskbarCreated" message that causes is ours, not an Explorer restart.
pub fn is_own_broadcast() -> bool {
    let at = BROADCAST_AT.load(Ordering::Relaxed);
    at != u64::MAX && millis().saturating_sub(at) < 5000
}

fn host() -> Option<HWND> {
    let raw = HOST.load(Ordering::Relaxed);
    (raw != 0).then(|| to_hwnd(raw))
}

/// Explorer's real taskbar window (never ours).
pub fn explorer_tray() -> Option<HWND> {
    let cached = to_hwnd(EXPLORER.load(Ordering::Relaxed));
    if !cached.is_invalid() && unsafe { IsWindow(Some(cached)) }.as_bool() {
        return Some(cached);
    }
    let own = std::process::id();
    let mut after: Option<HWND> = None;
    loop {
        let found = unsafe { FindWindowExW(None, after, w!("Shell_TrayWnd"), PCWSTR::null()) }.ok()?;
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(found, Some(&mut pid)) };
        if pid != own {
            EXPLORER.store(found.0 as isize, Ordering::Relaxed);
            return Some(found);
        }
        after = Some(found);
    }
}

fn notify_changed() {
    if let Some(changes) = CHANGES.get() {
        if let Ok(changes) = changes.lock() {
            let _ = changes.send(());
        }
    }
}

fn text(buffer: &[u16]) -> String {
    let len = buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..len])
}

fn guid_of(data: &NotifyIconData) -> Option<GUID> {
    let has_guid_field = data.cb_size as usize >= std::mem::offset_of!(NotifyIconData, balloon_icon);
    (data.flags & NIF_GUID != 0 && has_guid_field && data.guid != GUID::zeroed()).then_some(data.guid)
}

fn find(entries: &[Entry], owner: isize, uid: u32, guid: Option<GUID>) -> Option<usize> {
    match guid {
        Some(guid) => entries.iter().position(|e| e.guid == Some(guid)),
        None => entries.iter().position(|e| e.owner == owner && e.uid == uid),
    }
}

fn apply(entry: &mut Entry, data: &NotifyIconData) {
    if data.flags & NIF_MESSAGE != 0 {
        entry.callback = data.callback_message;
    }
    if data.flags & NIF_ICON != 0 {
        let icon = HICON(data.hicon as usize as *mut core::ffi::c_void);
        entry.icon.icon = icons::icon_data_url(icon);
    }
    if data.flags & NIF_TIP != 0 {
        entry.icon.tip = text(&data.tip);
    }
    if data.flags & NIF_STATE != 0 && data.state_mask & NIS_HIDDEN != 0 {
        entry.hidden = data.state & NIS_HIDDEN != 0;
    }
}

/// One Shell_NotifyIcon call. Returns what the app should get back.
fn handle(message: u32, data: &NotifyIconData) -> bool {
    let owner = data.hwnd as isize;
    let guid = guid_of(data);
    let Ok(mut entries) = ENTRIES.lock() else { return false };
    let index = find(&entries, owner, data.uid, guid);
    let ok = match message {
        NIM_ADD | NIM_MODIFY => match index {
            Some(i) => {
                apply(&mut entries[i], data);
                true
            }
            None if message == NIM_ADD => {
                let mut pid = 0u32;
                unsafe { GetWindowThreadProcessId(to_hwnd(owner), Some(&mut pid)) };
                let exe = windows_tracker::exe_of_pid(pid);
                let key = match guid {
                    Some(guid) => format!("{guid:?}"),
                    None => format!("{}#{}", exe.to_lowercase(), data.uid),
                };
                let id = match guid {
                    Some(guid) => format!("{guid:?}"),
                    None => format!("{owner}:{}", data.uid),
                };
                let mut entry = Entry {
                    owner,
                    uid: data.uid,
                    guid,
                    callback: 0,
                    version: 0,
                    pid,
                    hidden: false,
                    icon: TrayIcon { id, key, exe, tip: String::new(), icon: None },
                };
                apply(&mut entry, data);
                entries.push(entry);
                true
            }
            None => false,
        },
        NIM_DELETE => match index {
            Some(i) => {
                entries.remove(i);
                true
            }
            None => false,
        },
        NIM_SETVERSION => match index {
            Some(i) => {
                entries[i].version = data.version;
                true
            }
            None => false,
        },
        _ => true,
    };
    drop(entries);
    if ok && message != NIM_SETVERSION {
        notify_changed();
    }
    ok
}

/// Visible icons, in the order apps added them.
pub fn list() -> Vec<TrayIcon> {
    ENTRIES
        .lock()
        .map(|entries| entries.iter().filter(|e| !e.hidden).map(|e| e.icon.clone()).collect())
        .unwrap_or_default()
}

/// Forget icons whose app is gone (it crashed or forgot to remove them).
fn remove_dead() {
    let removed = match ENTRIES.lock() {
        Ok(mut entries) => {
            let before = entries.len();
            entries.retain(|e| unsafe { IsWindow(Some(to_hwnd(e.owner))) }.as_bool());
            before != entries.len()
        }
        Err(_) => false,
    };
    if removed {
        notify_changed();
    }
}

/// Keep our window first in line for FindWindow("Shell_TrayWnd"), and the
/// same size as Explorer's (some apps read it to place their pop-ups).
fn keep_first() {
    let (Some(host), Some(explorer)) = (host(), explorer_tray()) else { return };
    let first = unsafe { FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) }.ok();
    let mut rect = RECT::default();
    let _ = unsafe { GetWindowRect(explorer, &mut rect) };
    if first != Some(host) {
        unsafe {
            let _ = SetWindowPos(
                host,
                Some(HWND_TOPMOST),
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                SWP_NOACTIVATE,
            );
        }
    }
}

fn forward(msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(explorer) = explorer_tray() else { return LRESULT(0) };
    unsafe {
        if InSendMessage().as_bool() {
            let mut result = 0usize;
            SendMessageTimeoutW(explorer, msg, wparam, lparam, SMTO_ABORTIFHUNG, 3000, Some(&mut result));
            LRESULT(result as isize)
        } else {
            let _ = PostMessageW(Some(explorer), msg, wparam, lparam);
            LRESULT(0)
        }
    }
}

unsafe extern "system" fn host_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_COPYDATA => {
            // Explorer first, so it always has the same icons we do.
            let explorer_result = forward(msg, wparam, lparam);
            let copy = unsafe { &*(lparam.0 as *const COPYDATASTRUCT) };
            let fixed = std::mem::offset_of!(TrayMessage, data) + std::mem::offset_of!(NotifyIconData, tip);
            if copy.dwData == COPYDATA_TRAY && copy.cbData as usize >= fixed && !copy.lpData.is_null() {
                // Copy what the app sent into a full-size struct (older apps send less).
                let mut message: TrayMessage = unsafe { std::mem::zeroed() };
                let len = (copy.cbData as usize).min(std::mem::size_of::<TrayMessage>());
                unsafe {
                    std::ptr::copy_nonoverlapping(copy.lpData as *const u8, &mut message as *mut _ as *mut u8, len);
                }
                return LRESULT(handle(message.message, &message.data) as isize);
            }
            explorer_result
        }
        WM_TIMER => {
            keep_first();
            remove_dead();
            LRESULT(0)
        }
        WM_CLOSE => {
            let _ = unsafe { DestroyWindow(hwnd) };
            LRESULT(0)
        }
        WM_DESTROY => {
            HOST.store(0, Ordering::Relaxed);
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        // Commands and custom messages are meant for Explorer's taskbar.
        // Registered messages (0xC000+) are broadcasts Explorer gets anyway.
        WM_COMMAND => forward(msg, wparam, lparam),
        _ if (WM_USER..0xC000).contains(&msg) => forward(msg, wparam, lparam),
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn run_host() {
    unsafe {
        let Ok(module) = GetModuleHandleW(None) else { return };
        let class = WNDCLASSW {
            lpfnWndProc: Some(host_proc),
            hInstance: module.into(),
            lpszClassName: w!("Shell_TrayWnd"),
            ..Default::default()
        };
        RegisterClassW(&class);
        let Ok(hwnd) = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            w!("Shell_TrayWnd"),
            w!(""),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(module.into()),
            None,
        ) else {
            return;
        };
        HOST.store(hwnd.0 as isize, Ordering::Relaxed);
        keep_first();
        SetTimer(Some(hwnd), 1, 3000, None);

        // Ask every app to add its icons again; now they reach us too.
        BROADCAST_AT.store(millis(), Ordering::Relaxed);
        let created = RegisterWindowMessageW(w!("TaskbarCreated"));
        let _ = PostMessageW(Some(HWND_BROADCAST), created, WPARAM(0), LPARAM(0));

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

pub fn start(listener: Listener) {
    millis();
    let (tx, rx) = channel::<()>();
    let _ = CHANGES.set(Mutex::new(tx));
    // Icons often change in bursts (many apps at login, animated icons):
    // send the UI at most ~10 updates a second.
    std::thread::spawn(move || {
        while rx.recv().is_ok() {
            std::thread::sleep(Duration::from_millis(100));
            while rx.try_recv().is_ok() {}
            listener(list());
        }
    });
    std::thread::spawn(run_host);
}

pub fn stop() {
    if let Some(host) = host() {
        unsafe {
            let _ = PostMessageW(Some(host), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}

/// Click on a tray icon, as Explorer would report it to the app.
/// `x`, `y` are screen pixels (apps open their menu there).
pub fn click(id: &str, button: &str, x: i32, y: i32) {
    let target = ENTRIES.lock().ok().and_then(|entries| {
        entries.iter().find(|e| e.icon.id == id).map(|e| (e.owner, e.uid, e.callback, e.version, e.pid))
    });
    let Some((owner, uid, callback, version, pid)) = target else { return };
    let owner_hwnd = to_hwnd(owner);
    if !unsafe { IsWindow(Some(owner_hwnd)) }.as_bool() {
        remove_dead();
        return;
    }
    if callback == 0 {
        return;
    }
    let mut messages: Vec<u32> = match button {
        "right" => vec![WM_RBUTTONDOWN, WM_RBUTTONUP],
        "double" => vec![WM_LBUTTONDBLCLK, WM_LBUTTONUP],
        "middle" => vec![WM_MBUTTONDOWN, WM_MBUTTONUP],
        _ => vec![WM_LBUTTONDOWN, WM_LBUTTONUP],
    };
    if version >= 4 {
        match button {
            "right" => messages.push(WM_CONTEXTMENU),
            "left" => messages.push(NIN_SELECT),
            _ => {}
        }
    }
    unsafe {
        // We just got the click, so we may let the app come to the front
        // (its menu or window needs that).
        let _ = AllowSetForegroundWindow(pid);
        for message in messages {
            let (wparam, lparam) = if version >= 4 {
                let anchor = (y as u16 as usize) << 16 | (x as u16 as usize);
                (anchor, ((uid as usize & 0xFFFF) << 16 | message as usize) as isize)
            } else {
                (uid as usize, message as isize)
            };
            let _ = SendNotifyMessageW(owner_hwnd, callback, WPARAM(wparam), LPARAM(lparam));
        }
    }
}
