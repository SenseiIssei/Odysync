//! Commands for taking an update back, see [`odysync_auto::undo`].

use jiff::Timestamp;
use odysync_auto::undo::Undo;
use odysync_core::kept_versions::{DAYS, KeptVersion, LIMIT_BYTES};
use odysync_core::{ApplyLock, Said, UpdateHistory};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::open_programs::{busy, picked};
use crate::state::AppState;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Outlook {
    id: String,
    can: bool,
    why: Option<Said>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Kept {
    id: String,
    name: String,
    from: String,
    to: String,
    kept_at: Timestamp,
    until: Timestamp,
    bytes: u64,
    can: bool,
    why: Option<Said>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct KeptList {
    entries: Vec<Kept>,
    bytes: u64,
    limit_bytes: u64,
    days: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TakenBack {
    id: String,
    name: String,
    /// What was installed, and what is now.
    from: String,
    to: String,
}

fn said(e: odysync_core::Error) -> Said {
    e.said()
}

fn nothing_kept() -> Said {
    Said::new("undo.nothingKept", "The old version is no longer kept.")
}

fn as_list(kept: Vec<(KeptVersion, Option<Said>)>) -> KeptList {
    let entries: Vec<Kept> = kept
        .into_iter()
        .map(|(v, why)| Kept {
            until: v.until(),
            id: v.id,
            name: v.name,
            from: v.from,
            to: v.to,
            kept_at: v.kept_at,
            bytes: v.bytes,
            can: why.is_none(),
            why,
        })
        .collect();
    KeptList {
        bytes: entries.iter().map(|e| e.bytes).sum(),
        entries,
        limit_bytes: LIMIT_BYTES,
        days: DAYS,
    }
}

/// Reads folders and the registry, so it is kept away from the window.
async fn in_background<T: Send + 'static>(
    work: impl FnOnce(&Undo) -> T + Send + 'static,
) -> Result<T, Said> {
    let undo = Undo::here().ok_or_else(nothing_kept)?;
    tokio::task::spawn_blocking(move || work(&undo))
        .await
        .map_err(|e| said(odysync_core::Error::Io(std::io::Error::other(e))))
}

/// Which of these updates could be taken back afterwards.
#[tauri::command]
pub async fn undo_outlook(app: AppHandle, ids: Vec<String>) -> Result<Vec<Outlook>, Said> {
    let candidates = ids.iter().filter_map(|id| picked(&app, id).ok()).collect();
    let undo = Undo::here().ok_or_else(nothing_kept)?;
    let outlook = undo.outlook(candidates).await;
    Ok(outlook
        .into_iter()
        .map(|(id, why)| Outlook {
            id: id.to_string(),
            can: why.is_none(),
            why,
        })
        .collect())
}

#[tauri::command]
pub async fn kept_versions() -> Result<KeptList, Said> {
    in_background(|undo| {
        // Not while somebody installs; what is too old is not listed anyway.
        if let Ok(_lock) = ApplyLock::acquire() {
            undo.kept().tidy(0);
        }
        as_list(undo.list())
    })
    .await
}

#[tauri::command]
pub async fn forget_kept_version(id: String) -> Result<KeptList, Said> {
    in_background(move |undo| {
        let _lock = ApplyLock::acquire().map_err(said)?;
        undo.kept().forget(&id);
        Ok(as_list(undo.list()))
    })
    .await?
}

#[tauri::command]
pub async fn undo_update(app: AppHandle, id: String) -> Result<TakenBack, Said> {
    let state = app.state::<AppState>();
    let _claim = state.claim_apply().map_err(busy)?;
    let _lock = ApplyLock::acquire().map_err(said)?;
    let update = {
        let id = id.clone();
        in_background(move |undo| undo.kept().find(&id)).await?
    };
    let update = update.ok_or_else(nothing_kept)?;

    // Before anything is changed: taken back but not held, the update would be
    // installed again the next night.
    let before = state.config();
    let mut config = before.clone();
    config.policy.take_back(&id, &update.to);
    state.save_config(config).map_err(said)?;
    let done = {
        let id = id.clone();
        in_background(move |undo| undo.take_back(&id)).await
    };
    let done = match done.and_then(|d| d.map_err(said)) {
        Ok(done) => done,
        Err(why) => {
            // As it was, whatever was changed in the settings meanwhile.
            let mut config = state.config();
            config.policy.taken_back = before.policy.taken_back;
            if let Err(e) = state.save_config(config) {
                tracing::warn!(error = %e, "a version stays held that was not taken back");
            }
            return Err(why);
        }
    };

    let mut history = UpdateHistory::load();
    history.mark_taken_back(&id, &done.to);
    if let Err(e) = history.save() {
        tracing::warn!(error = %e, "failed to save update history");
    }
    state.forget_scans();
    let _ = app.emit("apply-finished", ());
    Ok(TakenBack {
        id,
        name: done.name,
        from: done.to,
        to: done.from,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use odysync_core::kept_versions::Entry;
    use odysync_core::model::{BackendKind, PackageId};
    use serde_json::json;

    /// The window reads these names.
    #[test]
    fn the_window_gets_the_fields_it_was_promised() {
        let id = PackageId::new(BackendKind::Direct, "user:joplin");
        let mut kept = KeptVersion::new(&id, "Joplin", "3.1.0", "x".into(), Entry::default());
        kept.to = "3.2.0".into();
        kept.kept_at = "2026-12-28T10:00:00Z".parse().unwrap();
        kept.bytes = 5;
        assert_eq!(
            serde_json::to_value(as_list(vec![(kept, None)])).unwrap(),
            json!({
                "entries": [{
                    "id": "direct:user:joplin", "name": "Joplin", "from": "3.1.0", "to": "3.2.0",
                    "kept_at": "2026-12-28T10:00:00Z", "until": "2027-01-04T10:00:00Z",
                    "bytes": 5, "can": true, "why": null,
                }],
                "bytes": 5, "limit_bytes": 2_147_483_648_u64, "days": 7,
            })
        );
        let outlook = Outlook {
            id: "a".into(),
            can: false,
            why: Some(nothing_kept()),
        };
        assert_eq!(
            serde_json::to_value(outlook).unwrap(),
            json!({ "id": "a", "can": false, "why": nothing_kept() })
        );
        let done = TakenBack {
            id: "a".into(),
            name: "A".into(),
            from: "2".into(),
            to: "1".into(),
        };
        assert_eq!(
            serde_json::to_value(done).unwrap(),
            json!({ "id": "a", "name": "A", "from": "2", "to": "1" })
        );
    }
}
