mod config;
#[cfg(windows)]
mod win;

use tauri::RunEvent;

/// Closes the bars. The native Windows taskbar comes back on exit.
#[tauri::command]
fn quit(app: tauri::AppHandle) {
    app.exit(0);
}

/// Tells the UI whether Windows blur is active behind the top bars.
#[tauri::command]
fn bar_material() -> String {
    #[cfg(windows)]
    {
        win::bars::material().to_string()
    }
    #[cfg(not(windows))]
    {
        "solid".to_string()
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(windows)]
    if win::handle_cli() {
        return;
    }

    #[cfg(windows)]
    let builder = tauri::Builder::default().invoke_handler(tauri::generate_handler![
        quit,
        bar_material,
        win::commands::windows_snapshot,
        win::commands::app_meta,
        win::commands::app_icon,
        win::commands::toggle_window,
        win::commands::focus_window,
        win::commands::close_window,
        win::commands::launch_app,
        win::commands::open_start,
        win::commands::open_search,
        win::commands::bar_identity,
        win::commands::set_dock_width,
        win::commands::set_edit_mode,
        win::commands::get_config,
        win::commands::set_config,
        win::commands::reset_config,
        win::commands::open_config_file,
        win::commands::list_fonts,
        win::commands::open_settings,
        win::commands::popup_previews,
        win::commands::popup_folder,
        win::commands::popup_hide,
        win::commands::popup_hide_soon,
        win::commands::popup_keep,
        win::commands::control_center,
        win::commands::top_panel,
        win::commands::popup_label,
        win::commands::popup_fit,
        win::commands::get_media,
        win::commands::media_control,
        win::commands::get_system_status,
        win::commands::get_ai_usage,
        win::commands::refresh_ai_usage,
        win::commands::get_activity,
        win::commands::island_peek,
        win::commands::app_volume,
        win::commands::nudge_app_volume,
        win::commands::set_app_mute,
        win::commands::set_volume,
        win::commands::set_mute,
        win::commands::open_windows_settings,
        win::commands::open_quick_settings,
        win::commands::open_notifications,
        win::commands::get_tray,
        win::commands::tray_click,
        win::commands::tray_overflow,
        win::commands::app_info,
        win::commands::get_system_colors,
        win::commands::desktop_layouts,
        win::commands::save_desktop_layout,
        win::commands::restore_desktop_layout,
        win::commands::set_autostart,
        win::commands::run_update,
        win::commands::get_pinned,
        win::commands::set_pinned,
    ]);
    #[cfg(not(windows))]
    let builder = tauri::Builder::default().invoke_handler(tauri::generate_handler![quit, bar_material]);

    let app = builder
        .setup(|app| {
            #[cfg(windows)]
            win::start(app.handle())?;
            #[cfg(not(windows))]
            let _ = app;
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building the taskbar");

    app.run(|_app, event| match event {
        // Closing the settings window must not quit the bars.
        RunEvent::ExitRequested { code: None, api, .. } => api.prevent_exit(),
        RunEvent::Exit => {
            #[cfg(windows)]
            win::shutdown();
        }
        _ => {}
    });
}
