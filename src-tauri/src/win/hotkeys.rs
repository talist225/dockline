//! Win+1..9 and Win+0 open the dock's apps, like the Windows taskbar
//! (Shift as well: a new window). Windows keeps these keys for its own
//! hidden taskbar, so a low-level keyboard hook takes them first.
//!
//! The hook looks only at the Win key and at digits pressed while Win is
//! down. Everything else passes straight through, and nothing typed is kept.
//! Holding Win alone for a moment shows the numbers on the dock.

use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicUsize, Ordering};

use serde::Serialize;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_EXTENDEDKEY,
    KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetForegroundWindow, KillTimer, SetTimer, SetWindowsHookExW, UnhookWindowsHookEx, HC_ACTION, HHOOK,
    KBDLLHOOKSTRUCT, LLKHF_INJECTED, WH_KEYBOARD_LL, WM_KEYDOWN, WM_SYSKEYDOWN,
};

use crate::config;

/// Holding Win alone this long shows the numbers.
const HINT_DELAY_MS: u32 = 650;
/// An unassigned key: pressing it while Win is down tells Windows the Win
/// press was part of a shortcut, so the Start menu stays closed.
const MASK_KEY: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);

static HOOK: AtomicIsize = AtomicIsize::new(0);
static WIN_DOWN: AtomicBool = AtomicBool::new(false);
/// A digit was taken during this Win press.
static USED: AtomicBool = AtomicBool::new(false);
static HINTS: AtomicBool = AtomicBool::new(false);
static HINT_TIMER: AtomicUsize = AtomicUsize::new(0);

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Activate {
    /// 0 for Win+1 ... 9 for Win+0.
    index: usize,
    new_window: bool,
}

/// Install or remove the hook to match the settings. Main thread.
pub fn sync() {
    let wanted = config::current().dock.enabled && config::current().dock.shortcuts;
    let installed = HOOK.load(Ordering::SeqCst);
    unsafe {
        if wanted && installed == 0 {
            let module = GetModuleHandleW(None).ok();
            if let Ok(hook) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), module.map(|m| m.into()), 0) {
                HOOK.store(hook.0 as isize, Ordering::SeqCst);
            }
        } else if !wanted && installed != 0 {
            let _ = UnhookWindowsHookEx(HHOOK(installed as *mut core::ffi::c_void));
            HOOK.store(0, Ordering::SeqCst);
            WIN_DOWN.store(false, Ordering::SeqCst);
            set_hints(false);
        }
    }
}

pub fn stop() {
    let installed = HOOK.swap(0, Ordering::SeqCst);
    if installed != 0 {
        unsafe {
            let _ = UnhookWindowsHookEx(HHOOK(installed as *mut core::ffi::c_void));
        }
    }
}

fn key(vk: VIRTUAL_KEY, up: bool, extended: bool) -> INPUT {
    let mut flags = if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) };
    if extended {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } },
    }
}

fn pressed(vk: VIRTUAL_KEY) -> bool {
    let state = unsafe { GetAsyncKeyState(vk.0 as i32) };
    state < 0
}

fn set_hints(on: bool) {
    if HINTS.swap(on, Ordering::SeqCst) != on {
        super::bars::emit_all("dock-hints", on);
    }
}

fn cancel_hint_timer() {
    let timer = HINT_TIMER.swap(0, Ordering::SeqCst);
    if timer != 0 {
        unsafe {
            let _ = KillTimer(None, timer);
        }
    }
}

unsafe extern "system" fn on_hint_timer(_hwnd: HWND, _msg: u32, _id: usize, _time: u32) {
    cancel_hint_timer();
    if WIN_DOWN.load(Ordering::SeqCst) && !USED.load(Ordering::SeqCst) {
        set_hints(true);
    }
}

/// The dock on the screen you're working on gets the key.
fn target_monitor() -> String {
    let foreground = unsafe { GetForegroundWindow() };
    super::monitors::of_window(foreground)
        .or_else(super::monitors::primary)
        .map(|m| m.device)
        .unwrap_or_default()
}

unsafe extern "system" fn on_key(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let info = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        let injected = info.flags.0 & LLKHF_INJECTED.0 != 0;
        let message = wparam.0 as u32;
        let down = message == WM_KEYDOWN || message == WM_SYSKEYDOWN;
        let vk = VIRTUAL_KEY(info.vkCode as u16);
        if !injected && (vk == VK_LWIN || vk == VK_RWIN) {
            if down {
                if !WIN_DOWN.swap(true, Ordering::SeqCst) {
                    USED.store(false, Ordering::SeqCst);
                    cancel_hint_timer();
                    let timer = unsafe { SetTimer(None, 0, HINT_DELAY_MS, Some(on_hint_timer)) };
                    HINT_TIMER.store(timer, Ordering::SeqCst);
                }
            } else {
                WIN_DOWN.store(false, Ordering::SeqCst);
                cancel_hint_timer();
                set_hints(false);
                if USED.swap(false, Ordering::SeqCst) {
                    // Release Win ourselves, after the mask key, so Windows
                    // doesn't open Start for a "lonely" Win press.
                    let inputs = [key(MASK_KEY, false, false), key(MASK_KEY, true, false), key(vk, true, true)];
                    unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
                    return LRESULT(1);
                }
            }
        } else if !injected && WIN_DOWN.load(Ordering::SeqCst) {
            let digit = (0x30..=0x39).contains(&info.vkCode);
            if digit && !pressed(VK_CONTROL) && !pressed(VK_MENU) {
                if down {
                    cancel_hint_timer();
                    USED.store(true, Ordering::SeqCst);
                    let n = info.vkCode as usize - 0x30;
                    let payload = Activate { index: if n == 0 { 9 } else { n - 1 }, new_window: pressed(VK_SHIFT) };
                    super::bars::emit_to_dock(&target_monitor(), "dock-activate", payload);
                }
                return LRESULT(1);
            }
            // Another Win shortcut (Win+E, Win+Shift+S...): not ours.
            if vk != VK_SHIFT && vk.0 != 0xA0 && vk.0 != 0xA1 {
                cancel_hint_timer();
                set_hints(false);
            }
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}
