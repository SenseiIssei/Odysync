//! Commands for "which program uses this file?". See
//! [`odysync_auto::blocking`] for what is never done.
//!
//! What a search found is kept here, and the window only sends back the
//! numbers the user picked.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use odysync_auto::blocking::{self, Closing, Found, Limits, Search};
use odysync_auto::helper::call::Cancel;
use odysync_core::Said;
use serde::Serialize;
use tauri::{State, WebviewWindow};

#[derive(Default)]
pub struct Blocking {
    last: Mutex<Option<Search>>,
    /// Stops the search that is going on.
    stop: Mutex<Arc<AtomicBool>>,
    /// Stops the closing that is going on.
    closing: Mutex<Option<Arc<Cancel>>>,
}

#[derive(Debug, Serialize)]
pub struct Closed {
    results: Vec<Closing>,
    /// Who uses it now. `None` if that can no longer be said.
    now: Option<Found>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn failed(e: impl std::error::Error + Send + Sync + 'static) -> Said {
    odysync_core::Error::from(std::io::Error::other(e)).said()
}

impl Blocking {
    async fn find(&self, path: PathBuf) -> Result<Found, Said> {
        let mine = Arc::new(AtomicBool::new(false));
        let old = std::mem::replace(&mut *lock(&self.stop), Arc::clone(&mine));
        old.store(true, Ordering::Relaxed);
        *lock(&self.last) = None;

        let stop = Arc::clone(&mine);
        let search = tauri::async_runtime::spawn_blocking(move || {
            blocking::find(&path, Limits::default(), &stop)
        })
        .await
        .map_err(failed)?
        .map_err(|e| e.said())?;
        let found = search.found.clone();
        // Unless a later search has started.
        if Arc::ptr_eq(&lock(&self.stop), &mine) {
            *lock(&self.last) = Some(search);
        }
        Ok(found)
    }
}

/// Windows' own dialog. `None` if it was closed.
#[tauri::command]
pub async fn blocking_pick(window: WebviewWindow, folder: bool) -> Result<Option<PathBuf>, Said> {
    #[cfg(windows)]
    let owner = window.hwnd().map_or(0, |w| w.0 as isize);
    #[cfg(not(windows))]
    let owner = {
        let _ = window;
        0
    };
    tauri::async_runtime::spawn_blocking(move || blocking::pick(folder, owner))
        .await
        .map_err(failed)?
        .map_err(|e| e.said())
}

#[tauri::command]
pub async fn blocking_find(state: State<'_, Blocking>, path: PathBuf) -> Result<Found, Said> {
    state.find(path).await
}

#[tauri::command]
pub async fn blocking_close(state: State<'_, Blocking>, numbers: Vec<u32>) -> Result<Closed, Said> {
    // Taken, so nothing is asked twice.
    let search = lock(&state.last).take();
    let search = search.ok_or_else(|| blocking::outdated().said())?;
    let path = search.found.path.clone();
    let cancel = Arc::new(Cancel::default());
    *lock(&state.closing) = Some(Arc::clone(&cancel));
    let results = search.close(&numbers, &cancel).await;
    *lock(&state.closing) = None;
    let now = state.find(path).await.ok();
    Ok(Closed { results, now })
}

#[tauri::command]
pub fn blocking_cancel(state: State<'_, Blocking>) {
    lock(&state.stop).store(true, Ordering::Relaxed);
    if let Some(cancel) = &*lock(&state.closing) {
        cancel.press();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use odysync_auto::blocking::{Blocker, Kind};
    use serde_json::json;

    /// The window reads these names.
    #[test]
    fn the_window_gets_the_fields_it_was_promised() {
        let why = Said::new("blocked.service", "no");
        let closed = Closed {
            results: vec![Closing {
                number: 0,
                name: "A".into(),
                closed: true,
                why: None,
            }],
            now: Some(Found {
                path: "f".into(),
                folder: true,
                checked: 2,
                unchecked: 1,
                complete: false,
                programs: vec![Blocker {
                    number: 0,
                    name: "B".into(),
                    exe: None,
                    kind: Kind::Service,
                    processes: 1,
                    files: vec!["f".into()],
                    file_count: 1,
                    can_close: false,
                    why: Some(why.clone()),
                }],
            }),
        };
        assert_eq!(
            serde_json::to_value(closed).unwrap(),
            json!({
                "results": [{ "number": 0, "name": "A", "closed": true, "why": null }],
                "now": {
                    "path": "f", "folder": true, "checked": 2, "unchecked": 1,
                    "complete": false,
                    "programs": [{
                        "number": 0, "name": "B", "exe": null, "kind": "service",
                        "processes": 1, "files": ["f"], "file_count": 1,
                        "can_close": false, "why": why,
                    }],
                },
            })
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_new_search_takes_the_place_of_the_last() {
        let dir = std::env::temp_dir().join(format!("odysync-blocking-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let state = Blocking::default();
        let find = |path: PathBuf| tauri::async_runtime::block_on(state.find(path));
        assert!(find(dir.clone()).unwrap().complete);
        assert!(lock(&state.last).is_some());
        assert_eq!(find(dir.join("none")).unwrap_err().id, "blocked.notFound");
        assert!(lock(&state.last).is_none());
        std::fs::remove_dir(&dir).unwrap();
    }
}
