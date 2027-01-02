//! Commands for the installed programs. The window sends a key back, never a
//! command; `odysync_backends::programs` reads what to start.

use std::sync::{Arc, Mutex, PoisonError};

use odysync_backends::files::Moved;
use odysync_backends::programs::leftovers::{self, LeftoverReport, Leftovers};
use odysync_backends::programs::{self, InstalledDetails, Outcome, Uninstalled};
use odysync_backends::windows_apps::{self, WindowsApp};
use odysync_core::Said;
use tauri::State;

/// The programs removed since the start, for what they left behind.
#[derive(Default)]
pub struct Removed(Arc<Mutex<Leftovers>>);

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| e.to_string())
}

/// The programs Windows lists. Only looks.
#[tauri::command]
pub async fn installed_details() -> Result<Vec<InstalledDetails>, String> {
    blocking(programs::installed_details).await
}

/// Open the publisher's page of one program. The window names the program, not
/// the address.
#[tauri::command]
pub async fn open_installed_page(key: String) -> Result<(), Said> {
    let page = tauri::async_runtime::spawn_blocking(move || programs::page_of(&key)).await;
    let Some(page) = page.ok().flatten() else {
        return Err(Said::new(
            "programs.page.unknown",
            "This program is no longer there, or it names no page. Read the list again.",
        ));
    };
    crate::tools::browse(&page).map_err(|e| {
        let en = "The page could not be opened: {detail}";
        Said::new("hardware.page.failed", en).with("detail", e.to_string())
    })
}

/// Start a program's own uninstaller and answer once it is done.
#[tauri::command]
pub async fn uninstall_program(
    removed: State<'_, Removed>,
    key: String,
) -> Result<Uninstalled, String> {
    let removed = Arc::clone(&removed.0);
    blocking(move || {
        // Afterwards the entry is gone.
        let program = leftovers::remember(&key);
        let result = programs::uninstall_program(&key);
        let has_run = matches!(result.outcome, Outcome::Gone | Outcome::StillThere);
        if let Some(program) = program.filter(|_| has_run) {
            lock(&removed).was_removed(program);
        }
        result
    })
    .await
}

fn lock(removed: &Mutex<Leftovers>) -> std::sync::MutexGuard<'_, Leftovers> {
    removed.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The apps from the Microsoft Store and others of their kind.
#[tauri::command]
pub async fn windows_apps() -> Result<Vec<WindowsApp>, Said> {
    tauri::async_runtime::spawn_blocking(windows_apps::list)
        .await
        .map_err(|e| odysync_core::Error::Io(std::io::Error::other(e)).said())?
}

/// Remove one for this user. The window has asked before.
#[tauri::command]
pub async fn remove_windows_app(key: String) -> Result<Uninstalled, String> {
    blocking(move || windows_apps::remove(&key)).await
}

/// Folders left behind by a program that was just removed. Only looks.
#[tauri::command]
pub async fn find_leftovers(
    removed: State<'_, Removed>,
    key: String,
) -> Result<LeftoverReport, String> {
    let removed = Arc::clone(&removed.0);
    blocking(move || lock(&removed).find(&key)).await
}

/// Move the ones the user ticked to the Recycle Bin.
#[tauri::command]
pub async fn trash_leftovers(
    removed: State<'_, Removed>,
    ids: Vec<u32>,
) -> Result<Vec<Moved>, String> {
    let removed = Arc::clone(&removed.0);
    blocking(move || lock(&removed).move_to_trash(&ids)).await
}
