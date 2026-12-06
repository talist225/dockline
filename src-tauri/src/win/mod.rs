//! Everything Windows-specific: the bars on every monitor, the native
//! taskbar, settings, and the safety net that always brings the native
//! taskbar back.

mod actions;
mod activity;
mod ai_usage;
mod app_volume;
mod app_ids;
mod appbar;
mod autostart;
pub mod bars;
pub mod commands;
mod desktop_icons;
mod desktop_layouts;
mod encode;
mod file_watch;
mod focus_frame;
mod fonts;
mod fullscreen;
mod hotkeys;
mod icons;
mod instance;
mod media;
mod monitors;
mod native_taskbar;
mod popup;
mod shelf;
mod slide;
mod system;
mod system_colors;
mod thumbs;
mod tray_host;
mod webview_drop;
mod webview_power;
mod window_style;
mod windows_tracker;

use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{AppHandle, Emitter, Manager};
use windows::Win32::Foundation::HWND;

use crate::config::{self, Config};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;

static STARTED: AtomicBool = AtomicBool::new(false);
static WAS_AUTOHIDE: AtomicBool = AtomicBool::new(false);

pub(crate) fn to_hwnd(raw: isize) -> HWND {
    HWND(raw as *mut core::ffi::c_void)
}

/// Helper modes of the same executable. Returns true when this process
/// should exit right away instead of showing the bars.
pub fn handle_cli() -> bool {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("--watchdog") => {
            let pid: u32 = args.get(2).and_then(|value| value.parse().ok()).unwrap_or(0);
            let was_autohide = args.get(3).map(|value| value == "1").unwrap_or(false);
            if pid != 0 {
                native_taskbar::watch_and_restore(pid, was_autohide);
            }
            true
        }
        Some("--restore") => {
            native_taskbar::restore(false);
            true
        }
        Some("--quit") => {
            instance::quit_running();
            true
        }
        // A second copy just exits; the first one keeps running.
        _ => !instance::acquire_single_instance(),
    }
}

pub fn config_path(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok().map(|dir| dir.join("config.json"))
}

pub fn start(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    // Settings first: they decide which bars exist and how they look.
    let path = config_path(app).ok_or("no config folder")?;
    let loaded = config::load(&path).unwrap_or_default();
    config::set_current(loaded);

    // Started with Windows: Explorer may still be setting up its taskbar.
    for _ in 0..40 {
        if native_taskbar::explorer_ready() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }

    if let Some(dir) = path.parent() {
        desktop_icons::set_log_folder(dir);
    }
    // Hiding the native taskbar and reserving room for the bars makes
    // Explorer move desktop icons; put them back afterwards.
    desktop_icons::remember();
    native_taskbar::measure_space();
    let was_autohide = native_taskbar::hide(config::current().keep_desktop);
    WAS_AUTOHIDE.store(was_autohide, Ordering::SeqCst);
    STARTED.store(true, Ordering::SeqCst);
    spawn_watchdog(was_autohide);
    install_panic_restore();

    bars::init(app);
    shelf::init(app);
    bars::reconcile();
    bars::update_auto_hide();
    hotkeys::sync();
    desktop_icons::restore_soon();
    popup::create(app);

    let emitter = app.clone();
    windows_tracker::start(Box::new(move |snapshot| {
        let _ = emitter.emit("windows-changed", snapshot);
        // A window opened, closed or was maximized: bars under it react now,
        // not at the next check.
        let _ = emitter.run_on_main_thread(bars::check_overlap);
    }));
    fullscreen::evaluate();
    focus_frame::refresh();

    let media_emitter = app.clone();
    media::start(Box::new(move |info| {
        let _ = media_emitter.emit("media-changed", info);
        let _ = media_emitter.run_on_main_thread(popup::on_media_changed);
    }));
    let tray_emitter = app.clone();
    tray_host::start(Box::new(move |icons| {
        let _ = tray_emitter.emit("tray-changed", icons);
        let _ = tray_emitter.run_on_main_thread(popup::on_tray_changed);
    }));

    let quitter = app.clone();
    instance::listen_for_quit(move || quitter.exit(0));
    remember_app_path(&path);

    let system_emitter = app.clone();
    system::start(Box::new(move |status| {
        let _ = system_emitter.emit("system-changed", status);
    }));
    let usage_emitter = app.clone();
    let activity_emitter = app.clone();
    activity::start(Box::new(move |activity| {
        let _ = activity_emitter.emit("activity-changed", activity);
    }));
    ai_usage::start(Box::new(move |snapshot| {
        let _ = usage_emitter.emit("ai-usage-changed", snapshot);
    }));

    // Edits to config.json (from settings or by hand) apply right away.
    if let Some(dir) = path.parent() {
        let watcher_app = app.clone();
        file_watch::watch_folder(dir.to_path_buf(), move || reload_config(&watcher_app));
    }
    Ok(())
}

/// Re-read config.json. A broken file keeps the last good settings.
pub fn reload_config(app: &AppHandle) {
    let Some(path) = config_path(app) else { return };
    match config::load(&path) {
        Ok(next) => apply_config(app, next),
        Err(message) => {
            let _ = app.emit("config-error", message);
        }
    }
}

/// Make `next` the live config: tell every window and re-place the bars.
pub fn apply_config(app: &AppHandle, next: Config) {
    let previous = config::current();
    if !config::set_current(next.clone()) {
        return;
    }
    let _ = app.emit("config-changed", &next);
    if previous.ai_usage != next.ai_usage || previous.top_bar.enabled != next.top_bar.enabled {
        ai_usage::refresh();
    }
    let frame_changed = previous.focus_frame != next.focus_frame || previous.theme != next.theme;
    let _ = app.run_on_main_thread(move || {
        bars::on_config_changed(&previous, &next);
        if frame_changed {
            focus_frame::refresh();
        }
    });
}

/// Puts the native taskbar back. Safe to call more than once.
pub fn shutdown() {
    if !STARTED.swap(false, Ordering::SeqCst) {
        return;
    }
    desktop_icons::prepare_exit();
    bars::remove_all();
    native_taskbar::restore(WAS_AUTOHIDE.load(Ordering::SeqCst));
    tray_host::stop();
    hotkeys::stop();
    desktop_icons::finish();
}

static COLORS: std::sync::Mutex<Option<system_colors::SystemColors>> = std::sync::Mutex::new(None);

/// Windows' light/dark mode and accent, as last read.
pub fn colors() -> system_colors::SystemColors {
    let cached = COLORS.lock().ok().and_then(|c| c.clone());
    cached.unwrap_or_else(|| {
        let read = system_colors::read();
        if let Ok(mut c) = COLORS.lock() {
            *c = Some(read.clone());
        }
        read
    })
}

/// Whether the bars should be light right now.
pub fn is_light(cfg: &config::Config) -> bool {
    match cfg.theme.appearance {
        config::Appearance::Light => true,
        config::Appearance::Dark => false,
        config::Appearance::Auto => colors().light,
    }
}

/// Windows changed its colors or light/dark mode. Main thread.
pub fn on_colors_changed() {
    let next = system_colors::read();
    let changed = COLORS.lock().map(|mut c| {
        let changed = c.as_ref() != Some(&next);
        *c = Some(next.clone());
        changed
    });
    if changed.unwrap_or(false) {
        bars::emit_all("system-colors", next);
        bars::reapply_materials();
        focus_frame::refresh();
    }
}

/// WebView2 options shared by every window of the app (they must match, or
/// a second window can't join the first one's browser). Cuts what a
/// taskbar never uses, and runs all our pages in one renderer process
/// instead of one per window: noticeably less memory.
pub const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,Translate,msEdgeTranslate,AutofillServerCommunication,msEdgeShoppingAssistant --disable-background-networking --disable-component-update --disable-domain-reliability --no-pings --renderer-process-limit=1";

pub fn was_autohide() -> bool {
    WAS_AUTOHIDE.load(Ordering::SeqCst)
}

/// update.cmd reads this to close and restart the installed app.
fn remember_app_path(config: &std::path::Path) {
    if cfg!(debug_assertions) {
        return; // a dev build is not the installed app
    }
    if let (Some(dir), Ok(exe)) = (config.parent(), std::env::current_exe()) {
        let _ = std::fs::write(dir.join("app-path.txt"), exe.display().to_string());
        autostart::heal(dir);
    }
}

/// The project folder this build was made from (for "update from source").
pub fn source_dir() -> Option<PathBuf> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent()?.to_path_buf();
    dir.join("update.cmd").exists().then_some(dir)
}

/// A second, invisible copy of this exe that waits for us to exit (even by
/// a crash) and then restores the native taskbar.
fn spawn_watchdog(was_autohide: bool) {
    let Ok(exe) = std::env::current_exe() else { return };
    let spawn = |flags: u32| {
        std::process::Command::new(&exe)
            .arg("--watchdog")
            .arg(std::process::id().to_string())
            .arg(if was_autohide { "1" } else { "0" })
            .creation_flags(flags)
            .spawn()
    };
    // Break away from any job object (e.g. `tauri dev`) so the watchdog
    // survives when the bar's process tree is killed.
    if spawn(CREATE_NO_WINDOW | CREATE_BREAKAWAY_FROM_JOB).is_err() {
        let _ = spawn(CREATE_NO_WINDOW);
    }
}

fn install_panic_restore() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        shutdown();
        default_hook(info);
    }));
}
