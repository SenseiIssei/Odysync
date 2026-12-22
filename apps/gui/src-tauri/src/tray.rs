//! System tray icon with menu for background operation.
//!
//! The tray lets the user open the window, scan for updates, or quit.
//! When the window is closed, the app continues running in the tray
//! so scheduled background scans can still notify the user. There is no
//! window then, only this process; see `window`.

use crate::state::AppState;
use crate::window;

use tauri::{
    AppHandle, Emitter, Manager,
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
};

pub fn setup(app: &AppHandle) -> tauri::Result<()> {
    let mut changes = app.state::<AppState>().config_changes();
    let texts = app.state::<AppState>().texts();
    let show = MenuItem::with_id(app, "show", texts.get("tray.show"), true, None::<&str>)?;
    let scan = MenuItem::with_id(app, "scan", texts.get("tray.scan"), true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", texts.get("tray.quit"), true, None::<&str>)?;

    let menu = Menu::with_items(app, &[&show, &scan, &quit])?;

    TrayIconBuilder::new()
        .icon(app.default_window_icon().unwrap().clone())
        .tooltip("Odysync")
        .menu(&menu)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => {
                window::show(app, None);
            }
            "scan" => {
                // A new window scans by itself; one that is there is told to.
                if window::show(app, Some("updates")) {
                    let _ = app.emit("tray-scan", ());
                }
            }
            "quit" => {
                // While something is being installed the window asks first.
                if app.state::<AppState>().is_applying() {
                    // It exists: it stays until the install has ended.
                    window::show(app, None);
                    let _ = app.emit("tray-quit", ());
                } else {
                    app.exit(0);
                }
            }
            _ => {}
        })
        .build(app)?;

    // Another language chosen in the settings.
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let mut spoken = texts.language();
        while changes.changed().await.is_ok() {
            let texts = state.texts();
            if texts.language() == spoken {
                continue;
            }
            spoken = texts.language();
            for (item, key) in [
                (&show, "tray.show"),
                (&scan, "tray.scan"),
                (&quit, "tray.quit"),
            ] {
                if let Err(e) = item.set_text(texts.get(key)) {
                    tracing::warn!(error = %e, "could not translate the tray menu");
                }
            }
        }
    });

    Ok(())
}
