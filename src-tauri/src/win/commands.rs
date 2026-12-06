//! Commands the UI can call.

use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use super::{actions, autostart, bars, fonts, icons, media, popup, system, tray_host, windows_tracker};
use crate::config::{self, Config};

// ---- windows and apps ----

#[tauri::command]
pub fn windows_snapshot() -> windows_tracker::Snapshot {
    windows_tracker::current()
}

/// Name and icon of an app. Async so icon extraction never blocks the UI.
#[tauri::command]
pub async fn app_meta(exe: String) -> icons::AppMeta {
    icons::app_meta(&exe)
}

/// An app's icon at exactly `px` device pixels (see icons::app_icon).
#[tauri::command]
pub async fn app_icon(exe: String, px: u32) -> Option<String> {
    icons::app_icon(&exe, px)
}

#[tauri::command]
pub fn toggle_window(hwnd: isize) {
    actions::toggle(hwnd, windows_tracker::last_active());
}

#[tauri::command]
pub fn focus_window(hwnd: isize) {
    actions::focus(hwnd);
}

#[tauri::command]
pub fn close_window(hwnd: isize) {
    actions::close(hwnd);
}

#[tauri::command]
pub fn launch_app(exe: String) {
    actions::launch(&exe);
}

#[tauri::command]
pub fn open_start() {
    actions::open_start();
}

#[tauri::command]
pub fn open_search() {
    actions::open_search();
}

// ---- bars ----

/// Which bar this window is (top bar or dock) and on which monitor.
#[tauri::command]
pub fn bar_identity(window: WebviewWindow) -> Option<bars::Identity> {
    bars::identity(window.label())
}

#[tauri::command]
pub fn set_dock_width(window: WebviewWindow, width: f64) {
    if width.is_finite() && width > 0.0 {
        bars::set_dock_width(window.label(), width);
    }
}

/// One app's volume (its exe and its windows), or None while it plays nothing.
#[tauri::command]
pub async fn app_volume(exe: String, hwnds: Vec<isize>) -> Option<super::app_volume::AppVolume> {
    super::app_volume::get(&exe, &hwnds)
}

#[tauri::command]
pub async fn nudge_app_volume(exe: String, hwnds: Vec<isize>, delta: i32) -> Option<super::app_volume::AppVolume> {
    super::app_volume::nudge(&exe, &hwnds, delta.clamp(-100, 100))
}

#[tauri::command]
pub async fn set_app_mute(exe: String, hwnds: Vec<isize>, muted: bool) -> Option<super::app_volume::AppVolume> {
    super::app_volume::set_mute(&exe, &hwnds, muted)
}

/// Live activity: camera and microphone in use, copies.
#[tauri::command]
pub fn get_activity() -> super::activity::Activity {
    super::activity::current()
}

/// A live activity in the island: bring it back for a moment if it stepped
/// aside for a window.
#[tauri::command]
pub fn island_peek(app: AppHandle, window: WebviewWindow, ms: u64) {
    if !crate::config::current().top_bar.live.peek {
        return;
    }
    let label = window.label().to_string();
    let _ = app.run_on_main_thread(move || bars::peek(&label, ms));
}

/// Edit mode is shared: turning it on in one bar turns it on in all.
#[tauri::command]
pub fn set_edit_mode(app: AppHandle, on: bool) {
    let _ = app.emit("edit-mode", on);
}

// ---- popup: live previews and folders ----

#[tauri::command]
pub fn popup_previews(window: WebviewWindow, anchor_x: f64, hwnds: Vec<isize>) {
    popup::show_previews(window.label(), anchor_x, &hwnds);
}

#[tauri::command]
pub fn popup_folder(window: WebviewWindow, anchor_x: f64, folder: serde_json::Value) {
    popup::show_folder(window.label(), anchor_x, folder);
}

#[tauri::command]
pub fn popup_hide() {
    popup::hide();
}

#[tauri::command]
pub fn popup_hide_soon() {
    popup::hide_soon();
}

#[tauri::command]
pub fn popup_keep() {
    popup::cancel_hide();
}

#[tauri::command]
pub fn control_center(window: WebviewWindow, anchor_x: f64) {
    popup::toggle_control_center(window.label(), anchor_x);
}

/// A dock icon's name, shown above it.
#[tauri::command]
pub fn popup_label(window: WebviewWindow, anchor_x: f64, text: String) {
    popup::show_label(window.label(), anchor_x, text);
}

/// Hover on the collapsed top bar.
#[tauri::command]
pub fn top_panel(window: WebviewWindow, anchor_x: f64) {
    popup::show_panel(window.label(), anchor_x);
}

/// The panel's content height (CSS px), so the window fits it exactly.
#[tauri::command]
pub fn popup_fit(height: f64) {
    popup::fit(height);
}

// ---- media and system ----

#[tauri::command]
pub fn get_media() -> Option<media::MediaInfo> {
    media::current()
}

/// "playPause", "next" or "previous".
#[tauri::command]
pub fn media_control(action: String) {
    actions::media_key(&action);
}

#[tauri::command]
pub fn get_system_status() -> system::SystemStatus {
    system::current()
}

/// AI plan usage as last read (see ai_usage.rs).
#[tauri::command]
pub fn get_ai_usage() -> super::ai_usage::Snapshot {
    super::ai_usage::current()
}

/// Read AI plan usage again now (the panel's refresh button).
#[tauri::command]
pub fn refresh_ai_usage() {
    super::ai_usage::refresh();
}

/// Volume 0-100. Async: audio calls never block the UI thread.
#[tauri::command]
pub async fn set_volume(level: f64) {
    system::set_volume(level);
}

#[tauri::command]
pub async fn set_mute(muted: bool) {
    system::set_mute(muted);
}

#[tauri::command]
pub fn open_windows_settings(page: String) {
    actions::open_settings_page(&page);
}

#[tauri::command]
pub fn open_quick_settings() {
    actions::open_quick_settings();
}

#[tauri::command]
pub fn open_notifications() {
    actions::open_notifications();
}

// ---- tray ----

#[tauri::command]
pub fn get_tray() -> Vec<tray_host::TrayIcon> {
    tray_host::list()
}

/// `x`, `y`: the icon's center inside the calling window (CSS pixels).
#[tauri::command]
pub fn tray_click(window: WebviewWindow, id: String, button: String, x: f64, y: f64) {
    let scale = window.scale_factor().unwrap_or(1.0);
    let origin = window.inner_position().map(|p| (p.x, p.y)).unwrap_or((0, 0));
    let screen_x = origin.0 + (x * scale).round() as i32;
    let screen_y = origin.1 + (y * scale).round() as i32;
    tray_host::click(&id, &button, screen_x, screen_y);
    if window.label() == popup::LABEL {
        popup::hide();
    }
}

#[tauri::command]
pub fn tray_overflow(window: WebviewWindow, anchor_x: f64, pinned: Vec<String>) {
    popup::toggle_tray(window.label(), anchor_x, pinned);
}

#[tauri::command]
pub fn get_system_colors() -> super::system_colors::SystemColors {
    super::colors()
}

// ---- desktop icon arrangements ----

#[tauri::command]
pub fn desktop_layouts() -> Vec<super::desktop_icons::SavedLayout> {
    super::desktop_icons::saved()
}

/// Returns how many icons were saved. Async: talks to Explorer.
#[tauri::command]
pub async fn save_desktop_layout() -> Result<usize, String> {
    super::desktop_icons::save_now()
}

/// Returns how many icons moved back.
#[tauri::command]
pub async fn restore_desktop_layout(index: usize) -> Result<usize, String> {
    super::desktop_icons::restore_now(index)
}

// ---- start with Windows, updates ----

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    version: String,
    autostart: bool,
    /// Autostart points at this copy (not an older or dev build).
    autostart_here: bool,
    /// Where update.cmd is, if this build knows its project folder.
    source_dir: Option<String>,
}

#[tauri::command]
pub fn app_info(app: AppHandle) -> AppInfo {
    let (autostart, autostart_here) = autostart::state();
    AppInfo {
        version: app.package_info().version.to_string(),
        autostart,
        autostart_here,
        source_dir: super::source_dir().map(|dir| dir.display().to_string()),
    }
}

#[tauri::command]
pub fn set_autostart(app: AppHandle, on: bool) -> Result<(), String> {
    let dir = super::config_path(&app).and_then(|path| path.parent().map(|d| d.to_path_buf()));
    autostart::set_and_remember(dir.as_deref(), on)
}

/// Opens update.cmd in a console: it closes this app, builds, installs and
/// starts the new version.
#[tauri::command]
pub fn run_update() -> Result<(), String> {
    let dir = super::source_dir().ok_or("project folder not found")?;
    actions::launch(&dir.join("update.cmd").display().to_string());
    Ok(())
}

// ---- settings ----

#[tauri::command]
pub fn get_config() -> Config {
    config::current()
}

#[tauri::command]
pub fn set_config(app: AppHandle, config: Config) -> Result<(), String> {
    let config = config.sanitized();
    let path = super::config_path(&app).ok_or("no config folder")?;
    config::save(&path, &config)?;
    super::apply_config(&app, config);
    Ok(())
}

#[tauri::command]
pub fn reset_config(app: AppHandle) -> Result<(), String> {
    set_config(app, Config::default())
}

#[tauri::command]
pub fn open_config_file(app: AppHandle) -> Result<(), String> {
    let path = super::config_path(&app).ok_or("no config folder")?;
    actions::open_file(&path.to_string_lossy());
    Ok(())
}

/// Installed font families. Async: enumerating fonts can take a moment.
#[tauri::command]
pub async fn list_fonts() -> Vec<String> {
    fonts::installed()
}

/// Opens the settings window, or brings it to the front.
#[tauri::command]
pub async fn open_settings(app: AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("settings") {
        let _ = window.unminimize();
        let _ = window.set_focus();
        return Ok(());
    }
    WebviewWindowBuilder::new(&app, "settings", WebviewUrl::App("index.html".into()))
        .additional_browser_args(super::BROWSER_ARGS)
        .title("Dockline · הגדרות")
        .inner_size(980.0, 700.0)
        .min_inner_size(760.0, 540.0)
        .center()
        .theme(Some(tauri::Theme::Dark))
        .focused(true)
        .build()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

// ---- pinned apps ----

fn pinned_path(app: &AppHandle) -> Option<std::path::PathBuf> {
    app.path().app_config_dir().ok().map(|dir| dir.join("pinned.json"))
}

/// Pinned apps: exe paths, and folders `{ id, name, apps: [exe...] }`.
#[tauri::command]
pub fn get_pinned(app: AppHandle) -> Vec<serde_json::Value> {
    pinned_path(&app)
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

#[tauri::command]
pub fn set_pinned(app: AppHandle, pinned: Vec<serde_json::Value>) -> Result<(), String> {
    let path = pinned_path(&app).ok_or("no config folder")?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(&pinned).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| e.to_string())?;
    // Every dock (one per monitor) shows the same pinned apps.
    let _ = app.emit("pinned-changed", pinned);
    Ok(())
}
