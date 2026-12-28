//! Commands for updates whose program is open: close it, or wait until it is
//! closed. See [`odysync_auto::open_programs`] for what is never done.
//!
//! The window only sends back the id of an update. Which one is meant, and in
//! which version, is what a scan found and the user picked before.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use odysync_auto::open_programs::{self as programs, Options, Program};
use odysync_core::model::UpdateCandidate;
use odysync_core::report::RunReport;
use odysync_core::{ApplyLock, Said};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::commands::{self, ApplyResultDto};
use crate::state::AppState;

#[derive(Debug, Clone, Serialize)]
pub struct OpenProgram {
    id: String,
    name: String,
    running: bool,
    can_close: bool,
    can_wait: bool,
    restarts: bool,
    why: Option<Said>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WaitingUpdate {
    id: String,
    name: String,
    from: String,
    to: String,
    since: jiff::Timestamp,
}

#[derive(Debug, Clone, Serialize)]
pub struct OpenProgramResult {
    id: String,
    name: String,
    /// One of `updated`, `failed`, `skipped`, `stays_open`.
    outcome: &'static str,
    said: Option<Said>,
    reboot_required: bool,
    restarted: bool,
}

impl OpenProgramResult {
    fn not_done(candidate: &UpdateCandidate, outcome: &'static str, said: Said) -> Self {
        Self {
            id: candidate.id.to_string(),
            name: candidate.name.clone(),
            outcome,
            said: Some(said),
            reboot_required: false,
            restarted: false,
        }
    }

    fn of(candidate: &UpdateCandidate, done: ApplyResultDto) -> Self {
        let reboot_required = done.reboot_required;
        let entry = done.entries.into_iter().next();
        let outcome = match entry.as_ref().map(|e| e.status.as_str()) {
            Some("updated") => "updated",
            Some("skipped") => "skipped",
            _ => "failed",
        };
        Self {
            id: candidate.id.to_string(),
            name: candidate.name.clone(),
            outcome,
            said: entry.and_then(|e| e.said),
            reboot_required,
            restarted: false,
        }
    }
}

struct Waiting {
    shown: WaitingUpdate,
    task: tauri::async_runtime::JoinHandle<()>,
}

#[derive(Default)]
pub struct OpenPrograms {
    /// Updates that did not happen because their program was open. An install
    /// forgets what the scan found, so they are kept here.
    refused: Mutex<HashMap<String, UpdateCandidate>>,
    waiting: Mutex<Vec<Waiting>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl OpenPrograms {
    /// Learn from a run what is open, and what is no longer to be done.
    pub fn after_run(&self, app: &AppHandle, candidates: &[UpdateCandidate], report: &RunReport) {
        let mut dropped = false;
        for entry in &report.entries {
            let id = entry.package.to_string();
            match entry.said() {
                None => {
                    lock(&self.refused).remove(&id);
                    dropped |= self.stop(&id);
                }
                Some(said) if said.id == "apply.running" => {
                    if let Some(c) = candidates.iter().find(|c| c.id == entry.package) {
                        lock(&self.refused).insert(id, c.clone());
                    }
                }
                Some(_) => {}
            }
        }
        if dropped {
            self.announce(app);
        }
    }

    fn list(&self) -> Vec<WaitingUpdate> {
        lock(&self.waiting)
            .iter()
            .map(|w| w.shown.clone())
            .collect()
    }

    fn announce(&self, app: &AppHandle) {
        let _ = app.emit("waiting-updates", self.list());
    }

    fn stop(&self, id: &str) -> bool {
        let gone = self.take(id);
        if let Some(waiting) = &gone {
            waiting.task.abort();
        }
        gone.is_some()
    }

    /// Whoever takes it is the one who goes on with it.
    fn take(&self, id: &str) -> Option<Waiting> {
        let mut waiting = lock(&self.waiting);
        let at = waiting.iter().position(|w| w.shown.id == id)?;
        Some(waiting.remove(at))
    }
}

/// The update the user picked. A scan that is newer than the refusal counts.
pub(crate) fn picked(app: &AppHandle, id: &str) -> Result<UpdateCandidate, Said> {
    let cache = app.state::<AppState>().scan_cache();
    cache
        .into_values()
        .flatten()
        .find(|c| c.id.to_string() == id)
        .or_else(|| lock(&app.state::<OpenPrograms>().refused).get(id).cloned())
        .ok_or_else(|| {
            Said::new(
                "openProgram.unknownUpdate",
                "This update is no longer known. Check for updates again.",
            )
        })
}

pub(crate) fn busy<E>(_: E) -> Said {
    Said::new(
        "apply.otherRun",
        "another Odysync is installing updates right now; wait for it to finish",
    )
}

/// What stands against the update now, whatever stood against it when it was
/// picked. Nothing is closed for one that would not be installed.
fn blocked(app: &AppHandle, candidate: &UpdateCandidate) -> Option<Said> {
    let config = commands::config_with_rights(app, &app.state::<AppState>());
    let plan = config.policy.plan(vec![candidate.clone()]);
    plan.first()?.blocked_by.as_ref().map(|r| r.said())
}

async fn install(
    app: &AppHandle,
    candidate: &UpdateCandidate,
    restore_point: bool,
) -> OpenProgramResult {
    let state = app.state::<AppState>();
    let done = commands::install(
        app,
        &state,
        vec![candidate.clone()],
        false,
        restore_point,
        commands::Origin::Usual,
    )
    .await;
    OpenProgramResult::of(candidate, done)
}

#[tauri::command]
pub async fn open_program(app: AppHandle, id: String) -> Result<OpenProgram, Said> {
    let candidate = picked(&app, &id)?;
    let options = match Program::of(&candidate).await {
        Some(program) => program.options().map_err(|e| e.said())?,
        None => Options::NOT_RUNNING,
    };
    Ok(OpenProgram {
        id,
        name: candidate.name,
        running: options.running,
        can_close: options.can_close,
        can_wait: options.can_wait,
        restarts: options.restarts,
        why: options.why,
    })
}

#[tauri::command]
pub async fn close_and_update(
    app: AppHandle,
    id: String,
    restore_point: bool,
) -> Result<OpenProgramResult, Said> {
    let candidate = picked(&app, &id)?;
    let state = app.state::<AppState>();
    let _claim = state.claim_apply().map_err(busy)?;
    let _lock = ApplyLock::acquire().map_err(|e| e.said())?;
    let open = app.state::<OpenPrograms>();
    if open.stop(&id) {
        open.announce(&app);
    }
    if let Some(why) = blocked(&app, &candidate) {
        return Ok(OpenProgramResult::not_done(&candidate, "skipped", why));
    }
    let phase = |phase: &str| {
        let _ = app.emit(
            "open-program-phase",
            serde_json::json!({ "id": id, "phase": phase }),
        );
    };

    #[cfg(windows)]
    let closed = match Program::of(&candidate).await {
        None => None,
        Some(program) => {
            phase("closing");
            match program.close(state.apply_cancel()).await {
                Ok(closed) => closed,
                Err(e) => {
                    return Ok(OpenProgramResult::not_done(
                        &candidate,
                        "stays_open",
                        e.said(),
                    ));
                }
            }
        }
    };
    phase("updating");
    let result = install(&app, &candidate, restore_point).await;
    // Also when the update failed: it was open before.
    #[cfg(windows)]
    let result = {
        let mut result = result;
        if let Some(closed) = closed {
            phase("restarting");
            result.restarted = closed.restart().await;
        }
        result
    };
    Ok(result)
}

#[tauri::command]
pub async fn wait_and_update(
    app: AppHandle,
    id: String,
    restore_point: bool,
) -> Result<Vec<WaitingUpdate>, Said> {
    let candidate = picked(&app, &id)?;
    if let Some(why) = blocked(&app, &candidate) {
        return Err(why);
    }
    let program = Program::of(&candidate)
        .await
        .ok_or_else(|| programs::cannot_wait(&candidate.name).said())?;
    let options = program.options().map_err(|e| e.said())?;
    if cfg!(not(windows)) || (options.running && !options.can_wait) {
        return Err(programs::cannot_wait(&candidate.name).said());
    }

    let open = app.state::<OpenPrograms>();
    {
        let mut waiting = lock(&open.waiting);
        if !waiting.iter().any(|w| w.shown.id == id) {
            let shown = WaitingUpdate {
                id,
                name: candidate.name.clone(),
                from: candidate.installed.raw().to_string(),
                to: candidate.available.raw().to_string(),
                since: jiff::Timestamp::now(),
            };
            // It cannot get at the list before this lets go of it.
            let task = tauri::async_runtime::spawn(wait_for(
                app.clone(),
                program,
                candidate,
                restore_point,
            ));
            waiting.push(Waiting { shown, task });
        }
    }
    open.announce(&app);
    Ok(open.list())
}

#[tauri::command]
pub fn waiting_updates(open: State<'_, OpenPrograms>) -> Vec<WaitingUpdate> {
    open.list()
}

#[tauri::command]
pub fn stop_waiting(
    app: AppHandle,
    id: String,
    open: State<'_, OpenPrograms>,
) -> Vec<WaitingUpdate> {
    if open.stop(&id) {
        open.announce(&app);
    }
    open.list()
}

#[cfg(not(windows))]
async fn wait_for(_: AppHandle, _: Program, _: UpdateCandidate, _: bool) {}

#[cfg(windows)]
async fn wait_for(
    app: AppHandle,
    program: Program,
    candidate: UpdateCandidate,
    restore_point: bool,
) {
    let state = app.state::<AppState>();
    let id = candidate.id.to_string();
    let (claim, heard) = loop {
        let heard = program.closed_by_user().await;
        // An install that is going on comes first.
        state.apply_ended().await;
        let Ok(claim) = state.claim_apply() else {
            continue;
        };
        // Opened again in the meantime: from the start.
        if heard.is_ok() && program.is_running().unwrap_or(false) {
            continue;
        }
        break (claim, heard);
    };
    // Off the list from here on, unless somebody else took it off just now.
    // Taken by this very task, so nobody can stop it half-way any more.
    let open = app.state::<OpenPrograms>();
    if open.take(&id).is_none() {
        return;
    }
    open.announce(&app);

    let not_done = |outcome, said| OpenProgramResult::not_done(&candidate, outcome, said);
    let result = if let Err(e) = heard {
        not_done("stays_open", e.said())
    } else if programs::is_shutting_down() {
        not_done("skipped", programs::shutting_down(&candidate.name).said())
    } else {
        match ApplyLock::acquire() {
            Err(e) => not_done("failed", e.said()),
            // It asks the rules again, and the publisher.
            Ok(_lock) => install(&app, &candidate, restore_point).await,
        }
    };
    drop(claim);
    tracing::info!(package = %id, outcome = result.outcome, "a waiting update is done with");
    let _ = app.emit("waiting-update-done", result);
}

#[cfg(test)]
mod tests {
    use super::*;
    use odysync_core::model::{BackendKind, PackageId};
    use odysync_core::version::Version;
    use serde_json::json;

    fn candidate() -> UpdateCandidate {
        UpdateCandidate {
            id: PackageId::new(BackendKind::Direct, "machine:git"),
            name: "Git".into(),
            installed: Version::parse("1.0"),
            available: Version::parse("1.1"),
            size_bytes: None,
            expected_sha256: None,
        }
    }

    /// The window reads these names.
    #[test]
    fn the_window_gets_the_fields_it_was_promised() {
        let why = Said::new("openProgram.noWindow", "no");
        let program = OpenProgram {
            id: "direct:machine:git".into(),
            name: "Git".into(),
            running: true,
            can_close: false,
            can_wait: true,
            restarts: false,
            why: None,
        };
        assert_eq!(
            serde_json::to_value(program).unwrap(),
            json!({
                "id": "direct:machine:git", "name": "Git", "running": true,
                "can_close": false, "can_wait": true, "restarts": false, "why": null,
            })
        );
        let result = OpenProgramResult::not_done(&candidate(), "stays_open", why.clone());
        assert_eq!(
            serde_json::to_value(result).unwrap(),
            json!({
                "id": "direct:machine:git", "name": "Git", "outcome": "stays_open",
                "said": why, "reboot_required": false, "restarted": false,
            })
        );
        let waiting = WaitingUpdate {
            id: "direct:machine:git".into(),
            name: "Git".into(),
            from: "1.0".into(),
            to: "1.1".into(),
            since: "2026-12-24T10:00:00Z".parse().unwrap(),
        };
        assert_eq!(
            serde_json::to_value(waiting).unwrap(),
            json!({
                "id": "direct:machine:git", "name": "Git", "from": "1.0", "to": "1.1",
                "since": "2026-12-24T10:00:00Z",
            })
        );
    }

    #[test]
    fn only_one_goes_on_with_a_waiting_update() {
        let open = OpenPrograms::default();
        let shown = WaitingUpdate {
            id: "a".into(),
            name: "A".into(),
            from: "1".into(),
            to: "2".into(),
            since: jiff::Timestamp::now(),
        };
        let task = tauri::async_runtime::spawn(std::future::pending());
        lock(&open.waiting).push(Waiting { shown, task });
        assert_eq!(open.list().len(), 1);
        assert!(!open.stop("b"));
        assert!(open.stop("a"));
        assert!(open.take("a").is_none());
    }
}
