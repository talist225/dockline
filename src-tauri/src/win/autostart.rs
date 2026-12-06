//! Start with Windows: one value under HKCU\...\Run (no admin needed).
//!
//! The uninstaller removes that value, and an upgrade runs the uninstaller
//! too. So the wish itself is kept as a small file next to the settings, and
//! the app puts the value back when it starts (see `heal`).

use std::path::Path;

use windows::core::{w, PCWSTR};
use windows::Win32::System::Registry::{
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ,
};

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const NAME: PCWSTR = w!("TalTaskbar");
/// Present while "start with Windows" is on.
const MARKER: &str = "autostart-on";

fn command() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    Some(format!("\"{}\"", exe.display()))
}

fn stored() -> Option<String> {
    unsafe {
        let mut size = 0u32;
        if RegGetValueW(HKEY_CURRENT_USER, RUN, NAME, RRF_RT_REG_SZ, None, None, Some(&mut size)).is_err() || size == 0 {
            return None;
        }
        let mut buffer = vec![0u16; size as usize / 2 + 1];
        let mut bytes = (buffer.len() * 2) as u32;
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            NAME,
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr() as *mut core::ffi::c_void),
            Some(&mut bytes),
        )
        .ok()
        .ok()?;
        let len = buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len());
        Some(String::from_utf16_lossy(&buffer[..len]))
    }
}

/// (on, points at this copy of the app)
pub fn state() -> (bool, bool) {
    match stored() {
        Some(value) => (true, command().is_some_and(|ours| ours.eq_ignore_ascii_case(&value))),
        None => (false, false),
    }
}

pub fn set(on: bool) -> Result<(), String> {
    unsafe {
        if on {
            let value = command().ok_or("exe path unknown")?;
            let wide: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN,
                NAME,
                REG_SZ.0,
                Some(wide.as_ptr() as *const core::ffi::c_void),
                (wide.len() * 2) as u32,
            )
            .ok()
            .map_err(|e| e.to_string())
        } else {
            let result = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME);
            // Already off is fine.
            if result.is_ok() || result.0 == 2 { Ok(()) } else { Err(format!("{result:?}")) }
        }
    }
}

/// Turn it on or off and remember the choice in `dir` (the settings folder).
pub fn set_and_remember(dir: Option<&Path>, on: bool) -> Result<(), String> {
    set(on)?;
    if let Some(dir) = dir {
        let marker = dir.join(MARKER);
        if on {
            let _ = std::fs::write(marker, "");
        } else {
            let _ = std::fs::remove_file(marker);
        }
    }
    Ok(())
}

/// At startup: put the value back after an upgrade removed it, and point it
/// at this copy when the one it names is gone (the app moved or was renamed).
pub fn heal(dir: &Path) {
    match stored() {
        None if dir.join(MARKER).exists() => {
            let _ = set(true);
        }
        Some(value) => {
            let target = value.trim().trim_matches('"').to_string();
            if !Path::new(&target).exists() {
                let _ = set(true);
            }
            let _ = std::fs::write(dir.join(MARKER), "");
        }
        None => {}
    }
}
