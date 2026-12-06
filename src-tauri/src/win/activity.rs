//! Live activity for the island:
//! - which apps use the camera or the microphone right now, from Windows'
//!   own privacy record (the same one Settings › Privacy and the tray's
//!   microphone icon read);
//! - that something was copied, and what kind of thing. What was copied is
//!   never read, and copies that ask not to be watched (password managers)
//!   are skipped.
//!
//! A few registry reads and one counter, once a second on a background
//! thread, and only while the island wants them. Only changes go out.

use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde::Serialize;
use windows::core::{w, PCWSTR};
use windows::Win32::System::DataExchange::{GetClipboardSequenceNumber, IsClipboardFormatAvailable, RegisterClipboardFormatW};
use windows::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_READ, RRF_RT_REG_QWORD,
};

use crate::config::{self, TopBarMode};

const INTERVAL: Duration = Duration::from_secs(1);
const STORE: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore";

// Standard clipboard formats.
const CF_TEXT: u32 = 1;
const CF_BITMAP: u32 = 2;
const CF_DIB: u32 = 8;
const CF_UNICODETEXT: u32 = 13;
const CF_HDROP: u32 = 15;
const CF_DIBV5: u32 = 17;

/// An app using the camera or the microphone.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct User {
    /// A desktop app's exe path, so the UI can show its name and icon.
    pub exe: Option<String>,
    /// A Store app's package family ("MSTeams_8wekyb3d8bbwe").
    pub package: Option<String>,
}

#[derive(Serialize, Clone, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct Activity {
    pub camera: Vec<User>,
    pub microphone: Vec<User>,
    /// Goes up by one for every copy seen since Dockline started.
    pub copies: u32,
    /// What the last copy was: "text", "image", "files" or "other".
    pub copied: Option<String>,
}

type Listener = Box<dyn Fn(&Activity) + Send + Sync>;

static LISTENER: OnceLock<Listener> = OnceLock::new();
static CURRENT: Mutex<Option<Activity>> = Mutex::new(None);

pub fn current() -> Activity {
    CURRENT.lock().ok().and_then(|c| c.clone()).unwrap_or_default()
}

struct Key(HKEY);

impl Key {
    fn open(parent: HKEY, path: &str) -> Option<Self> {
        let wide = wide(path);
        let mut key = HKEY::default();
        let result = unsafe { RegOpenKeyExW(parent, PCWSTR(wide.as_ptr()), Some(0), KEY_READ, &mut key) };
        result.is_ok().then_some(Self(key))
    }

    fn subkeys(&self) -> Vec<String> {
        let mut names = Vec::new();
        for index in 0..4096u32 {
            let mut buffer = [0u16; 512];
            let mut len = buffer.len() as u32;
            let result = unsafe {
                RegEnumKeyExW(
                    self.0,
                    index,
                    Some(windows::core::PWSTR(buffer.as_mut_ptr())),
                    &mut len,
                    None,
                    None,
                    None,
                    None,
                )
            };
            if result.is_err() {
                break;
            }
            names.push(String::from_utf16_lossy(&buffer[..(len as usize).min(buffer.len())]));
        }
        names
    }

    fn qword(&self, name: PCWSTR) -> Option<u64> {
        let mut value = 0u64;
        let mut size = 8u32;
        unsafe {
            RegGetValueW(
                self.0,
                PCWSTR::null(),
                name,
                RRF_RT_REG_QWORD,
                None,
                Some(&mut value as *mut u64 as *mut core::ffi::c_void),
                Some(&mut size),
            )
            .ok()
            .ok()?;
        }
        Some(value)
    }

    /// Windows writes when an app started and stopped using the device;
    /// started and not stopped yet means in use now.
    fn in_use(&self) -> bool {
        let start = self.qword(w!("LastUsedTimeStart")).unwrap_or(0);
        let stop = self.qword(w!("LastUsedTimeStop")).unwrap_or(1);
        start != 0 && stop == 0
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// The desktop app behind a "NonPackaged" entry: its path with '#' for '\'.
fn exe_of(entry: &str) -> String {
    entry.replace('#', "\\")
}

/// Apps using one device ("webcam", "microphone") now.
fn users(capability: &str) -> Vec<User> {
    let Some(root) = Key::open(HKEY_CURRENT_USER, &format!("{STORE}\\{capability}")) else { return Vec::new() };
    let mut found = Vec::new();
    for name in root.subkeys() {
        if name.eq_ignore_ascii_case("NonPackaged") {
            let Some(desktop) = Key::open(root.0, &name) else { continue };
            for entry in desktop.subkeys() {
                if Key::open(desktop.0, &entry).is_some_and(|key| key.in_use()) {
                    found.push(User { exe: Some(exe_of(&entry)), package: None });
                }
            }
        } else if Key::open(root.0, &name).is_some_and(|key| key.in_use()) {
            found.push(User { exe: None, package: Some(name) });
        }
    }
    found
}

/// What kind of thing is on the clipboard, without opening it.
fn clipboard_kind() -> &'static str {
    let has = |format: u32| unsafe { IsClipboardFormatAvailable(format) }.is_ok();
    if has(CF_HDROP) {
        "files"
    } else if has(CF_DIB) || has(CF_DIBV5) || has(CF_BITMAP) {
        "image"
    } else if has(CF_UNICODETEXT) || has(CF_TEXT) {
        "text"
    } else {
        "other"
    }
}

fn publish(next: Activity) {
    let changed = match CURRENT.lock() {
        Ok(mut current) => {
            if current.as_ref() == Some(&next) {
                false
            } else {
                *current = Some(next.clone());
                true
            }
        }
        Err(_) => false,
    };
    if changed {
        if let Some(listener) = LISTENER.get() {
            listener(&next);
        }
    }
}

/// Does the island show any of this now?
fn wanted() -> (bool, bool) {
    let cfg = config::current();
    let island = cfg.top_bar.enabled && cfg.top_bar.mode == TopBarMode::Collapsed;
    (island && cfg.top_bar.live.privacy, island && cfg.top_bar.live.copy)
}

pub fn start(listener: Listener) {
    let _ = LISTENER.set(listener);
    std::thread::spawn(|| {
        // Password managers mark their copies with this format.
        let private = unsafe { RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing")) };
        let mut sequence = unsafe { GetClipboardSequenceNumber() };
        let mut copies = 0u32;
        let mut copied: Option<String> = None;
        loop {
            std::thread::sleep(INTERVAL);
            let (privacy, copy) = wanted();
            let now = unsafe { GetClipboardSequenceNumber() };
            if now != sequence {
                sequence = now;
                let hidden = private != 0 && unsafe { IsClipboardFormatAvailable(private) }.is_ok();
                if copy && !hidden {
                    copies = copies.wrapping_add(1);
                    copied = Some(clipboard_kind().to_string());
                }
            }
            // Nothing to show on top of a full-screen app.
            if super::fullscreen::current().is_some() {
                continue;
            }
            let (camera, microphone) =
                if privacy { (users("webcam"), users("microphone")) } else { (Vec::new(), Vec::new()) };
            publish(Activity { camera, microphone, copies, copied: copied.clone() });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::exe_of;

    #[test]
    fn desktop_entries_are_paths() {
        assert_eq!(exe_of("C:#Program Files#Zoom#bin#Zoom.exe"), "C:\\Program Files\\Zoom\\bin\\Zoom.exe");
    }
}
