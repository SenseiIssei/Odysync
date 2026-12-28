//! The main window, which exists only while somebody looks at it.
//!
//! A hidden window keeps the whole WebView alive: half a dozen processes and
//! a few hundred megabytes for a tray icon. So closing the window really
//! closes it, and opening it builds a new one. Everything that has to outlive
//! it (settings, scan results, a running scan) lives in [`AppState`].
//!
//! The exception is an installation: the page that started it shows its
//! progress and its result, and asks before quitting. Until it has ended the
//! window is only hidden.

use std::sync::Mutex;

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::state::AppState;

const MAIN: &str = "main";

/// The window, if there is one.
pub fn main(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(MAIN)
}

/// Whether somebody can see the window.
pub fn is_visible(app: &AppHandle) -> bool {
    main(app).is_some_and(|w| w.is_visible().unwrap_or(false))
}

/// Bring the window to the front, building it if necessary, also when it is
/// minimised. A new one opens on `page`; one that is there stays where it is.
///
/// Returns whether it was there already.
pub fn show(app: &AppHandle, page: Option<&'static str>) -> bool {
    if let Some(window) = main(app) {
        front(&window);
        return true;
    }
    // Building a window waits for the event loop, and on Windows this may be
    // running on it.
    let app = app.clone();
    std::thread::spawn(move || {
        // Two quick clicks are one window.
        static BUILDING: Mutex<()> = Mutex::new(());
        let _one = BUILDING.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(window) = main(&app) {
            return front(&window);
        }
        if let Err(e) = build(&app, page) {
            tracing::error!(error = %e, "could not open the window");
        }
    });
    false
}

fn front(window: &WebviewWindow) {
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
}

/// Build the window that `tauri.conf.json` describes. It says `create: false`,
/// because a start into the tray needs none.
pub fn build(app: &AppHandle, page: Option<&str>) -> tauri::Result<()> {
    let started = std::time::Instant::now();
    app.state::<AppState>().mark_window_new();
    let mut config = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == MAIN)
        .cloned()
        .unwrap_or_default();
    if let Some(page) = page {
        config.url = WebviewUrl::App(format!("#{page}").into());
    }
    WebviewWindowBuilder::from_config(app, &config)?.build()?;
    tracing::info!(ms = started.elapsed().as_millis() as u64, "window built");
    Ok(())
}

/// By then the processes of a closed window have ended.
const AFTER_CLOSING: std::time::Duration = std::time::Duration::from_secs(5);

/// Nobody looks at the app any more, or a scan without a window has ended:
/// give back what was only needed for that.
pub fn rest(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(AFTER_CLOSING).await;
        if main(&app).is_none() {
            odysync_core::platform::give_back_memory();
        }
    });
}

/// The user closed the window. Returns whether it must stay, hidden.
pub fn keep_on_close(app: &AppHandle) -> bool {
    if !app.state::<AppState>().is_applying() {
        return false;
    }
    if let Some(window) = main(app) {
        let _ = window.hide();
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        app.state::<AppState>().apply_ended().await;
        // Shown again in the meantime: then it closes like any other.
        if !is_visible(&app)
            && let Some(window) = main(&app)
        {
            let _ = window.destroy();
        }
    });
    true
}
