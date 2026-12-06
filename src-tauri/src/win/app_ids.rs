//! Which app a window belongs to, decided the way the Windows taskbar does.
//!
//! Store apps all run inside ApplicationFrameHost.exe, packaged apps live in
//! a WindowsApps folder, and web apps (PWAs) run inside the browser's exe.
//! For those the exe path says nothing: their identity is the
//! AppUserModelID. Such apps get the key `shell:AppsFolder\<id>`, which is
//! also what launches them and what their name and icon are read from.
//! Every other app keeps its exe path as the key, so existing pins still work.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use windows::core::{w, Interface, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, HWND, SIZE};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, HBITMAP, HGDIOBJ,
};
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::StructuredStorage::{PropVariantClear, PropVariantToStringAlloc};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
    CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED, STGM_READ,
};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::PropertiesSystem::{
    IPropertyStore, SHGetPropertyStoreForWindow, SHGetPropertyStoreFromParsingName, GPS_DEFAULT,
};
use windows::Win32::UI::Shell::{
    ApplicationActivationManager, IApplicationActivationManager, IShellItem, IShellItemImageFactory, IShellLinkW,
    ILFree, SHCreateItemFromParsingName, SHCreateShellItemArrayFromIDLists, SHParseDisplayName, ShellLink,
    ShellExecuteW, SIGDN_NORMALDISPLAY, SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY,
};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, GetWindowThreadProcessId, SW_SHOWNORMAL};

pub const APPS_FOLDER: &str = "shell:AppsFolder\\";

/// Per window: its key, or None for "use the exe path". Frame windows that
/// had no id yet are not cached (the app sets it a moment after creation).
static CACHE: Mutex<Option<HashMap<isize, Option<String>>>> = Mutex::new(None);

/// COM for this thread, for as long as the guard lives. Harmless where the
/// thread already has it (the UI thread).
struct Com(bool);

impl Com {
    fn init() -> Self {
        Com(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn take_pwstr(text: PWSTR) -> Option<String> {
    if text.is_null() {
        return None;
    }
    let value = unsafe { text.to_string() }.ok();
    unsafe { CoTaskMemFree(Some(text.0 as *const core::ffi::c_void)) };
    value.filter(|v| !v.is_empty())
}

fn app_id_of(store: &IPropertyStore) -> Option<String> {
    unsafe {
        let mut value = store.GetValue(&PKEY_AppUserModel_ID).ok()?;
        let text = PropVariantToStringAlloc(&value).ok();
        let _ = PropVariantClear(&mut value);
        take_pwstr(text?)
    }
}

fn process_app_id(pid: u32) -> Option<String> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 256];
        let mut len = buf.len() as u32;
        let result = GetApplicationUserModelId(handle, &mut len, Some(PWSTR(buf.as_mut_ptr())));
        let _ = CloseHandle(handle);
        (result == ERROR_SUCCESS && len > 1).then(|| String::from_utf16_lossy(&buf[..len as usize - 1]))
    }
}

/// A Store app's real process owns the CoreWindow inside the frame.
fn core_window_app_id(frame: HWND) -> Option<String> {
    let core = unsafe { FindWindowExW(Some(frame), None, w!("Windows.UI.Core.CoreWindow"), PCWSTR::null()) }.ok()?;
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(core, Some(&mut pid)) };
    (pid != 0).then(|| process_app_id(pid)).flatten()
}

/// The key for a window: `shell:AppsFolder\<id>` for Store, packaged and web
/// apps, None for every other app (the exe path is its key).
pub fn key_for(hwnd: HWND, pid: u32, exe: &str) -> Option<String> {
    let raw = hwnd.0 as isize;
    if let Ok(mut cache) = CACHE.lock() {
        if let Some(found) = cache.get_or_insert_with(HashMap::new).get(&raw) {
            return found.clone();
        }
    }
    let lower = exe.to_ascii_lowercase();
    let frame = lower.ends_with("\\applicationframehost.exe");
    let packaged = lower.contains("\\windowsapps\\");
    let window_id = unsafe { SHGetPropertyStoreForWindow::<IPropertyStore>(hwnd) }
        .ok()
        .and_then(|store| app_id_of(&store));
    let id = match window_id {
        // Web apps install their own id on their windows ("..._crx_...").
        Some(id) if frame || packaged || id.contains("_crx_") => Some(id),
        _ if packaged => process_app_id(pid),
        _ if frame => core_window_app_id(hwnd),
        _ => None,
    };
    let key = id.map(|id| format!("{APPS_FOLDER}{id}"));
    if key.is_some() || !frame {
        if let Ok(mut cache) = CACHE.lock() {
            cache.get_or_insert_with(HashMap::new).insert(raw, key.clone());
        }
    }
    key
}

/// Forget windows that are gone.
pub fn prune(alive: &HashSet<isize>) {
    if let Ok(mut cache) = CACHE.lock() {
        if let Some(map) = cache.as_mut() {
            map.retain(|hwnd, _| alive.contains(hwnd));
        }
    }
}

pub fn is_shell_key(key: &str) -> bool {
    key.len() > APPS_FOLDER.len() && key[..APPS_FOLDER.len()].eq_ignore_ascii_case(APPS_FOLDER)
}

/// Name and icon (64px PNG data URL) of anything the shell can name: a
/// `shell:AppsFolder\` app or a shortcut.
pub fn shell_meta(key: &str) -> Option<(String, Option<String>)> {
    let _com = Com::init();
    let item: IShellItem = unsafe { SHCreateItemFromParsingName(&HSTRING::from(key), None) }.ok()?;
    let name = unsafe { item.GetDisplayName(SIGDN_NORMALDISPLAY) }.ok().and_then(take_pwstr)?;
    let icon = item_image(&item, 64).and_then(|(width, height, rgba)| {
        let png = super::icons::encode_png(&rgba, width, height)?;
        Some(super::encode::data_url("image/png", &png))
    });
    Some((name, icon))
}

/// The icon of anything the shell can parse (an exe, a shortcut or a
/// `shell:AppsFolder\` app) as straight RGBA, at `ask` pixels or the next
/// bigger size the icon has. For small sizes the shell picks the icon's own
/// hand-drawn frame (16, 20, 24...), which beats shrinking a big one.
pub(crate) fn shell_image(key: &str, ask: i32) -> Option<(u32, u32, Vec<u8>)> {
    let _com = Com::init();
    let item: IShellItem = unsafe { SHCreateItemFromParsingName(&HSTRING::from(key), None) }.ok()?;
    item_image(&item, ask)
}

fn item_image(item: &IShellItem, ask: i32) -> Option<(u32, u32, Vec<u8>)> {
    let factory = item.cast::<IShellItemImageFactory>().ok()?;
    let bitmap = unsafe { factory.GetImage(SIZE { cx: ask, cy: ask }, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK) }.ok()?;
    let image = bitmap_rgba(bitmap);
    unsafe {
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
    }
    image
}

/// A 32-bit bitmap as straight (not premultiplied) RGBA.
fn bitmap_rgba(bitmap: HBITMAP) -> Option<(u32, u32, Vec<u8>)> {
    unsafe {
        let mut info = BITMAP::default();
        let read = GetObjectW(
            HGDIOBJ(bitmap.0),
            std::mem::size_of::<BITMAP>() as i32,
            Some(&mut info as *mut BITMAP as *mut core::ffi::c_void),
        );
        let (width, height) = (info.bmWidth, info.bmHeight.abs());
        if read == 0 || width <= 0 || height <= 0 || width > 512 || height > 512 {
            return None;
        }
        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        let dc = CreateCompatibleDC(None);
        let lines = GetDIBits(
            dc,
            bitmap,
            0,
            height as u32,
            Some(pixels.as_mut_ptr() as *mut core::ffi::c_void),
            &mut bmi,
            DIB_RGB_COLORS,
        );
        let _ = DeleteDC(dc);
        if lines == 0 {
            return None;
        }
        // The shell hands out premultiplied pixels; a PNG wants straight ones.
        let premultiplied = pixels.chunks(4).all(|px| px[0] <= px[3] && px[1] <= px[3] && px[2] <= px[3]);
        for px in pixels.chunks_mut(4) {
            px.swap(0, 2); // BGRA -> RGBA
            let alpha = px[3] as u32;
            if premultiplied && alpha > 0 && alpha < 255 {
                for channel in &mut px[..3] {
                    *channel = ((*channel as u32 * 255 + alpha / 2) / alpha).min(255) as u8;
                }
            }
        }
        Some((width as u32, height as u32, pixels))
    }
}

/// What to pin for a file dropped on the dock: an app's key, or None when
/// the file isn't an app (only programs and their shortcuts can be pinned).
pub fn pin_key_for(path: &str) -> Option<String> {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".exe") {
        return std::path::Path::new(path).is_file().then(|| path.to_string());
    }
    if !lower.ends_with(".lnk") {
        return None;
    }
    let _com = Com::init();
    // A shortcut to a Store app carries the app's id.
    let store: Option<IPropertyStore> =
        unsafe { SHGetPropertyStoreFromParsingName(&HSTRING::from(path), None, GPS_DEFAULT) }.ok();
    if let Some(id) = store.as_ref().and_then(app_id_of) {
        if !id.contains('\\') {
            return Some(format!("{APPS_FOLDER}{id}"));
        }
    }
    let link: IShellLinkW = unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER) }.ok()?;
    let file: IPersistFile = link.cast().ok()?;
    unsafe { file.Load(&HSTRING::from(path), STGM_READ) }.ok()?;
    let mut target = [0u16; 1024];
    unsafe { link.GetPath(&mut target, std::ptr::null_mut(), 0) }.ok()?;
    let len = target.iter().position(|c| *c == 0).unwrap_or(target.len());
    let target = String::from_utf16_lossy(&target[..len]);
    if target.to_ascii_lowercase().ends_with(".exe") && std::path::Path::new(&target).is_file() {
        Some(target)
    } else {
        // A shortcut with arguments or to a non-exe: pin the shortcut itself.
        Some(path.to_string())
    }
}

/// Open files with a specific app, like dropping them on its taskbar button.
pub fn open_with(key: &str, paths: &[String]) {
    if paths.is_empty() {
        return;
    }
    if is_shell_key(key) {
        let _com = Com::init();
        if activate_for_files(&key[APPS_FOLDER.len()..], paths).is_some() {
            return;
        }
        // Not every app takes files this way: open them normally instead.
        paths.iter().for_each(|p| super::actions::open_file(p));
        return;
    }
    let args = paths.iter().map(|p| format!("\"{}\"", p.replace('"', ""))).collect::<Vec<_>>().join(" ");
    let (file, params) = (wide(key), wide(&args));
    unsafe {
        ShellExecuteW(None, w!("open"), PCWSTR(file.as_ptr()), PCWSTR(params.as_ptr()), None, SW_SHOWNORMAL);
    }
}

fn activate_for_files(app_id: &str, paths: &[String]) -> Option<()> {
    unsafe {
        let mut pidls: Vec<*mut ITEMIDLIST> = Vec::new();
        for path in paths {
            let mut pidl: *mut ITEMIDLIST = std::ptr::null_mut();
            if SHParseDisplayName(&HSTRING::from(path.as_str()), None, &mut pidl, 0, None).is_ok() && !pidl.is_null() {
                pidls.push(pidl);
            }
        }
        let result = (|| {
            if pidls.is_empty() {
                return None;
            }
            let list: Vec<*const ITEMIDLIST> = pidls.iter().map(|p| *p as *const ITEMIDLIST).collect();
            let items = SHCreateShellItemArrayFromIDLists(&list).ok()?;
            let manager: IApplicationActivationManager =
                CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_LOCAL_SERVER).ok()?;
            manager.ActivateForFile(&HSTRING::from(app_id), &items, w!("open")).ok()?;
            Some(())
        })();
        for pidl in pidls {
            ILFree(Some(pidl as *const ITEMIDLIST));
        }
        result
    }
}
