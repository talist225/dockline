//! Watches one folder for changes on a background thread. Event-driven
//! (ReadDirectoryChangesW blocks until something changes), no polling.

use std::path::PathBuf;
use std::time::Duration;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, ReadDirectoryChangesW, FILE_FLAG_BACKUP_SEMANTICS, FILE_LIST_DIRECTORY, FILE_NOTIFY_CHANGE_FILE_NAME,
    FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};

/// Calls `on_change` (from a background thread) whenever a file in `dir`
/// is written, created or renamed. Bursts are merged into one call.
pub fn watch_folder(dir: PathBuf, on_change: impl Fn() + Send + 'static) {
    std::thread::spawn(move || {
        let _ = std::fs::create_dir_all(&dir);
        let path: Vec<u16> = dir.to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
        let handle: HANDLE = match unsafe {
            CreateFileW(
                PCWSTR(path.as_ptr()),
                FILE_LIST_DIRECTORY.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                None,
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS,
                None,
            )
        } {
            Ok(handle) => handle,
            Err(_) => return,
        };

        let mut buffer = vec![0u8; 4096];
        loop {
            let mut returned = 0u32;
            let ok = unsafe {
                ReadDirectoryChangesW(
                    handle,
                    buffer.as_mut_ptr() as *mut core::ffi::c_void,
                    buffer.len() as u32,
                    false,
                    FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_FILE_NAME,
                    Some(&mut returned),
                    None,
                    None,
                )
            };
            if ok.is_err() {
                break;
            }
            // Editors save in several steps; wait for the burst to settle.
            std::thread::sleep(Duration::from_millis(150));
            on_change();
        }
        unsafe {
            let _ = CloseHandle(handle);
        }
    });
}
