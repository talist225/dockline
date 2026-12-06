//! Windows' own light/dark mode and accent color (which Windows can take
//! from the wallpaper: Settings → Personalization → Colors → Automatic).
//! Read from the registry when Windows says colors changed; no polling.

use serde::Serialize;
use windows::core::{w, PCWSTR};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RRF_RT_REG_DWORD};

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SystemColors {
    /// Windows (the shell: taskbar, Start) is in light mode.
    pub light: bool,
    /// Accent shades: a lighter one that reads on dark surfaces, a darker
    /// one that reads on light surfaces. `#rrggbb`.
    pub accent_on_dark: String,
    pub accent_on_light: String,
}

fn dword(key: PCWSTR, name: PCWSTR) -> Option<u32> {
    let mut value = 0u32;
    let mut size = 4u32;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            name,
            RRF_RT_REG_DWORD,
            None,
            Some(&mut value as *mut u32 as *mut core::ffi::c_void),
            Some(&mut size),
        )
        .ok()
        .ok()?;
    }
    Some(value)
}

fn palette() -> Option<[u8; 32]> {
    let mut bytes = [0u8; 32];
    let mut size = 32u32;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Accent"),
            w!("AccentPalette"),
            RRF_RT_REG_BINARY,
            None,
            Some(bytes.as_mut_ptr() as *mut core::ffi::c_void),
            Some(&mut size),
        )
        .ok()
        .ok()?;
    }
    (size >= 32).then_some(bytes)
}

fn hex(r: u8, g: u8, b: u8) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// AccentPalette holds 8 RGBA colors from lightest to darkest:
/// light3, light2, light1, accent, dark1, dark2, dark3, (unused).
pub fn shades_from_palette(p: &[u8; 32]) -> (String, String) {
    let at = |i: usize| hex(p[i * 4], p[i * 4 + 1], p[i * 4 + 2]);
    (at(1), at(4))
}

pub fn read() -> SystemColors {
    let personalize = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    let light = dword(personalize, w!("SystemUsesLightTheme")).unwrap_or(0) != 0;
    let (accent_on_dark, accent_on_light) = match palette() {
        Some(p) => shades_from_palette(&p),
        None => {
            // DWM's accent is 0xAABBGGRR.
            let abgr = dword(w!("Software\\Microsoft\\Windows\\DWM"), w!("AccentColor")).unwrap_or(0xFFFF9BA9);
            let color = hex(abgr as u8, (abgr >> 8) as u8, (abgr >> 16) as u8);
            (color.clone(), color)
        }
    };
    SystemColors { light, accent_on_dark, accent_on_light }
}
