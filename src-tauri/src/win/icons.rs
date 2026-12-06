//! App name and icon for an executable, read once and cached.
//! Icons are extracted at 64px and sent to the UI as PNG data URLs.

use std::collections::HashMap;
use std::sync::Mutex;

use serde::Serialize;
use windows::core::PCWSTR;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, HGDIOBJ,
};
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, PrivateExtractIconsW, HICON, ICONINFO};

const ICON_SIZE: i32 = 64;

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AppMeta {
    pub exe: String,
    pub name: String,
    /// `data:image/png;base64,...`, or None when the exe has no usable icon.
    pub icon: Option<String>,
}

static CACHE: Mutex<Option<HashMap<String, AppMeta>>> = Mutex::new(None);

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn app_meta(exe: &str) -> AppMeta {
    if let Ok(mut cache) = CACHE.lock() {
        if let Some(found) = cache.get_or_insert_with(HashMap::new).get(exe) {
            return found.clone();
        }
    }
    let is_exe = exe.to_ascii_lowercase().ends_with(".exe");
    let shell = (!is_exe).then(|| super::app_ids::shell_meta(exe)).flatten();
    let meta = match shell {
        // Store apps, web apps and pinned shortcuts: the shell knows them.
        Some((name, icon)) => AppMeta { exe: exe.to_string(), name, icon },
        None => AppMeta {
            exe: exe.to_string(),
            name: file_description(exe).unwrap_or_else(|| file_stem(exe)),
            icon: extract_icon(exe),
        },
    };
    if let Ok(mut cache) = CACHE.lock() {
        cache.get_or_insert_with(HashMap::new).insert(exe.to_string(), meta.clone());
    }
    meta
}

fn file_stem(exe: &str) -> String {
    std::path::Path::new(exe)
        .file_stem()
        .map(|stem| stem.to_string_lossy().to_string())
        .unwrap_or_else(|| exe.to_string())
}

/// "Visual Studio Code" instead of "Code.exe", from the exe's version info.
fn file_description(exe: &str) -> Option<String> {
    let path = wide(exe);
    unsafe {
        let size = GetFileVersionInfoSizeW(PCWSTR(path.as_ptr()), None);
        if size == 0 {
            return None;
        }
        let mut block = vec![0u8; size as usize];
        GetFileVersionInfoW(PCWSTR(path.as_ptr()), None, size, block.as_mut_ptr() as *mut core::ffi::c_void).ok()?;

        let mut translation: *mut core::ffi::c_void = std::ptr::null_mut();
        let mut len = 0u32;
        let query = wide("\\VarFileInfo\\Translation");
        if !VerQueryValueW(block.as_ptr() as *const core::ffi::c_void, PCWSTR(query.as_ptr()), &mut translation, &mut len)
            .as_bool()
            || len < 4
        {
            return None;
        }
        let pair = translation as *const u16;
        let (lang, codepage) = (*pair, *pair.add(1));

        let key = wide(&format!("\\StringFileInfo\\{lang:04x}{codepage:04x}\\FileDescription"));
        let mut value: *mut core::ffi::c_void = std::ptr::null_mut();
        let mut chars = 0u32;
        if !VerQueryValueW(block.as_ptr() as *const core::ffi::c_void, PCWSTR(key.as_ptr()), &mut value, &mut chars)
            .as_bool()
            || chars == 0
        {
            return None;
        }
        let text = std::slice::from_raw_parts(value as *const u16, chars as usize);
        let name = String::from_utf16_lossy(text).trim_end_matches('\0').trim().to_string();
        (!name.is_empty()).then_some(name)
    }
}

fn extract_icon(exe: &str) -> Option<String> {
    let mut path = [0u16; 260];
    let encoded: Vec<u16> = exe.encode_utf16().collect();
    if encoded.len() >= path.len() {
        return None;
    }
    path[..encoded.len()].copy_from_slice(&encoded);

    let mut icons = [HICON::default(); 1];
    let count = unsafe { PrivateExtractIconsW(&path, 0, ICON_SIZE, ICON_SIZE, Some(&mut icons), None, 0) };
    if count == 0 || count == u32::MAX || icons[0].is_invalid() {
        return None;
    }
    let rgba = icon_to_rgba(icons[0], ICON_SIZE);
    unsafe {
        let _ = DestroyIcon(icons[0]);
    }
    let rgba = rgba?;
    let png = encode_png(&rgba, ICON_SIZE as u32, ICON_SIZE as u32)?;
    Some(super::encode::data_url("image/png", &png))
}

/// Any icon handle (for example a tray icon another app owns) as a PNG data
/// URL, at the icon's own size. The UI scales it.
pub fn icon_data_url(icon: HICON) -> Option<String> {
    if icon.is_invalid() {
        return None;
    }
    let size = icon_size(icon)?.clamp(16, 128);
    let rgba = icon_to_rgba(icon, size)?;
    let png = encode_png(&rgba, size as u32, size as u32)?;
    Some(super::encode::data_url("image/png", &png))
}

fn icon_size(icon: HICON) -> Option<i32> {
    unsafe {
        let mut info = ICONINFO::default();
        GetIconInfo(icon, &mut info).ok()?;
        let mut bitmap = BITMAP::default();
        let source = if info.hbmColor.is_invalid() { info.hbmMask } else { info.hbmColor };
        let read = GetObjectW(
            HGDIOBJ(source.0),
            std::mem::size_of::<BITMAP>() as i32,
            Some(&mut bitmap as *mut BITMAP as *mut core::ffi::c_void),
        );
        for handle in [info.hbmColor, info.hbmMask] {
            if !handle.is_invalid() {
                let _ = DeleteObject(HGDIOBJ(handle.0));
            }
        }
        (read > 0 && bitmap.bmWidth > 0).then_some(bitmap.bmWidth)
    }
}

fn icon_to_rgba(icon: HICON, size: i32) -> Option<Vec<u8>> {
    unsafe {
        let mut info = ICONINFO::default();
        GetIconInfo(icon, &mut info).ok()?;
        let color = info.hbmColor;
        let mask = info.hbmMask;

        let dc = CreateCompatibleDC(None);
        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size,
                biHeight: -size, // top-down rows
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels = vec![0u8; (size * size * 4) as usize];
        let lines = if color.is_invalid() {
            0
        } else {
            GetDIBits(
                dc,
                color,
                0,
                size as u32,
                Some(pixels.as_mut_ptr() as *mut core::ffi::c_void),
                &mut bmi,
                DIB_RGB_COLORS,
            )
        };

        // Old-style icons have no alpha channel: build it from the mask.
        let has_alpha = pixels.chunks(4).any(|px| px[3] != 0);
        if lines > 0 && !has_alpha && !mask.is_invalid() {
            let mut mask_pixels = vec![0u8; (size * size * 4) as usize];
            let mut mask_bmi = bmi;
            GetDIBits(
                dc,
                mask,
                0,
                size as u32,
                Some(mask_pixels.as_mut_ptr() as *mut core::ffi::c_void),
                &mut mask_bmi,
                DIB_RGB_COLORS,
            );
            for (px, m) in pixels.chunks_mut(4).zip(mask_pixels.chunks(4)) {
                px[3] = if m[0] == 0 { 255 } else { 0 };
            }
        }

        let _ = DeleteDC(dc);
        if !color.is_invalid() {
            let _ = DeleteObject(HGDIOBJ(color.0));
        }
        if !mask.is_invalid() {
            let _ = DeleteObject(HGDIOBJ(mask.0));
        }
        if lines == 0 {
            return None;
        }
        // BGRA -> RGBA
        for px in pixels.chunks_mut(4) {
            px.swap(0, 2);
        }
        Some(pixels)
    }
}

pub(crate) fn encode_png(rgba: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(rgba).ok()?;
    }
    Some(out)
}
