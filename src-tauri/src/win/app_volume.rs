//! Per-app volume, the way Windows' Volume Mixer sets it: every audio
//! session an app plays, on every output device. An app's sessions are the
//! ones its processes own, including helper processes it started (browsers
//! and WebView2 apps such as the new Teams play sound from a child process).

use std::collections::HashMap;

use serde::Serialize;
use windows::core::Interface;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::Media::Audio::{
    eRender, AudioSessionStateExpired, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator,
    ISimpleAudioVolume, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;

use super::{to_hwnd, windows_tracker};

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AppVolume {
    /// 0-100.
    pub level: u32,
    pub muted: bool,
}

/// What identifies an app: its exe path and the processes of its windows.
struct Target {
    exe: String,
    pids: Vec<u32>,
    /// Count the processes it started. Not for Explorer: it starts every app.
    children: bool,
}

impl Target {
    fn new(exe: &str, hwnds: &[isize]) -> Self {
        let pids = hwnds
            .iter()
            .map(|&raw| {
                let mut pid = 0u32;
                unsafe { GetWindowThreadProcessId(to_hwnd(raw), Some(&mut pid)) };
                pid
            })
            .filter(|&pid| pid != 0)
            .collect();
        let explorer = exe
            .rsplit(&['\\', '/'][..])
            .next()
            .is_some_and(|name| name.eq_ignore_ascii_case("explorer.exe"));
        Self { exe: exe.to_string(), pids, children: !explorer }
    }

    fn is(&self, pid: u32) -> bool {
        if self.pids.contains(&pid) {
            return true;
        }
        !self.exe.is_empty() && windows_tracker::exe_of_pid(pid).eq_ignore_ascii_case(&self.exe)
    }

    /// The process or one of the processes that started it is the app.
    fn owns(&self, pid: u32, parents: &HashMap<u32, u32>) -> bool {
        if !self.children {
            return self.is(pid);
        }
        let mut current = pid;
        for _ in 0..4 {
            if self.is(current) {
                return true;
            }
            match parents.get(&current) {
                Some(&parent) if parent != 0 && parent != current => current = parent,
                _ => return false,
            }
        }
        false
    }
}

/// Every process and the one that started it.
fn parents() -> HashMap<u32, u32> {
    let mut map = HashMap::new();
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return map };
        let mut entry = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                map.insert(entry.th32ProcessID, entry.th32ParentProcessID);
                if Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snapshot);
    }
    map
}

/// The volume controls of every live session the app plays.
fn sessions(target: &Target) -> Vec<ISimpleAudioVolume> {
    let mut found = Vec::new();
    let parents = parents();
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let created: windows::core::Result<IMMDeviceEnumerator> = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL);
        let Ok(enumerator) = created else { return found };
        let Ok(devices) = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) else { return found };
        let count = devices.GetCount().unwrap_or(0);
        for index in 0..count {
            let Ok(device) = devices.Item(index) else { continue };
            let Ok(manager) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
            let Ok(list) = manager.GetSessionEnumerator() else { continue };
            for i in 0..list.GetCount().unwrap_or(0) {
                let Ok(control) = list.GetSession(i) else { continue };
                if control.GetState().is_ok_and(|state| state == AudioSessionStateExpired) {
                    continue;
                }
                let Ok(control2) = control.cast::<IAudioSessionControl2>() else { continue };
                // 0: Windows' own sounds.
                let pid = control2.GetProcessId().unwrap_or(0);
                if pid == 0 || !target.owns(pid, &parents) {
                    continue;
                }
                if let Ok(volume) = control.cast::<ISimpleAudioVolume>() {
                    found.push(volume);
                }
            }
        }
    }
    found
}

fn read(volumes: &[ISimpleAudioVolume]) -> Option<AppVolume> {
    let first = volumes.first()?;
    let level = unsafe { first.GetMasterVolume() }.map(|v| (v * 100.0).round() as u32).unwrap_or(100);
    let muted = volumes.iter().all(|v| unsafe { v.GetMute() }.map(|m| m.as_bool()).unwrap_or(false));
    Some(AppVolume { level: level.min(100), muted })
}

/// The app's volume, or None while it plays nothing.
pub fn get(exe: &str, hwnds: &[isize]) -> Option<AppVolume> {
    read(&sessions(&Target::new(exe, hwnds)))
}

/// Raise or lower the app's volume by `delta` points; above 0 unmutes it.
pub fn nudge(exe: &str, hwnds: &[isize], delta: i32) -> Option<AppVolume> {
    let volumes = sessions(&Target::new(exe, hwnds));
    let now = read(&volumes)?;
    let level = (now.level as i32 + delta).clamp(0, 100) as u32;
    for volume in &volumes {
        unsafe {
            let _ = volume.SetMasterVolume(level as f32 / 100.0, std::ptr::null());
            if level > 0 && now.muted {
                let _ = volume.SetMute(false, std::ptr::null());
            }
        }
    }
    read(&volumes)
}

pub fn set_mute(exe: &str, hwnds: &[isize], muted: bool) -> Option<AppVolume> {
    let volumes = sessions(&Target::new(exe, hwnds));
    for volume in &volumes {
        unsafe {
            let _ = volume.SetMute(muted, std::ptr::null());
        }
    }
    read(&volumes)
}
