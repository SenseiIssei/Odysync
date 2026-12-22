//! What the tray and the background scan need to know about automatic care,
//! kept in memory: asked once at the start, then told by every change.

use jiff::Timestamp;
use serde::Deserialize;
use tauri::{AppHandle, Listener, Manager};
use tokio::sync::watch;

use crate::automation;

/// The part of [`automation::AutomationStatus`] that matters here.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Care {
    pub enabled: bool,
    /// "Care now" and a pause exist in this installation.
    pub quiet: bool,
    paused_until: Option<Timestamp>,
}

impl Care {
    /// A pause ends by itself, without anybody telling.
    pub fn is_paused(&self) -> bool {
        self.paused_at(Timestamp::now())
    }

    fn paused_at(&self, now: Timestamp) -> bool {
        self.paused_until.is_some_and(|until| now < until)
    }
}

struct Known(watch::Sender<Care>);

pub fn start(app: &AppHandle) {
    app.manage(Known(watch::Sender::default()));
    let handle = app.clone();
    app.listen_any(
        automation::CHANGED,
        move |event| match serde_json::from_str(event.payload()) {
            Ok(care) => set(&handle, care),
            Err(e) => tracing::warn!(error = %e, "automatic care changed to something unknown"),
        },
    );
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        match automation::status(&app).await {
            // A change that was told meanwhile is newer than this answer.
            Ok(status) if *changes(&app).borrow() == Care::default() => set(
                &app,
                Care {
                    enabled: status.enabled,
                    quiet: status.quiet,
                    paused_until: status.paused_until,
                },
            ),
            Ok(_) => {}
            Err(e) => tracing::warn!(error = %e.en, "automatic care could not be asked"),
        }
    });
}

fn set(app: &AppHandle, care: Care) {
    // Only a difference wakes somebody.
    app.state::<Known>().0.send_if_modified(|known| {
        let differs = *known != care;
        *known = care;
        differs
    });
}

pub fn changes(app: &AppHandle) -> watch::Receiver<Care> {
    app.state::<Known>().0.subscribe()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The event carries more than this, and this reads its part.
    #[test]
    fn a_pause_counts_until_it_is_over() {
        let told = r#"{"enabled":true,"frequency":"daily","time":"12:00","quiet":true,
            "paused_until":"2026-12-23T12:00:00Z","last_run":null,"problems":[]}"#;
        let care: Care = serde_json::from_str(told).unwrap();
        assert!(care.enabled && care.quiet);
        assert!(care.paused_at("2026-12-23T11:59:59Z".parse().unwrap()));
        assert!(!care.paused_at("2026-12-23T12:00:00Z".parse().unwrap()));
        assert!(!Care::default().is_paused());
    }
}
