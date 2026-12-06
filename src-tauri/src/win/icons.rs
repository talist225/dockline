//! App name and icon for an executable, read once and cached.
//!
//! `app_meta` carries a small 64px icon that is good enough to show at once.
//! `app_icon` then gives the icon at exactly the device pixels it is drawn
//! at (size x hover scale x monitor scale), cut from the biggest frame the
//! app has, so the browser never has to stretch a bitmap. Those are cached in
//! memory and on disk, so the next start doesn't ask the shell again.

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
static SHARP: Mutex<Option<HashMap<(String, u32), Option<String>>>> = Mutex::new(None);

/// Smallest and biggest icon `app_icon` makes, in device pixels.
const SHARP_MIN: u32 = 16;
const SHARP_MAX: u32 = 256;
/// Icons of shell apps (no file date to compare) are read again after a week.
const SHELL_ICON_MAX_AGE: std::time::Duration = std::time::Duration::from_secs(7 * 24 * 3600);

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

/// The icon of an app (exe path or shell key) at `px` device pixels, as a PNG
/// data URL. None when the app has no icon; the UI then keeps the small one.
pub fn app_icon(exe: &str, px: u32) -> Option<String> {
    let px = px.clamp(SHARP_MIN, SHARP_MAX);
    let key = (exe.to_string(), px);
    if let Ok(mut cache) = SHARP.lock() {
        if let Some(found) = cache.get_or_insert_with(HashMap::new).get(&key) {
            return found.clone();
        }
    }
    let png = disk::load(exe, px).or_else(|| {
        let png = render_icon(exe, px)?;
        disk::store(exe, px, &png);
        Some(png)
    });
    let url = png.map(|png| super::encode::data_url("image/png", &png));
    if let Ok(mut cache) = SHARP.lock() {
        cache.get_or_insert_with(HashMap::new).insert(key, url.clone());
    }
    url
}

/// Read the icon at `px` or bigger and cut it down to exactly `px`.
fn render_icon(exe: &str, px: u32) -> Option<Vec<u8>> {
    // Small sizes: ask for that size, so the icon's own small frame is used.
    // Big ones: ask for the biggest frame and shrink it.
    let ask = (if px <= 48 { px } else { SHARP_MAX }) as i32;
    let (width, height, rgba) = super::app_ids::shell_image(exe, ask).or_else(|| {
        let is_exe = exe.to_ascii_lowercase().ends_with(".exe");
        if is_exe { extract_rgba(exe, ask) } else { None }
    })?;
    let (width, height, rgba) = trim_padding(width, height, rgba);
    if width <= px || height <= px || width != height {
        // Nothing bigger to cut from (or an odd shape): send what there is.
        return encode_png(&rgba, width, height);
    }
    let resized = resize_area(&rgba, width, height, px, px);
    encode_png(&resized, px, px)
}

/// An app with no big icon (Cursor, many small tools) gets its 32 or 48 px
/// icon drawn in the middle of an empty 256 px canvas, which the dock then
/// shows as a speck. When the drawn part is that small, cut the canvas down
/// to it (as a square, with a little room); the UI scales it up.
pub(crate) fn trim_padding(width: u32, height: u32, rgba: Vec<u8>) -> (u32, u32, Vec<u8>) {
    let (w, h) = (width as usize, height as usize);
    if rgba.len() < w * h * 4 || w < 64 || h < 64 {
        return (width, height, rgba);
    }
    let (mut left, mut top, mut right, mut bottom) = (w, h, 0usize, 0usize);
    for y in 0..h {
        for x in 0..w {
            if rgba[(y * w + x) * 4 + 3] > 8 {
                left = left.min(x);
                right = right.max(x + 1);
                top = top.min(y);
                bottom = bottom.max(y + 1);
            }
        }
    }
    if right <= left || bottom <= top {
        return (width, height, rgba);
    }
    let drawn = (right - left).max(bottom - top);
    // A real big icon fills most of its canvas (with its own margin).
    if drawn * 10 >= w.min(h) * 7 {
        return (width, height, rgba);
    }
    let side = ((drawn as f64 * 1.08).round() as usize).max(1);
    let cx2 = left + right; // twice the center, to stay in integers
    let cy2 = top + bottom;
    let x0 = cx2 as isize / 2 - side as isize / 2;
    let y0 = cy2 as isize / 2 - side as isize / 2;
    let mut out = vec![0u8; side * side * 4];
    for y in 0..side {
        let sy = y0 + y as isize;
        if sy < 0 || sy >= h as isize {
            continue;
        }
        for x in 0..side {
            let sx = x0 + x as isize;
            if sx < 0 || sx >= w as isize {
                continue;
            }
            let from = (sy as usize * w + sx as usize) * 4;
            let to = (y * side + x) * 4;
            out[to..to + 4].copy_from_slice(&rgba[from..from + 4]);
        }
    }
    (side as u32, side as u32, out)
}

/// Old-school extraction, for exes the shell can't give an image of.
fn extract_rgba(exe: &str, size: i32) -> Option<(u32, u32, Vec<u8>)> {
    let mut path = [0u16; 260];
    let encoded: Vec<u16> = exe.encode_utf16().collect();
    if encoded.len() >= path.len() {
        return None;
    }
    path[..encoded.len()].copy_from_slice(&encoded);
    let mut icons = [HICON::default(); 1];
    let count = unsafe { PrivateExtractIconsW(&path, 0, size, size, Some(&mut icons), None, 0) };
    if count == 0 || count == u32::MAX || icons[0].is_invalid() {
        return None;
    }
    let rgba = icon_to_rgba(icons[0], size);
    unsafe {
        let _ = DestroyIcon(icons[0]);
    }
    rgba.map(|rgba| (size as u32, size as u32, rgba))
}

/// Shrink straight RGBA by area averaging: every source pixel counts in
/// proportion to how much of the target pixel it covers. Done on
/// premultiplied colors, so transparent edges don't turn dark.
pub(crate) fn resize_area(src: &[u8], sw: u32, sh: u32, dw: u32, dh: u32) -> Vec<u8> {
    let (sw, sh, dw, dh) = (sw as usize, sh as usize, dw as usize, dh as usize);
    let sx = sw as f64 / dw as f64;
    let sy = sh as f64 / dh as f64;
    let mut out = vec![0u8; dw * dh * 4];
    for y in 0..dh {
        let y0 = y as f64 * sy;
        let y1 = (y0 + sy).min(sh as f64);
        for x in 0..dw {
            let x0 = x as f64 * sx;
            let x1 = (x0 + sx).min(sw as f64);
            let mut acc = [0f64; 4];
            let mut total = 0f64;
            let mut yy = y0.floor() as usize;
            while (yy as f64) < y1 && yy < sh {
                let wy = (y1.min(yy as f64 + 1.0) - y0.max(yy as f64)).max(0.0);
                let mut xx = x0.floor() as usize;
                while (xx as f64) < x1 && xx < sw {
                    let wx = (x1.min(xx as f64 + 1.0) - x0.max(xx as f64)).max(0.0);
                    let w = wx * wy;
                    let i = (yy * sw + xx) * 4;
                    let a = src[i + 3] as f64 / 255.0;
                    acc[0] += src[i] as f64 * a * w;
                    acc[1] += src[i + 1] as f64 * a * w;
                    acc[2] += src[i + 2] as f64 * a * w;
                    acc[3] += a * w;
                    total += w;
                    xx += 1;
                }
                yy += 1;
            }
            let o = (y * dw + x) * 4;
            if total > 0.0 && acc[3] > 0.0 {
                for c in 0..3 {
                    out[o + c] = (acc[c] / acc[3]).round().clamp(0.0, 255.0) as u8;
                }
                out[o + 3] = (acc[3] / total * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

/// PNGs made by `app_icon`, kept in %LOCALAPPDATA%\com.tal.taskbar\icons.
/// The file name holds the app, the size and the exe's date, so an updated
/// app gets a new file; stale files are simply never read again.
mod disk {
    use std::path::PathBuf;
    use std::time::SystemTime;

    fn dir() -> Option<PathBuf> {
        let base = std::env::var_os("LOCALAPPDATA")?;
        Some(PathBuf::from(base).join("com.tal.taskbar").join("icons"))
    }

    /// FNV-1a: stable across builds, unlike std's hasher.
    fn hash(text: &str) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in text.bytes() {
            h ^= byte as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        h
    }

    /// The cache file, and whether it is tied to a file date.
    fn file(exe: &str, px: u32) -> Option<(PathBuf, bool)> {
        let stamp = std::fs::metadata(exe)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
            .map(|d| d.as_secs());
        // "v2": icons drawn small on a big canvas are trimmed now; older
        // cached copies of those must not come back.
        let key = format!("v2|{}|{}", exe.to_lowercase(), stamp.unwrap_or(0));
        let name = format!("{:016x}-{px}.png", hash(&key));
        Some((dir()?.join(name), stamp.is_some()))
    }

    pub fn load(exe: &str, px: u32) -> Option<Vec<u8>> {
        let (path, dated) = file(exe, px)?;
        if !dated {
            let age = std::fs::metadata(&path).and_then(|m| m.modified()).ok()?.elapsed().ok()?;
            if age > super::SHELL_ICON_MAX_AGE {
                return None;
            }
        }
        std::fs::read(path).ok().filter(|bytes| bytes.starts_with(&[0x89, b'P', b'N', b'G']))
    }

    pub fn store(exe: &str, px: u32, png: &[u8]) {
        let Some((path, _)) = file(exe, px) else { return };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        // Write, then rename: a crash never leaves half a file behind.
        let temp = path.with_extension("tmp");
        if std::fs::write(&temp, png).is_ok() {
            let _ = std::fs::rename(&temp, &path);
        }
    }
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

#[cfg(test)]
mod tests {
    #[test]
    fn resize_area_keeps_flat_colors() {
        let src: Vec<u8> = std::iter::repeat([200u8, 100, 50, 255]).take(8 * 8).flatten().collect();
        let out = super::resize_area(&src, 8, 8, 3, 3);
        assert_eq!(out.len(), 3 * 3 * 4);
        assert!(out.chunks(4).all(|px| px == [200, 100, 50, 255]));
    }

    #[test]
    fn resize_area_ignores_color_of_transparent_pixels() {
        // Left column opaque red, right column transparent black: no dark fringe.
        let src = [255u8, 0, 0, 255, 0, 0, 0, 0, 255, 0, 0, 255, 0, 0, 0, 0];
        let out = super::resize_area(&src, 2, 2, 1, 1);
        assert_eq!(&out[..3], &[255, 0, 0]);
        assert_eq!(out[3], 128);
    }

    fn canvas(side: usize, from: usize, to: usize) -> Vec<u8> {
        let mut rgba = vec![0u8; side * side * 4];
        for y in from..to {
            for x in from..to {
                rgba[(y * side + x) * 4..(y * side + x) * 4 + 4].copy_from_slice(&[10, 20, 30, 255]);
            }
        }
        rgba
    }

    #[test]
    fn trim_padding_cuts_a_small_icon_out_of_a_big_canvas() {
        // A 48 px icon in the middle of 256 (what the shell gives for Cursor).
        let (w, h, out) = super::trim_padding(256, 256, canvas(256, 104, 152));
        assert_eq!((w, h), (52, 52));
        assert_eq!(out.len(), 52 * 52 * 4);
        // The icon sits in the middle, with its color intact.
        let middle = (26 * 52 + 26) * 4;
        assert_eq!(&out[middle..middle + 4], &[10, 20, 30, 255]);
        assert_eq!(out[3], 0);
    }

    #[test]
    fn trim_padding_leaves_real_big_icons_alone() {
        // Fills 224 of 256: a normal big icon with its own margin.
        let (w, h, _) = super::trim_padding(256, 256, canvas(256, 16, 240));
        assert_eq!((w, h), (256, 256));
    }
}
