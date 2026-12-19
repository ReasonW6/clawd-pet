//! The settings window, made when it is first asked for.

use crate::log::OrLog;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

#[tauri::command]
pub fn open_settings(app: AppHandle) {
    show_settings(&app);
}

pub fn show_settings(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("settings") {
        w.unminimize().or_log("unminimize the settings");
        w.set_focus().or_log("focus the settings");
        return;
    }
    // Being made already (the tray's double click and its menu come close together): a
    // second one with the same label would fail.
    if SETTINGS_OPENING.swap(true, Ordering::SeqCst) {
        return;
    }
    // Let go however the thread ends, a panic too: the settings could never open again.
    struct Opening;
    impl Drop for Opening {
        fn drop(&mut self) {
            SETTINGS_OPENING.store(false, Ordering::SeqCst);
        }
    }
    let opening = Opening;
    // Webviews sharing a data folder must be started with the same browser arguments.
    // The pet's (software rendering, no separate GPU process) save some 64 MB of memory
    // (window.md).
    let args = app.config().app.windows.iter().find(|w| w.label == "main").and_then(|w| w.additional_browser_args.clone());
    // Creating a window from an event handler on the main thread deadlocks on Windows.
    let app = app.clone();
    std::thread::spawn(move || {
        let _opening = opening;
        let mut builder = WebviewWindowBuilder::new(&app, "settings", WebviewUrl::App("settings.html".into()));
        if let Some(args) = &args {
            builder = builder.additional_browser_args(args);
        }
        builder
            .title("Clawd Pet 设置")
            // The page draws its own title bar.
            .decorations(false)
            .inner_size(680.0, 760.0)
            .min_inner_size(560.0, 480.0)
            // For "paste" in the page's own right-click menu; otherwise WebView2 asks first.
            .enable_clipboard_access()
            // Only its own pages, as every window (the "own-pages" plugin in main.rs): no link
            // followed by mistake may take it elsewhere, where another site could read the
            // clipboard too. A link asking for a new window goes to the browser.
            .on_new_window(crate::shell::no_new_window)
            .center()
            .build()
            .or_log("open the settings");
    });
}

/// The settings window is being made (`show_settings`).
static SETTINGS_OPENING: AtomicBool = AtomicBool::new(false);
