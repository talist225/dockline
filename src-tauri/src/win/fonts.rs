//! Installed font families, for the font picker in settings.

use std::collections::BTreeSet;

use windows::Win32::Foundation::LPARAM;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, EnumFontFamiliesExW, DEFAULT_CHARSET, LOGFONTW, TEXTMETRICW,
};

unsafe extern "system" fn collect(font: *const LOGFONTW, _metrics: *const TEXTMETRICW, _kind: u32, data: LPARAM) -> i32 {
    let names = unsafe { &mut *(data.0 as *mut BTreeSet<String>) };
    let face = unsafe { (*font).lfFaceName };
    let len = face.iter().position(|c| *c == 0).unwrap_or(face.len());
    let name = String::from_utf16_lossy(&face[..len]);
    // "@Font" entries are the vertical (rotated) variants.
    if !name.is_empty() && !name.starts_with('@') {
        names.insert(name);
    }
    1
}

pub fn installed() -> Vec<String> {
    let mut names: BTreeSet<String> = BTreeSet::new();
    unsafe {
        let dc = CreateCompatibleDC(None);
        let filter = LOGFONTW { lfCharSet: DEFAULT_CHARSET, ..Default::default() };
        EnumFontFamiliesExW(dc, &filter, Some(collect), LPARAM(&mut names as *mut BTreeSet<String> as isize), 0);
        let _ = DeleteDC(dc);
    }
    names.into_iter().collect()
}
