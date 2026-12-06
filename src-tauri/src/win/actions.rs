//! Things the bar does to other windows and to Windows itself.

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_LWIN,
    VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK, VK_MENU,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, IsIconic, PostMessageW, SetForegroundWindow, ShowWindow, SW_MINIMIZE, SW_RESTORE,
    SW_SHOWNORMAL, WM_CLOSE,
};

fn to_hwnd(raw: isize) -> HWND {
    HWND(raw as *mut core::ffi::c_void)
}

fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn send_keys(inputs: &[INPUT]) {
    unsafe {
        SendInput(inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

/// Bring a window to the front, restoring it if minimized.
pub fn focus(raw: isize) {
    let hwnd = to_hwnd(raw);
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        if !SetForegroundWindow(hwnd).as_bool() {
            // Windows only lets the process with the last input take focus.
            // A tap of Alt counts as input and unlocks it.
            send_keys(&[key(VK_MENU, false), key(VK_MENU, true)]);
            let _ = SetForegroundWindow(hwnd);
        }
    }
}

pub fn minimize(raw: isize) {
    unsafe {
        let _ = ShowWindow(to_hwnd(raw), SW_MINIMIZE);
    }
}

/// Dock click: minimize if it is the active window, otherwise bring it up.
pub fn toggle(raw: isize, last_active: Option<isize>) {
    let is_front = last_active == Some(raw) || unsafe { GetForegroundWindow() } == to_hwnd(raw);
    let minimized = unsafe { IsIconic(to_hwnd(raw)).as_bool() };
    if is_front && !minimized {
        minimize(raw);
    } else {
        focus(raw);
    }
}

/// Politely ask a window to close (the app may still ask to save).
pub fn close(raw: isize) {
    unsafe {
        let _ = PostMessageW(Some(to_hwnd(raw)), WM_CLOSE, WPARAM(0), LPARAM(0));
    }
}

/// Start an app (pinned item or "new window").
pub fn launch(exe: &str) {
    let path: Vec<u16> = exe.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        ShellExecuteW(None, w!("open"), PCWSTR(path.as_ptr()), None, None, SW_SHOWNORMAL);
    }
}

/// Open a file with its default app (Notepad if none is set).
pub fn open_file(path: &str) {
    let file: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let result = ShellExecuteW(None, w!("open"), PCWSTR(file.as_ptr()), None, None, SW_SHOWNORMAL);
        if (result.0 as isize) <= 32 {
            ShellExecuteW(None, w!("open"), w!("notepad.exe"), PCWSTR(file.as_ptr()), None, SW_SHOWNORMAL);
        }
    }
}

/// Open the Windows Start menu, exactly as the Win key does.
pub fn open_start() {
    send_keys(&[key(VK_LWIN, false), key(VK_LWIN, true)]);
}

/// Open Windows Search (Win+S).
pub fn open_search() {
    let s = VIRTUAL_KEY(b'S' as u16);
    send_keys(&[key(VK_LWIN, false), key(s, false), key(s, true), key(VK_LWIN, true)]);
}

/// Win + a letter (A = quick settings, N = notifications).
fn win_shortcut(letter: u8) {
    let key_code = VIRTUAL_KEY(letter as u16);
    send_keys(&[key(VK_LWIN, false), key(key_code, false), key(key_code, true), key(VK_LWIN, true)]);
}

pub fn open_quick_settings() {
    win_shortcut(b'A');
}

pub fn open_notifications() {
    win_shortcut(b'N');
}

/// The same media keys a keyboard has: Windows sends them to whatever
/// app is playing.
pub fn media_key(action: &str) {
    let vk = match action {
        "playPause" => VK_MEDIA_PLAY_PAUSE,
        "next" => VK_MEDIA_NEXT_TRACK,
        "previous" => VK_MEDIA_PREV_TRACK,
        _ => return,
    };
    send_keys(&[key(vk, false), key(vk, true)]);
}

/// Opens a Windows Settings page. Only known pages are allowed.
pub fn open_settings_page(page: &str) {
    const ALLOWED: [&str; 6] = ["network-wifi", "network", "bluetooth", "sound", "batterysaver", "display"];
    if ALLOWED.contains(&page) {
        launch(&format!("ms-settings:{page}"));
    }
}
