//! Live window previews drawn by Windows itself (DWM thumbnails). DWM
//! composes the live image straight into our popup: no screenshots, no
//! copying pixels, no CPU cost while the preview is open.

use std::sync::Mutex;

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::{
    DwmQueryThumbnailSourceSize, DwmRegisterThumbnail, DwmUnregisterThumbnail, DwmUpdateThumbnailProperties,
    DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION, DWM_TNP_SOURCECLIENTAREAONLY, DWM_TNP_VISIBLE,
};

static ACTIVE: Mutex<Vec<isize>> = Mutex::new(Vec::new());

/// Remove every preview currently shown.
pub fn clear() {
    let handles = ACTIVE.lock().map(|mut list| std::mem::take(&mut *list)).unwrap_or_default();
    for handle in handles {
        unsafe {
            let _ = DwmUnregisterThumbnail(handle);
        }
    }
}

/// Largest rect with the source's aspect ratio that fits in `slot`, centered.
fn fit(slot: RECT, source_w: i32, source_h: i32) -> RECT {
    let (slot_w, slot_h) = ((slot.right - slot.left) as f64, (slot.bottom - slot.top) as f64);
    if source_w <= 0 || source_h <= 0 {
        return slot;
    }
    let scale = (slot_w / source_w as f64).min(slot_h / source_h as f64);
    let (w, h) = ((source_w as f64 * scale).round() as i32, (source_h as f64 * scale).round() as i32);
    let left = slot.left + ((slot_w as i32 - w) / 2);
    let top = slot.top + ((slot_h as i32 - h) / 2);
    RECT { left, top, right: left + w, bottom: top + h }
}

/// Show `source` windows inside `dest`, each fitted into its slot
/// (physical pixels, relative to `dest`'s client area).
pub fn show(dest: HWND, slots: &[(HWND, RECT)]) {
    clear();
    let mut registered = Vec::new();
    for (source, slot) in slots {
        unsafe {
            let Ok(handle) = DwmRegisterThumbnail(dest, *source) else { continue };
            let size = DwmQueryThumbnailSourceSize(handle).unwrap_or_default();
            let properties = DWM_THUMBNAIL_PROPERTIES {
                dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY | DWM_TNP_SOURCECLIENTAREAONLY,
                rcDestination: fit(*slot, size.cx, size.cy),
                opacity: 255,
                fVisible: true.into(),
                fSourceClientAreaOnly: false.into(),
                ..Default::default()
            };
            let _ = DwmUpdateThumbnailProperties(handle, &properties);
            registered.push(handle);
        }
    }
    if let Ok(mut list) = ACTIVE.lock() {
        *list = registered;
    }
}
