//! System tray icon with menu for background operation.
//!
//! The tray lets the user open the window, scan for updates, start or pause
//! automatic care, or quit. When the window is closed, the app continues
//! running in the tray so scheduled background scans can still notify the
//! user. There is no window then, only this process; see `window`.

use crate::care_state::{self, Care};
use crate::state::AppState;
use crate::texts::Texts;
use crate::{automation, window};

use jiff::{SignedDuration, Timestamp};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{
    AppHandle, Emitter, Manager, Wry,
    menu::{IsMenuItem, Menu, MenuItem, PredefinedMenuItem},
    tray::{TrayIconBuilder, TrayIconEvent},
};

/// How long "Pause automatic care" lasts. It ends by itself: nobody should
/// have to remember to switch the care of their computer on again.
const PAUSE: SignedDuration = SignedDuration::from_hours(24);

/// The entries of the menu. Automatic care has some on Windows only.
struct Entries {
    show: MenuItem<Wry>,
    scan: MenuItem<Wry>,
    care: MenuItem<Wry>,
    pause: MenuItem<Wry>,
    quit: MenuItem<Wry>,
    /// Care that was started here has not ended yet.
    caring: AtomicBool,
    /// What the pause entry says right now, so that a click does just that
    /// even if the pause has ended since.
    resumes: AtomicBool,
}

impl Entries {
    fn new(app: &AppHandle) -> tauri::Result<Self> {
        let item = |id: &str| MenuItem::with_id(app, id, "", true, None::<&str>);
        Ok(Self {
            show: item("show")?,
            scan: item("scan")?,
            care: item("care")?,
            pause: item("pause")?,
            quit: item("quit")?,
            caring: AtomicBool::new(false),
            resumes: AtomicBool::new(false),
        })
    }

    fn menu(&self, app: &AppHandle) -> tauri::Result<Menu<Wry>> {
        let mut items: Vec<&dyn IsMenuItem<Wry>> = vec![&self.show, &self.scan];
        let above = PredefinedMenuItem::separator(app)?;
        let below = PredefinedMenuItem::separator(app)?;
        if cfg!(windows) {
            items.extend([
                &above as &dyn IsMenuItem<Wry>,
                &self.care,
                &self.pause,
                &below,
            ]);
        }
        items.push(&self.quit);
        Menu::with_items(app, &items)
    }

    /// Say what is true now, in the language in use.
    fn refresh(&self, texts: &Texts, care: &Care) {
        let caring = self.caring.load(Ordering::Acquire);
        let resumes = care.enabled && care.is_paused();
        self.resumes.store(resumes, Ordering::Release);
        let pause = if resumes { "tray.resume" } else { "tray.pause" };
        let done = [
            self.show.set_text(texts.get("tray.show")),
            self.scan.set_text(texts.get("tray.scan")),
            self.care.set_text(texts.get("tray.care")),
            self.pause.set_text(texts.get(pause)),
            self.quit.set_text(texts.get("tray.quit")),
            self.care.set_enabled(care.quiet && !caring),
            self.pause.set_enabled(care.quiet && care.enabled),
        ];
        if let Some(Err(e)) = done.into_iter().find(Result::is_err) {
            tracing::warn!(error = %e, "could not update the tray menu");
        }
    }
}

fn refresh(app: &AppHandle) {
    let texts = app.state::<AppState>().texts();
    let care = care_state::changes(app).borrow().clone();
    app.state::<Arc<Entries>>().refresh(&texts, &care);
}

pub fn setup(app: &AppHandle) -> tauri::Result<()> {
    let entries = Arc::new(Entries::new(app)?);
    let menu = entries.menu(app)?;
    app.manage(entries);
    let mut settings = app.state::<AppState>().config_changes();
    let mut care = care_state::changes(app);
    refresh(app);

    TrayIconBuilder::new()
        .icon(app.default_window_icon().unwrap().clone())
        .tooltip("Odysync")
        .menu(&menu)
        .on_tray_icon_event(|tray, event| {
            // A pause can have ended since: look when somebody comes near.
            if matches!(event, TrayIconEvent::Enter { .. }) {
                refresh(tray.app_handle());
            }
        })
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
            "care" => care_now(app),
            "pause" => pause_or_resume(app),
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

    // Another language, or automatic care was switched or paused.
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::select! {
                Ok(()) = settings.changed() => {}
                Ok(()) = care.changed() => {}
                else => break,
            }
            refresh(&app);
        }
    });

    Ok(())
}

/// Start care once. Until it has ended the entry is grey.
fn care_now(app: &AppHandle) {
    let entries = Arc::clone(&app.state::<Arc<Entries>>());
    if entries.caring.swap(true, Ordering::AcqRel) {
        return;
    }
    refresh(app);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(e) = automation::run_now(&app).await {
            tracing::warn!(error = %e.en, "care from the tray did not run");
        }
        entries.caring.store(false, Ordering::Release);
        refresh(&app);
    });
}

fn pause_or_resume(app: &AppHandle) {
    let resumes = app.state::<Arc<Entries>>().resumes.load(Ordering::Acquire);
    let until = (!resumes).then(|| Timestamp::now() + PAUSE);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        // What came of it arrives as a change.
        if let Err(e) = automation::pause(&app, until).await {
            tracing::warn!(error = %e.en, "automatic care could not be paused");
        }
    });
}
