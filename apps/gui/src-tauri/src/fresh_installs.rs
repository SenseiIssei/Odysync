//! Programs that are not on this computer yet, and the list to take along to
//! another one. The window names programs by the ids of the catalog. It never
//! hands over an address or a path; files are opened and saved by the window.

use odysync_backends::direct::fresh::{self, FreshBackend, InstallChoice, InstallPlan};
use odysync_core::program_list::{self, Wanted};
use odysync_core::{ApplyOutcome, Said};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use crate::commands::{self, ApplyEntryDto, ApplyResultDto, Origin};
use crate::state::AppState;

#[derive(Serialize)]
pub struct ProgramListFile {
    pub file_name: &'static str,
    pub text: String,
    pub count: usize,
}

#[derive(Deserialize)]
pub struct InstallItem {
    pub id: String,
    /// The one that was shown. Another one is not installed.
    pub version: String,
}

/// What the catalog has. Asks nobody.
#[tauri::command]
pub async fn installable_programs() -> Result<Vec<InstallChoice>, Said> {
    fresh::choices().await
}

/// What would be installed. Asks the publishers, changes nothing.
#[tauri::command]
pub async fn plan_installs(ids: Vec<String>) -> Result<Vec<InstallPlan>, Said> {
    fresh::plan(&ids).await
}

#[tauri::command]
pub async fn export_program_list() -> Result<ProgramListFile, Said> {
    let (text, count) = fresh::list_text().await?;
    Ok(ProgramListFile {
        file_name: program_list::FILE_NAME,
        text,
        count,
    })
}

#[tauri::command]
pub async fn read_program_list(text: String) -> Result<Wanted, Said> {
    fresh::read_list(&text)
}

/// Open the publisher's page of a program. The window names the program, not
/// the address.
#[tauri::command]
pub async fn open_program_page(id: String) -> Result<(), Said> {
    let page = fresh::page_of(&id).ok_or_else(fresh::unknown_program)?;
    crate::tools::browse(page).map_err(|e| {
        let en = "The page could not be opened: {detail}";
        Said::new("hardware.page.failed", en).with("detail", e.to_string())
    })
}

/// Install what somebody has seen in the plan and agreed to.
#[tauri::command]
pub async fn install_programs(
    app: AppHandle,
    items: Vec<InstallItem>,
    restore_point: bool,
    state: State<'_, AppState>,
) -> Result<ApplyResultDto, Said> {
    if !cfg!(windows) {
        return Err(fresh::only_windows());
    }
    let busy = |_| {
        Said::new(
            "optionalDrivers.busy",
            "Odysync is installing something else. Try again when that has finished.",
        )
    };
    let _claim = state.claim_apply().map_err(busy)?;
    let _lock = crate::state::apply_lock().map_err(busy)?;

    let mut candidates = Vec::new();
    let mut refused = Vec::new();
    let asked = asked(items);
    for ((id, _), picked) in asked.iter().zip(fresh::pick(&asked).await) {
        match picked.candidate {
            Ok(candidate) => candidates.push(candidate),
            Err(e) => {
                let detail = e.sanitize();
                let said = Some(e.said());
                refused.push(ApplyEntryDto::new(
                    id.clone(),
                    picked.name,
                    &ApplyOutcome::Failed { detail },
                    said,
                ));
            }
        }
    }
    let source = FreshBackend::new();
    let from = Origin::Fresh(&source);
    let mut done = commands::install(&app, &state, candidates, false, restore_point, from).await;
    for entry in &mut done.entries {
        entry.id = catalog_id(&entry.id).to_string();
    }
    if !refused.is_empty() {
        done.failed += refused.len();
        done.exit_code = done.exit_code.max(1);
        done.entries.append(&mut refused);
    }
    Ok(done)
}

/// Each program once; the first wins.
fn asked(items: Vec<InstallItem>) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for item in items {
        if !out.iter().any(|(id, _)| *id == item.id) {
            out.push((item.id, item.version));
        }
    }
    out
}

/// `vlc` of `direct:machine:vlc`: what the window asked with.
fn catalog_id(package: &str) -> &str {
    package.rsplit(':').next().unwrap_or(package)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_is_asked_for_once_and_answered_by_the_same_id() {
        let item = |id: &str, version: &str| InstallItem {
            id: id.into(),
            version: version.into(),
        };
        let asked = asked(vec![item("vlc", "3"), item("git", "2"), item("vlc", "4")]);
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(asked, [pair("vlc", "3"), pair("git", "2")]);
        assert_eq!(catalog_id("direct:machine:vlc"), "vlc");
        assert_eq!(catalog_id("vlc"), "vlc");
    }
}
