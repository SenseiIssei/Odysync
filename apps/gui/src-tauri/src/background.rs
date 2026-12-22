//! Looking for updates while the app sits in the tray.
//!
//! The interval in Settings was saved and shown, and nothing ever looked at
//! it. This is what does. With a window open it asks the page to scan again;
//! without one the app scans by itself. Either way there is a notification
//! when something was found.
//!
//! While automatic care is on there is nothing to do here: its own program
//! looks for updates, and this sleeps until somebody changes a setting.

use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager};

use crate::care_state;
use crate::state::AppState;

/// The longest sleep. Until a scan is due there is nothing to do, but a
/// computer that was asleep does not count that time towards a longer one.
const LONGEST_SLEEP: Duration = Duration::from_secs(15 * 60);

/// How long to wait when a scan is due but the computer runs on battery or is
/// installing something.
const NOT_NOW: Duration = Duration::from_secs(5 * 60);

pub fn start(app: AppHandle) {
    tauri::async_runtime::spawn(async {
        if let Err(e) = odysync_backends::startup_items::measure_this_sign_in().await {
            tracing::warn!(error = %e, "startup programs could not be measured");
        }
    });
    tauri::async_runtime::spawn(async move {
        // The window scans when it opens; the first round starts from there.
        let mut last = Instant::now();
        let mut changes = app.state::<AppState>().config_changes();
        let mut care = care_state::changes(&app);
        loop {
            let state = app.state::<AppState>();
            let automatic = care.borrow_and_update().enabled;
            let interval = interval(state.config().scan_interval_hours, automatic);
            tokio::select! {
                () = sleep(pause(last.elapsed(), interval)) => {}
                Ok(()) = changes.changed() => continue,
                Ok(()) = care.changed() => continue,
            }
            let due = is_due(
                last.elapsed(),
                interval,
                state.is_applying(),
                odysync_core::platform::power_source().allows_background_work(),
            );
            if !due {
                continue;
            }
            last = Instant::now();
            state.mark_background_scan();
            if crate::window::main(&app).is_some() {
                let _ = app.emit("background-scan", ());
            } else if let Err(e) = crate::scanning::run(&app, &state, true).await {
                tracing::warn!(error = %e, "background scan failed");
            }
        }
    });
}

/// The interval that counts: with automatic care there is none.
fn interval(chosen_hours: u32, automatic: bool) -> u32 {
    if automatic { 0 } else { chosen_hours }
}

async fn sleep(pause: Option<Duration>) {
    match pause {
        Some(pause) => tokio::time::sleep(pause).await,
        None => std::future::pending().await,
    }
}

/// How long to sleep before looking again whether a scan is due. `None` when
/// only a changed setting makes a difference.
fn pause(since: Duration, interval_hours: u32) -> Option<Duration> {
    if interval_hours == 0 {
        return None;
    }
    let interval = Duration::from_secs(u64::from(interval_hours) * 3600);
    Some(match interval.saturating_sub(since) {
        Duration::ZERO => NOT_NOW,
        left => left.min(LONGEST_SLEEP),
    })
}

/// Whether a background scan should start now. An interval of 0 means the user
/// wants to start scans themselves.
fn is_due(since: Duration, interval_hours: u32, applying: bool, on_mains: bool) -> bool {
    interval_hours > 0
        && since >= Duration::from_secs(u64::from(interval_hours) * 3600)
        && !applying
        && on_mains
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: Duration = Duration::from_secs(3600);

    #[test]
    fn a_scan_is_due_after_the_interval_and_not_before() {
        assert!(is_due(6 * HOUR, 6, false, true));
        assert!(!is_due(5 * HOUR, 6, false, true));
    }

    #[test]
    fn it_sleeps_until_there_is_something_to_do() {
        assert_eq!(pause(Duration::ZERO, 6), Some(LONGEST_SLEEP));
        assert_eq!(pause(6 * HOUR - NOT_NOW, 6), Some(NOT_NOW));
        // Due, but it could not start: not a busy loop.
        assert_eq!(pause(7 * HOUR, 6), Some(NOT_NOW));
    }

    #[test]
    fn with_automatic_care_it_does_not_wake_up_at_all() {
        let hours = interval(6, true);
        assert_eq!(pause(1000 * HOUR, hours), None);
        assert!(!is_due(1000 * HOUR, hours, false, true));
        assert_eq!(interval(6, false), 6);
    }

    #[test]
    fn manual_only_means_never() {
        assert!(!is_due(1000 * HOUR, 0, false, true));
    }

    #[test]
    fn not_while_installing_and_not_on_battery() {
        assert!(!is_due(6 * HOUR, 6, true, true));
        assert!(!is_due(6 * HOUR, 6, false, false));
    }
}
