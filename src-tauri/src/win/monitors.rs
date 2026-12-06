//! Connected monitors, identified by their device name (\\.\DISPLAY1 ...).

use windows::core::BOOL;
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, MonitorFromWindow, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
    MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};

const MONITORINFOF_PRIMARY: u32 = 1;

#[derive(Clone, Debug, PartialEq)]
pub struct Monitor {
    pub device: String,
    pub rect: RECT,
    /// The part windows may use (without the room bars keep at the edges).
    pub work: RECT,
    /// 1.0 = 100% scaling.
    pub scale: f64,
    pub primary: bool,
}

fn describe(monitor: HMONITOR) -> Option<Monitor> {
    unsafe {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if !GetMonitorInfoW(monitor, &mut info.monitorInfo as *mut MONITORINFO).as_bool() {
            return None;
        }
        let len = info.szDevice.iter().position(|c| *c == 0).unwrap_or(info.szDevice.len());
        let (mut dpi_x, mut dpi_y) = (96u32, 96u32);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
        Some(Monitor {
            device: String::from_utf16_lossy(&info.szDevice[..len]),
            rect: info.monitorInfo.rcMonitor,
            work: info.monitorInfo.rcWork,
            scale: dpi_x as f64 / 96.0,
            primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
        })
    }
}

unsafe extern "system" fn collect(monitor: HMONITOR, _dc: HDC, _rect: *mut RECT, data: LPARAM) -> BOOL {
    let list = unsafe { &mut *(data.0 as *mut Vec<HMONITOR>) };
    list.push(monitor);
    BOOL(1)
}

/// All monitors, primary first.
pub fn list() -> Vec<Monitor> {
    let mut handles: Vec<HMONITOR> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(collect), LPARAM(&mut handles as *mut Vec<HMONITOR> as isize));
    }
    let mut monitors: Vec<Monitor> = handles.into_iter().filter_map(describe).collect();
    monitors.sort_by_key(|m| (!m.primary, m.rect.left, m.rect.top));
    monitors
}

pub fn find(device: &str) -> Option<Monitor> {
    list().into_iter().find(|m| m.device == device)
}

pub fn primary() -> Option<Monitor> {
    list().into_iter().find(|m| m.primary)
}

/// The monitor a window is (mostly) on.
pub fn of_window(hwnd: HWND) -> Option<Monitor> {
    unsafe { describe(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST)) }
}
