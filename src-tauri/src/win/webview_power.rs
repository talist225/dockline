//! Lets a bar's web view rest while it's hidden (a game is fullscreen on
//! its monitor): WebView2 pauses its scripts and timers and gives back
//! memory, so the bars cost nothing while you play. Woken before showing.

use tauri::WebviewWindow;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2_19, ICoreWebView2_3, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
};
use windows::core::Interface;

pub fn rest(window: &WebviewWindow) {
    let _ = window.with_webview(|webview| unsafe {
        let controller = webview.controller();
        // Suspending needs an invisible web view.
        let _ = controller.SetIsVisible(false);
        let Ok(core) = controller.CoreWebView2() else { return };
        if let Ok(core) = core.cast::<ICoreWebView2_19>() {
            let _ = core.SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW);
        }
        if let Ok(core) = core.cast::<ICoreWebView2_3>() {
            let done = webview2_com::TrySuspendCompletedHandler::create(Box::new(|_, _| Ok(())));
            let _ = core.TrySuspend(&done);
        }
    });
}

pub fn wake(window: &WebviewWindow) {
    let _ = window.with_webview(|webview| unsafe {
        let controller = webview.controller();
        if let Ok(core) = controller.CoreWebView2() {
            if let Ok(core) = core.cast::<ICoreWebView2_3>() {
                let _ = core.Resume();
            }
            if let Ok(core) = core.cast::<ICoreWebView2_19>() {
                let _ = core.SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL);
            }
        }
        let _ = controller.SetIsVisible(true);
    });
}
