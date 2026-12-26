//! Commands for the installed programs. The window sends a key back, never a
//! command; `odysync_backends::programs` reads what to start.

use odysync_backends::programs::{self, InstalledDetails, Uninstalled};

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

/// Start a program's own uninstaller and answer once it is done.
#[tauri::command]
pub async fn uninstall_program(key: String) -> Result<Uninstalled, String> {
    blocking(move || programs::uninstall_program(&key)).await
}
