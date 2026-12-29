//! Commands for large and duplicate files, and for what uninstalled programs
//! left behind.
//!
//! What a search found is kept here, and the window only ever sends back the
//! numbers the user ticked. `odysync_backends::files` and `orphans` decide what
//! may go.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use odysync_backends::files::folders::{self, FolderPlace, FolderReport};
use odysync_backends::files::installers::{self, InstallerReport};
use odysync_backends::files::{self, DuplicateReport, Found, LargeFileReport, Moved, Until};
use odysync_backends::full_drives::{self, FullDrive};
use odysync_backends::orphans::{self, Orphans, Removed};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};

/// Reading everything that looks alike takes its time on a hard disk.
const DUPLICATE_BUDGET: Duration = Duration::from_secs(30 * 60);
const FOLDER_BUDGET: Duration = Duration::from_secs(30 * 60);
const LARGE_BUDGET: Duration = Duration::from_secs(120);
const INSTALLER_BUDGET: Duration = Duration::from_secs(30);

/// What the last search of one kind found, and how to stop its work.
#[derive(Default)]
struct Finds {
    found: Mutex<Found>,
    stop: Mutex<Arc<AtomicBool>>,
}

#[derive(Default)]
pub struct FileFinds {
    large: Arc<Finds>,
    duplicates: Arc<Finds>,
    installers: Arc<Finds>,
    orphans: Arc<Mutex<orphans::Found>>,
    /// Only for stopping: nothing can be picked there.
    folders: Arc<Finds>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Finds {
    /// Start something new, which ends what is still going on.
    fn begin(&self) -> Arc<AtomicBool> {
        let new = Arc::new(AtomicBool::new(false));
        let old = std::mem::replace(&mut *lock(&self.stop), Arc::clone(&new));
        old.store(true, Ordering::Relaxed);
        new
    }

    fn cancel(&self) {
        lock(&self.stop).store(true, Ordering::Relaxed);
    }

    /// Keep what a search found, unless a later one has started.
    fn keep(&self, of: &Arc<AtomicBool>, found: Found) {
        let mut kept = lock(&self.found);
        if Arc::ptr_eq(&lock(&self.stop), of) {
            *kept = found;
        }
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileList {
    Large,
    Duplicates,
    Installers,
}

impl FileFinds {
    fn of(&self, list: FileList) -> Arc<Finds> {
        Arc::clone(match list {
            FileList::Large => &self.large,
            FileList::Duplicates => &self.duplicates,
            FileList::Installers => &self.installers,
        })
    }
}

/// How far the search for duplicates has read.
#[derive(Clone, Copy, Serialize)]
struct Progress {
    done: u64,
    total: u64,
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn large_files(
    finds: State<'_, FileFinds>,
    limit: usize,
    min_mb: u64,
) -> Result<LargeFileReport, String> {
    let finds = finds.of(FileList::Large);
    blocking(move || {
        let Some(home) = files::home() else {
            return LargeFileReport::default();
        };
        let mine = finds.begin();
        let min_bytes = min_mb.saturating_mul(1024 * 1024);
        let (report, found) =
            files::find_large(&home, limit.clamp(1, 500), min_bytes, LARGE_BUDGET);
        finds.keep(&mine, found);
        report
    })
    .await
}

#[tauri::command]
pub async fn duplicate_files(
    app: AppHandle,
    finds: State<'_, FileFinds>,
) -> Result<DuplicateReport, String> {
    let finds = finds.of(FileList::Duplicates);
    blocking(move || {
        let Some(home) = files::home() else {
            return DuplicateReport::default();
        };
        let mine = finds.begin();
        let until = Until::stopped(&mine).or_after(DUPLICATE_BUDGET);
        let mut tell = |done, total| {
            let _ = app.emit("duplicates-progress", Progress { done, total });
        };
        let (report, found) =
            files::find_duplicates(&home, files::smallest_duplicate(), until, &mut tell);
        finds.keep(&mine, found);
        report
    })
    .await
}

/// Old installers in the download folder. Only looks.
#[tauri::command]
pub async fn old_installers(finds: State<'_, FileFinds>) -> Result<InstallerReport, String> {
    let finds = finds.of(FileList::Installers);
    blocking(move || {
        let mine = finds.begin();
        let until = Until::stopped(&mine).or_after(INSTALLER_BUDGET);
        let (report, found) = installers::find_installers(installers::downloads(), until);
        finds.keep(&mine, found);
        report
    })
    .await
}

/// Drives that are almost full. Asked once, when the overview opens.
#[tauri::command]
pub async fn full_drives() -> Result<Vec<FullDrive>, String> {
    blocking(full_drives::check).await
}

/// Stop the search or the move that is going on for a list.
#[tauri::command]
pub async fn stop_files(finds: State<'_, FileFinds>, list: FileList) -> Result<(), String> {
    finds.of(list).cancel();
    Ok(())
}

/// Move the files the user ticked to the Recycle Bin, by the numbers the last
/// search gave them.
#[tauri::command]
pub async fn trash_files(
    finds: State<'_, FileFinds>,
    list: FileList,
    ids: Vec<u32>,
) -> Result<Vec<Moved>, String> {
    let finds = finds.of(list);
    blocking(move || {
        let mine = finds.begin();
        lock(&finds.found).move_to_trash(&ids, &mine)
    })
    .await
}

/// Where counting folders can begin.
#[tauri::command]
pub async fn folder_places() -> Result<Vec<FolderPlace>, String> {
    blocking(folders::places).await
}

/// How far counting folders has come. How much there is, nobody knows before.
#[derive(Clone, Copy, Serialize)]
struct Counted {
    files: u64,
    bytes: u64,
}

/// Which folders take up the space. Only looks.
#[tauri::command]
pub async fn folder_sizes(
    app: AppHandle,
    finds: State<'_, FileFinds>,
    path: std::path::PathBuf,
) -> Result<FolderReport, String> {
    let finds = Arc::clone(&finds.folders);
    blocking(move || {
        let mine = finds.begin();
        let until = Until::stopped(&mine).or_after(FOLDER_BUDGET);
        folders::sizes(&path, until, &|files, bytes| {
            let _ = app.emit("folders-progress", Counted { files, bytes });
        })
    })
    .await
}

#[tauri::command]
pub async fn stop_folder_sizes(finds: State<'_, FileFinds>) -> Result<(), String> {
    finds.folders.cancel();
    Ok(())
}

/// Broken shortcuts, and entries of programs that are gone. Only looks.
#[tauri::command]
pub async fn find_orphans(finds: State<'_, FileFinds>) -> Result<Orphans, String> {
    let kept = Arc::clone(&finds.orphans);
    blocking(move || {
        let (orphans, found) = orphans::find();
        *lock(&kept) = found;
        orphans
    })
    .await
}

/// Remove the ones the user ticked. Each can be undone with `undo_change`.
#[tauri::command]
pub async fn remove_orphans(
    finds: State<'_, FileFinds>,
    ids: Vec<u32>,
) -> Result<Vec<Removed>, String> {
    let kept = Arc::clone(&finds.orphans);
    blocking(move || lock(&kept).remove(&ids)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_later_search_ends_the_earlier_one() {
        let finds = Finds::default();
        let first = finds.begin();
        let second = finds.begin();
        assert!(first.load(Ordering::Relaxed));
        assert!(!second.load(Ordering::Relaxed));
        finds.cancel();
        assert!(second.load(Ordering::Relaxed));
    }

    #[test]
    fn an_overtaken_search_does_not_replace_what_was_found() {
        let sources = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let search = || files::find_large(&sources, 5, 1, LARGE_BUDGET);
        let finds = Finds::default();
        let first = finds.begin();
        let second = finds.begin();
        let (_, found) = search();
        finds.keep(&second, found);
        let kept = format!("{:?}", lock(&finds.found));
        let (_, late) = search();
        finds.keep(&first, late);
        assert_eq!(format!("{:?}", lock(&finds.found)), kept);
    }
}
