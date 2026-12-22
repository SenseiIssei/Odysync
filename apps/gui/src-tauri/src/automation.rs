//! Automatic care: its scheduled task, seen from the app.

use std::path::{Path, PathBuf};

use odysync_auto::store::{Frequency, Store};
use odysync_auto::task;
use odysync_core::config::Config;
use odysync_core::error::Result;

fn store() -> Result<Store> {
    let file = Config::default_path()?;
    Ok(Store::at(file.parent().unwrap_or(&file)))
}

/// Bring the tasks of an older version up to date, once per start and beside
/// everything else.
pub fn move_old_tasks() {
    tauri::async_runtime::spawn_blocking(|| {
        if let Err(e) = store().and_then(|store| task::move_old_tasks(&store)) {
            tracing::warn!(error = %e, "old scheduled tasks could not be looked at");
        }
    });
}

/// Whether this is the task of automatic care, and its program is installed
/// next to the command line.
pub fn takes(task_name: &str, cli: &Path) -> bool {
    task_name.eq_ignore_ascii_case(task::CARE_TASK) && cli.with_file_name(task::PROGRAM).is_file()
}

/// Switch automatic care on, or change when it runs.
pub async fn turn_on(cli: PathBuf, weekly: bool, time: String) -> std::result::Result<(), String> {
    let frequency = if weekly {
        Frequency::Weekly
    } else {
        Frequency::Daily
    };
    tauri::async_runtime::spawn_blocking(move || {
        let dir = cli.parent().unwrap_or(Path::new(""));
        task::turn_on(&store()?, dir, frequency, &time)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_automatic_care_uses_the_program_without_a_window_and_only_if_it_is_there() {
        let dir = std::env::temp_dir().join(format!("odysync-takes-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let cli = dir.join("odysync.exe");
        assert!(!takes("OdysyncCare", &cli));
        std::fs::write(dir.join(task::PROGRAM), "").unwrap();
        assert!(takes("OdysyncCare", &cli));
        assert!(!takes("Odysync", &cli));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
