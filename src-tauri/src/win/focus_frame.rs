//! A thin accent-coloured outline around the active window.
//!
//! Windows only lets an app colour its own window borders (tools that do it
//! for every app inject code into them), so this draws the outline itself:
//! one click-through, see-through window, placed just below the active
//! window in the stacking order. The ring sits right outside the window's
//! visible edge, in the room Windows leaves there for its shadow, so it
//! never covers the window or anything above it. It follows the window as
//! it moves and resizes, matches its rounded corners (square when the
//! window is snapped to the screen's edges), and steps aside for minimized,
//! maximized and full-screen windows.

use std::sync::Mutex;

use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject, AC_SRC_ALPHA,
    AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HGDIOBJ,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetForegroundWindow, IsIconic, IsWindow, IsWindowVisible, IsZoomed, RegisterClassW,
    SetWindowPos, ShowWindow, UpdateLayeredWindow, EVENT_OBJECT_CLOAKED, EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE,
    EVENT_OBJECT_SHOW, EVENT_OBJECT_UNCLOAKED, EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND,
    EVENT_SYSTEM_MINIMIZESTART, SWP_NOACTIVATE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, ULW_ALPHA, WNDCLASSW,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_POPUP,
};

use super::{monitors, to_hwnd, windows_tracker};
use crate::config::{self, AccentSource, Config};

/// Windows 11 rounds window corners by 8 px (at 100%).
const CORNER: f64 = 8.0;

#[derive(Default)]
struct State {
    /// Our outline window (0 until first needed).
    frame: isize,
    /// The window it outlines (0: none).
    target: isize,
    /// What is drawn now: size, ring, corner, colour. Redrawn when it changes.
    drawn: Option<(i32, i32, i32, i32, u32)>,
    shown: bool,
}

static STATE: Mutex<State> = Mutex::new(State { frame: 0, target: 0, drawn: None, shown: false });

unsafe extern "system" fn frame_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

fn create_frame() -> isize {
    unsafe {
        let Ok(module) = GetModuleHandleW(None) else { return 0 };
        let class = WNDCLASSW {
            lpfnWndProc: Some(frame_proc),
            hInstance: module.into(),
            lpszClassName: w!("DocklineFocusFrame"),
            ..Default::default()
        };
        RegisterClassW(&class);
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("DocklineFocusFrame"),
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
        )
        .map(|hwnd| hwnd.0 as isize)
        .unwrap_or(0)
    }
}

fn parse_hex(text: &str) -> Option<u32> {
    let hex = text.trim().trim_start_matches('#');
    (hex.len() == 6).then(|| u32::from_str_radix(hex, 16).ok()).flatten()
}

/// The app's accent, as 0xRRGGBB.
fn accent(cfg: &Config) -> u32 {
    let hex = match cfg.theme.accent_source {
        AccentSource::Windows => super::colors().accent_on_dark,
        AccentSource::Custom => cfg.theme.accent.clone(),
    };
    parse_hex(&hex).unwrap_or(0x7f_b2_ff)
}

fn cloaked(hwnd: HWND) -> bool {
    let mut value = 0u32;
    unsafe {
        DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &mut value as *mut u32 as *mut core::ffi::c_void, 4).is_ok()
            && value != 0
    }
}

/// The window's visible edge (without the invisible resize border).
fn visible_bounds(hwnd: HWND) -> Option<RECT> {
    let mut rect = RECT::default();
    unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut rect as *mut RECT as *mut core::ffi::c_void,
            std::mem::size_of::<RECT>() as u32,
        )
        .ok()?;
    }
    (rect.right - rect.left > 40 && rect.bottom - rect.top > 40).then_some(rect)
}

/// Windows squares the corners of a window snapped to the screen's edges.
fn snapped(bounds: &RECT) -> bool {
    let center = POINT { x: (bounds.left + bounds.right) / 2, y: (bounds.top + bounds.bottom) / 2 };
    let Some(monitor) = monitors::list().into_iter().find(|m| {
        center.x >= m.rect.left && center.x < m.rect.right && center.y >= m.rect.top && center.y < m.rect.bottom
    }) else {
        return false;
    };
    let w = monitor.work;
    let near = |a: i32, b: i32| (a - b).abs() <= 1;
    let edges = [near(bounds.left, w.left), near(bounds.top, w.top), near(bounds.right, w.right), near(bounds.bottom, w.bottom)];
    edges.iter().filter(|e| **e).count() >= 2
}

/// Where the ring goes now, or None when there is nothing to outline.
fn placement(target: isize) -> Option<(RECT, i32, i32)> {
    let hwnd = to_hwnd(target);
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool()
            || !IsWindowVisible(hwnd).as_bool()
            || IsIconic(hwnd).as_bool()
            || IsZoomed(hwnd).as_bool()
        {
            return None;
        }
    }
    if cloaked(hwnd) {
        return None;
    }
    let bounds = visible_bounds(hwnd)?;
    // Full screen: nothing around it to draw on.
    let full = monitors::list().iter().any(|m| {
        bounds.left <= m.rect.left && bounds.top <= m.rect.top && bounds.right >= m.rect.right && bounds.bottom >= m.rect.bottom
    });
    if full {
        return None;
    }
    let cfg = config::current();
    let scale = (unsafe { GetDpiForWindow(hwnd) }.max(96) as f64) / 96.0;
    let ring = (cfg.focus_frame.thickness * scale).round().max(1.0) as i32;
    let corner = if snapped(&bounds) { 0 } else { (CORNER * scale).round() as i32 };
    Some((bounds, ring, corner))
}

/// Signed distance from a point to a rounded rectangle (negative inside).
fn rounded_rect_distance(x: f32, y: f32, half_w: f32, half_h: f32, radius: f32) -> f32 {
    let qx = x.abs() - (half_w - radius);
    let qy = y.abs() - (half_h - radius);
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    outside + qx.max(qy).min(0.0) - radius
}

/// The ring's pixels (premultiplied BGRA, top-down rows), anti-aliased.
/// `ring` px wide, hugging an inner rounded rectangle `ring` px in from the
/// edges whose corners have radius `corner`.
fn ring_pixels(width: i32, height: i32, ring: i32, corner: i32, rgb: u32) -> Vec<u32> {
    let mut pixels = vec![0u32; (width.max(0) * height.max(0)) as usize];
    let (w, h, t) = (width as f32, height as f32, ring as f32);
    let inner_r = corner as f32;
    let outer_r = if corner > 0 { inner_r + t } else { 0.0 };
    let (r, g, b) = ((rgb >> 16) & 0xff, (rgb >> 8) & 0xff, rgb & 0xff);
    // Only rows near the top and bottom need every pixel; the rest only
    // their two side bands.
    let band = ring + corner + 2;
    for y in 0..height {
        let full_row = y < band || y >= height - band;
        let mut paint = |x: i32| {
            let px = x as f32 + 0.5 - w / 2.0;
            let py = y as f32 + 0.5 - h / 2.0;
            let outer = rounded_rect_distance(px, py, w / 2.0, h / 2.0, outer_r);
            let inner = rounded_rect_distance(px, py, w / 2.0 - t, h / 2.0 - t, inner_r);
            let coverage = (0.5 - outer).clamp(0.0, 1.0) * (0.5 + inner).clamp(0.0, 1.0);
            if coverage > 0.0 {
                let a = (coverage * 255.0).round() as u32;
                let pre = |c: u32| (c * a + 127) / 255;
                pixels[(y * width + x) as usize] = a << 24 | pre(r) << 16 | pre(g) << 8 | pre(b);
            }
        };
        if full_row {
            (0..width).for_each(&mut paint);
        } else {
            (0..(ring + 2).min(width)).for_each(&mut paint);
            ((width - ring - 2).max(0)..width).for_each(&mut paint);
        }
    }
    pixels
}

/// Draw the ring into the frame window and put it at (x, y).
fn draw(frame: HWND, x: i32, y: i32, width: i32, height: i32, ring: i32, corner: i32, rgb: u32) -> bool {
    let pixels = ring_pixels(width, height, ring, corner, rgb);
    unsafe {
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height, // top-down rows
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let mut ok = false;
        if let Ok(bitmap) = CreateDIBSection(Some(memory), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
            if !bits.is_null() {
                std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits as *mut u32, pixels.len());
                let previous = SelectObject(memory, HGDIOBJ(bitmap.0));
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };
                let at = POINT { x, y };
                let size = SIZE { cx: width, cy: height };
                let origin = POINT { x: 0, y: 0 };
                ok = UpdateLayeredWindow(
                    frame,
                    Some(screen),
                    Some(&at as *const POINT),
                    Some(&size as *const SIZE),
                    Some(memory),
                    Some(&origin as *const POINT),
                    COLORREF(0),
                    Some(&blend as *const BLENDFUNCTION),
                    ULW_ALPHA,
                )
                .is_ok();
                SelectObject(memory, previous);
            }
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
        }
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        ok
    }
}

/// Bring the ring in line with the target window. Main thread.
fn update() {
    let cfg = config::current();
    let Ok(mut state) = STATE.lock() else { return };
    let wanted = if cfg.focus_frame.enabled && state.target != 0 { placement(state.target) } else { None };
    let Some((bounds, ring, corner)) = wanted else {
        if state.shown && state.frame != 0 {
            unsafe {
                let _ = ShowWindow(to_hwnd(state.frame), SW_HIDE);
            }
        }
        state.shown = false;
        return;
    };
    if state.frame == 0 {
        state.frame = create_frame();
        if state.frame == 0 {
            return;
        }
    }
    let frame = to_hwnd(state.frame);
    let (x, y) = (bounds.left - ring, bounds.top - ring);
    let (width, height) = (bounds.right - bounds.left + ring * 2, bounds.bottom - bounds.top + ring * 2);
    let look = (width, height, ring, corner, accent(&cfg));
    if state.drawn != Some(look) {
        if !draw(frame, x, y, width, height, ring, corner, look.4) {
            return;
        }
        state.drawn = Some(look);
    }
    unsafe {
        // Just below the window: the ring shows around it, never over it or
        // over anything above it.
        let _ = SetWindowPos(
            frame,
            Some(to_hwnd(state.target)),
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }
    state.shown = true;
}

/// Is this a window the user works in (one the dock lists)?
fn is_app_window(raw: isize) -> bool {
    raw != 0 && windows_tracker::current().windows.iter().any(|w| w.hwnd == raw)
}

/// A window event (from the windows tracker's hooks). Main thread.
pub fn on_window_event(event: u32, raw: isize) {
    if event == EVENT_SYSTEM_FOREGROUND {
        let target = if is_app_window(raw) { raw } else { 0 };
        if let Ok(mut state) = STATE.lock() {
            state.target = target;
        }
        update();
        return;
    }
    let ours = STATE.lock().map(|state| state.target == raw && raw != 0).unwrap_or(false);
    if !ours {
        return;
    }
    if event == EVENT_OBJECT_DESTROY {
        if let Ok(mut state) = STATE.lock() {
            state.target = 0;
        }
    }
    if matches!(
        event,
        EVENT_OBJECT_DESTROY
            | EVENT_OBJECT_HIDE
            | EVENT_OBJECT_SHOW
            | EVENT_OBJECT_CLOAKED
            | EVENT_OBJECT_UNCLOAKED
            | EVENT_SYSTEM_MINIMIZESTART
            | EVENT_SYSTEM_MINIMIZEEND
    ) {
        update();
    }
}

/// A window moved or resized. Main thread.
pub fn on_location(raw: isize) {
    let ours = STATE.lock().map(|state| state.target == raw && raw != 0).unwrap_or(false);
    if ours {
        update();
    }
}

/// Settings or colours changed, or at start: outline the active window
/// again. Main thread.
pub fn refresh() {
    if let Ok(mut state) = STATE.lock() {
        let foreground = unsafe { GetForegroundWindow() }.0 as isize;
        if is_app_window(foreground) {
            state.target = foreground;
        }
    }
    update();
}

#[cfg(test)]
mod tests {
    use super::{parse_hex, ring_pixels};

    #[test]
    fn the_ring_is_only_at_the_edges() {
        let (w, h) = (60, 40);
        let pixels = ring_pixels(w, h, 2, 8, 0x7fb2ff);
        let at = |x: i32, y: i32| pixels[(y * w + x) as usize] >> 24;
        // The middle of each side is solid, the inside is clear.
        assert_eq!(at(30, 0), 255);
        assert_eq!(at(0, 20), 255);
        assert_eq!(at(59, 20), 255);
        assert_eq!(at(30, 39), 255);
        assert_eq!(at(30, 20), 0);
        assert_eq!(at(3, 20), 0);
        // The corner itself is cut round.
        assert_eq!(at(0, 0), 0);
    }

    #[test]
    fn square_corners_fill_the_corner() {
        let pixels = ring_pixels(20, 20, 2, 0, 0xffffff);
        assert_eq!(pixels[0] >> 24, 255);
    }

    #[test]
    fn colours_read_from_hex() {
        assert_eq!(parse_hex("#7FB2FF"), Some(0x7fb2ff));
        assert_eq!(parse_hex("bad"), None);
    }
}
