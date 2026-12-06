//! Files dragged from Explorer onto the dock.
//!
//! A web page never learns where a dropped file lives. So the dock hands the
//! dropped files to us through WebView2 (`postMessageWithAdditionalObjects`)
//! together with what to do with them, and the paths are read here:
//! - "open": open the files with that app, like dropping onto a taskbar button.
//! - "pin": programs and shortcuts become pinned apps at the drop point.

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, WebviewWindow};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2File, ICoreWebView2WebMessageReceivedEventArgs, ICoreWebView2WebMessageReceivedEventArgs2,
};
use webview2_com::WebMessageReceivedEventHandler;
use windows::core::{Interface, PWSTR};
use windows::Win32::System::Com::CoTaskMemFree;

const PREFIX: &str = "taskbar-drop:";
/// More than this in one drop is almost certainly a mistake.
const MAX_FILES: usize = 20;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Request {
    action: String,
    /// The app to open the files with.
    key: Option<String>,
    /// Where pinned apps go among the pinned entries.
    index: Option<usize>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Pinned {
    index: usize,
    keys: Vec<String>,
}

fn take(text: PWSTR) -> Option<String> {
    if text.is_null() {
        return None;
    }
    let value = unsafe { text.to_string() }.ok();
    unsafe { CoTaskMemFree(Some(text.0 as *const core::ffi::c_void)) };
    value
}

/// Listen for drops on this bar's web view. Main thread.
pub fn attach(window: &WebviewWindow, app: AppHandle) {
    let label = window.label().to_string();
    let _ = window.with_webview(move |webview| unsafe {
        let Ok(core) = webview.controller().CoreWebView2() else { return };
        let handler = WebMessageReceivedEventHandler::create(Box::new(move |_sender, args| {
            if let Some(args) = args {
                handle(&app, &label, &args);
            }
            Ok(())
        }));
        let mut token = 0i64;
        let _ = core.add_WebMessageReceived(&handler, &mut token);
    });
}

fn handle(app: &AppHandle, label: &str, args: &ICoreWebView2WebMessageReceivedEventArgs) {
    let mut text = PWSTR::null();
    // Not a string: one of Tauri's own messages.
    if unsafe { args.TryGetWebMessageAsString(&mut text) }.is_err() {
        return;
    }
    let Some(message) = take(text) else { return };
    let Some(body) = message.strip_prefix(PREFIX) else { return };
    let Ok(request) = serde_json::from_str::<Request>(body) else { return };
    let paths = dropped_paths(args);
    if paths.is_empty() {
        return;
    }
    // Shell work (shortcuts, activation) can take a moment: not on the UI thread.
    let app = app.clone();
    let label = label.to_string();
    std::thread::spawn(move || match request.action.as_str() {
        "open" => {
            if let Some(key) = request.key.filter(|k| !k.is_empty()) {
                super::app_ids::open_with(&key, &paths);
            }
        }
        "pin" => {
            let mut keys: Vec<String> = Vec::new();
            for key in paths.iter().filter_map(|p| super::app_ids::pin_key_for(p)) {
                if !keys.contains(&key) {
                    keys.push(key);
                }
            }
            if !keys.is_empty() {
                let payload = Pinned { index: request.index.unwrap_or(usize::MAX), keys };
                let _ = app.emit_to(label.as_str(), "dock-pin", payload);
            }
        }
        _ => {}
    });
}

fn dropped_paths(args: &ICoreWebView2WebMessageReceivedEventArgs) -> Vec<String> {
    let Ok(args) = args.cast::<ICoreWebView2WebMessageReceivedEventArgs2>() else { return Vec::new() };
    let Ok(objects) = (unsafe { args.AdditionalObjects() }) else { return Vec::new() };
    let mut count = 0u32;
    if unsafe { objects.Count(&mut count) }.is_err() {
        return Vec::new();
    }
    (0..count.min(MAX_FILES as u32))
        .filter_map(|i| unsafe { objects.GetValueAtIndex(i) }.ok())
        .filter_map(|object| object.cast::<ICoreWebView2File>().ok())
        .filter_map(|file| {
            let mut path = PWSTR::null();
            unsafe { file.Path(&mut path) }.ok()?;
            take(path).filter(|p| !p.is_empty())
        })
        .collect()
}
