//! One copy of the bar at a time, and a way to ask that copy to quit
//! (used by update.cmd before installing a new version).

use windows::core::w;
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, OpenEventW, OpenMutexW, SetEvent, WaitForSingleObject, EVENT_MODIFY_STATE, INFINITE,
    SYNCHRONIZATION_SYNCHRONIZE,
};

/// Returns false when another copy is already running.
pub fn acquire_single_instance() -> bool {
    unsafe {
        match CreateMutexW(None, true, w!("Local\\TalTaskbar.SingleInstance")) {
            // The handle is intentionally kept open for the life of the process.
            Ok(_handle) => GetLastError() != ERROR_ALREADY_EXISTS,
            Err(_) => true,
        }
    }
}

/// In the running copy: call `on_quit` when `--quit` asks for it.
pub fn listen_for_quit(on_quit: impl FnOnce() + Send + 'static) {
    let Ok(event) = (unsafe { CreateEventW(None, false, false, w!("Local\\TalTaskbar.Quit")) }) else { return };
    let raw = event.0 as isize;
    std::thread::spawn(move || {
        let event = windows::Win32::Foundation::HANDLE(raw as *mut core::ffi::c_void);
        unsafe { WaitForSingleObject(event, INFINITE) };
        on_quit();
    });
}

/// `--quit`: ask the running copy to close cleanly (it puts the Windows
/// taskbar back) and wait until it's gone. Returns false if none runs.
pub fn quit_running() -> bool {
    unsafe {
        let Ok(event) = OpenEventW(EVENT_MODIFY_STATE, false, w!("Local\\TalTaskbar.Quit")) else { return false };
        let mutex = OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, w!("Local\\TalTaskbar.SingleInstance"));
        let _ = SetEvent(event);
        let _ = CloseHandle(event);
        if let Ok(mutex) = mutex {
            // Released (or abandoned) when the other copy exits.
            WaitForSingleObject(mutex, 15_000);
            let _ = CloseHandle(mutex);
        }
        true
    }
}
