//! CPU, memory, battery, volume and network, sampled every two seconds on
//! a background thread (a handful of cheap system calls). Only changes are
//! sent to the UI.

use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde::Serialize;
use windows::Win32::Foundation::{FILETIME, HANDLE};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eMultimedia, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::NetworkManagement::WiFi::{
    wlan_interface_state_connected, wlan_intf_opcode_current_connection, WlanCloseHandle, WlanEnumInterfaces,
    WlanFreeMemory, WlanOpenHandle, WlanQueryInterface, WLAN_CONNECTION_ATTRIBUTES, WLAN_INTERFACE_INFO,
    WLAN_INTERFACE_INFO_LIST,
};
use windows::Win32::Networking::NetworkListManager::{INetworkListManager, NetworkListManager};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;

const INTERVAL: Duration = Duration::from_secs(2);

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Battery {
    pub percent: u8,
    pub charging: bool,
}

#[derive(Serialize, Clone, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct Network {
    pub connected: bool,
    /// "wifi", "ethernet" or "none".
    pub kind: String,
    /// Wi-Fi network name.
    pub name: Option<String>,
    /// Wi-Fi signal, 0-100.
    pub signal: Option<u32>,
}

#[derive(Serialize, Clone, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct SystemStatus {
    /// Percent, 0-100.
    pub cpu: u32,
    pub ram: u32,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    /// Master volume 0-100, or None without an output device.
    pub volume: Option<u32>,
    pub muted: bool,
    pub battery: Option<Battery>,
    pub network: Network,
}

type Listener = Box<dyn Fn(&SystemStatus) + Send + Sync>;

static LISTENER: OnceLock<Listener> = OnceLock::new();
static CURRENT: Mutex<Option<SystemStatus>> = Mutex::new(None);

pub fn current() -> SystemStatus {
    CURRENT.lock().ok().and_then(|c| c.clone()).unwrap_or_default()
}

fn ticks(time: FILETIME) -> u64 {
    (time.dwHighDateTime as u64) << 32 | time.dwLowDateTime as u64
}

/// (idle, total) CPU time since boot.
fn cpu_times() -> Option<(u64, u64)> {
    let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).ok()? };
    // Kernel time already includes idle time.
    Some((ticks(idle), ticks(kernel) + ticks(user)))
}

fn memory() -> (u32, f32, f32) {
    let mut status = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    if unsafe { GlobalMemoryStatusEx(&mut status) }.is_err() {
        return (0, 0.0, 0.0);
    }
    let gb = |bytes: u64| ((bytes as f64 / 1_073_741_824.0) * 10.0).round() as f32 / 10.0;
    (status.dwMemoryLoad, gb(status.ullTotalPhys - status.ullAvailPhys), gb(status.ullTotalPhys))
}

fn battery() -> Option<Battery> {
    let mut status = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut status).ok()? };
    // 128 = no battery, 255 = unknown.
    if status.BatteryFlag == 128 || status.BatteryFlag == 255 || status.BatteryLifePercent > 100 {
        return None;
    }
    Some(Battery { percent: status.BatteryLifePercent, charging: status.ACLineStatus == 1 })
}

fn endpoint_volume() -> Option<IAudioEndpointVolume> {
    unsafe {
        let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let device = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia).ok()?;
        device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok()
    }
}

fn volume() -> (Option<u32>, bool) {
    let Some(endpoint) = endpoint_volume() else { return (None, false) };
    unsafe {
        let level = endpoint.GetMasterVolumeLevelScalar().ok().map(|v| (v * 100.0).round() as u32);
        let muted = endpoint.GetMute().map(|m| m.as_bool()).unwrap_or(false);
        (level, muted)
    }
}

/// Set master volume (0-100). Safe to call from any thread.
pub fn set_volume(level: f64) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    if let Some(endpoint) = endpoint_volume() {
        unsafe {
            let _ = endpoint.SetMasterVolumeLevelScalar((level.clamp(0.0, 100.0) / 100.0) as f32, std::ptr::null());
            if level > 0.0 {
                let _ = endpoint.SetMute(false, std::ptr::null());
            }
        }
    }
    sample_now();
}

pub fn set_mute(muted: bool) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    if let Some(endpoint) = endpoint_volume() {
        unsafe {
            let _ = endpoint.SetMute(muted, std::ptr::null());
        }
    }
    sample_now();
}

struct Wlan(HANDLE);

impl Wlan {
    fn open() -> Option<Self> {
        let mut version = 0u32;
        let mut handle = HANDLE::default();
        let result = unsafe { WlanOpenHandle(2, None, &mut version, &mut handle) };
        (result == 0).then_some(Self(handle))
    }

    /// (network name, signal 0-100) of the connected Wi-Fi, if any.
    fn connected(&self) -> Option<(String, u32)> {
        unsafe {
            let mut list: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
            if WlanEnumInterfaces(self.0, None, &mut list) != 0 || list.is_null() {
                return None;
            }
            let count = (*list).dwNumberOfItems as usize;
            let first = (*list).InterfaceInfo.as_ptr();
            let mut found = None;
            for i in 0..count {
                let info: &WLAN_INTERFACE_INFO = &*first.add(i);
                if info.isState != wlan_interface_state_connected {
                    continue;
                }
                let mut size = 0u32;
                let mut data: *mut core::ffi::c_void = std::ptr::null_mut();
                let result = WlanQueryInterface(
                    self.0,
                    &info.InterfaceGuid,
                    wlan_intf_opcode_current_connection,
                    None,
                    &mut size,
                    &mut data,
                    None,
                );
                if result == 0 && !data.is_null() {
                    let attributes = &*(data as *const WLAN_CONNECTION_ATTRIBUTES);
                    let ssid = &attributes.wlanAssociationAttributes.dot11Ssid;
                    let len = (ssid.uSSIDLength as usize).min(ssid.ucSSID.len());
                    let name = String::from_utf8_lossy(&ssid.ucSSID[..len]).to_string();
                    found = Some((name, attributes.wlanAssociationAttributes.wlanSignalQuality));
                    WlanFreeMemory(data);
                    break;
                }
            }
            WlanFreeMemory(list as *const core::ffi::c_void);
            found
        }
    }
}

impl Drop for Wlan {
    fn drop(&mut self) {
        unsafe {
            WlanCloseHandle(self.0, None);
        }
    }
}

fn network(manager: Option<&INetworkListManager>, wlan: Option<&Wlan>) -> Network {
    let connected = manager.and_then(|m| unsafe { m.IsConnectedToInternet().ok() }).map(|v| v.as_bool()).unwrap_or(true);
    if let Some((name, signal)) = wlan.and_then(Wlan::connected) {
        return Network { connected, kind: "wifi".into(), name: Some(name), signal: Some(signal) };
    }
    Network { connected, kind: if connected { "ethernet".into() } else { "none".into() }, name: None, signal: None }
}

fn publish(next: SystemStatus) {
    let changed = match CURRENT.lock() {
        Ok(mut current) => {
            if current.as_ref() == Some(&next) {
                false
            } else {
                *current = Some(next.clone());
                true
            }
        }
        Err(_) => false,
    };
    if changed {
        if let Some(listener) = LISTENER.get() {
            listener(&next);
        }
    }
}

/// After a volume change: refresh just the volume right away.
fn sample_now() {
    let (volume, muted) = volume();
    let mut next = current();
    next.volume = volume;
    next.muted = muted;
    publish(next);
}

pub fn start(listener: Listener) {
    let _ = LISTENER.set(listener);
    std::thread::spawn(|| {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let manager: Option<INetworkListManager> = unsafe { CoCreateInstance(&NetworkListManager, None, CLSCTX_ALL).ok() };
        let wlan = Wlan::open();
        let mut last_cpu = cpu_times();
        loop {
            // Bars are hidden while a game is fullscreen: nothing to show,
            // so don't spend anything on it.
            if super::fullscreen::current().is_some() {
                std::thread::sleep(INTERVAL);
                last_cpu = cpu_times();
                continue;
            }
            let now_cpu = cpu_times();
            let cpu = match (last_cpu, now_cpu) {
                (Some((idle0, total0)), Some((idle1, total1))) if total1 > total0 => {
                    let busy = 1.0 - (idle1 - idle0) as f64 / (total1 - total0) as f64;
                    (busy * 100.0).round().clamp(0.0, 100.0) as u32
                }
                _ => 0,
            };
            last_cpu = now_cpu;
            let (ram, ram_used_gb, ram_total_gb) = memory();
            let (volume, muted) = volume();
            publish(SystemStatus {
                cpu,
                ram,
                ram_used_gb,
                ram_total_gb,
                volume,
                muted,
                battery: battery(),
                network: network(manager.as_ref(), wlan.as_ref()),
            });
            std::thread::sleep(INTERVAL);
        }
    });
}
