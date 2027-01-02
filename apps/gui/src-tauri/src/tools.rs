//! Commands for the maintenance tools: cleanup, runtime
//! components, device problems, driver backups and disk optimisation.
//!
//! Each one is a thin shell over `odysync-backends`, which is where the safety
//! rules live and are tested; nothing here decides what is safe to delete or
//! install.

use odysync_backends::privacy::{self, PrivacyReport};
use odysync_core::Said;
use odysync_core::changes::PrivacyPolicy;
use odysync_core::cleanup::{CleanupCategory, CleanupPart, Reversibility};
use serde::Serialize;

/// One cleanup category as the GUI needs it: the measurement plus the rules
/// that decide how it may be presented.
#[derive(Debug, Clone, Serialize)]
pub struct CleanupItemDto {
    pub id: String,
    pub label: String,
    pub consequence: String,
    pub bytes: u64,
    pub file_count: usize,
    /// Found but left alone: too recent, or waiting for a restart.
    pub kept_bytes: u64,
    /// Folders that could not be read, so `bytes` is a lower bound.
    pub unreadable: usize,
    pub note: Option<String>,
    /// `note`, translatable.
    pub said: Vec<Said>,
    /// The programs it consists of; `bytes` leaves out those to be picked.
    pub parts: Vec<CleanupPart>,
    pub error: Option<String>,
    /// `regenerated`, `discardable` or `loses-capability`.
    pub reversibility: Reversibility,
    pub selected_by_default: bool,
    pub report_only: bool,
    /// The GUI must ask separately before removing this one.
    pub needs_confirmation: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct CleanupResultDto {
    pub id: String,
    pub label: String,
    pub removed_bytes: u64,
    pub removed_files: usize,
    pub skipped: Vec<String>,
    /// `skipped`, translatable.
    pub skipped_said: Vec<Said>,
}

#[tauri::command]
pub async fn cleanup_scan() -> Result<Vec<CleanupItemDto>, String> {
    Ok(odysync_backends::cleanup::scan()
        .await
        .into_iter()
        .map(|f| CleanupItemDto {
            id: f.category.id().to_string(),
            label: f.category.label().to_string(),
            consequence: f.category.consequence().to_string(),
            bytes: f.bytes,
            file_count: f.file_count,
            kept_bytes: f.kept_bytes,
            unreadable: f.unreadable,
            note: f.note,
            said: f.said,
            parts: f.parts,
            error: f.error,
            reversibility: f.category.reversibility(),
            selected_by_default: f.category.selected_by_default(),
            report_only: f.category.is_report_only(),
            needs_confirmation: f.category.reversibility().needs_explicit_confirmation(),
        })
        .collect())
}

#[tauri::command]
pub async fn cleanup_run(
    categories: Vec<String>,
    parts: Option<Vec<String>>,
) -> Result<Vec<CleanupResultDto>, String> {
    // An unknown id is an error, not a silent no-op: a typo must not read as
    // "cleaned successfully".
    let mut selected = Vec::new();
    for id in &categories {
        let category = CleanupCategory::from_id(id)
            .ok_or_else(|| format!("unknown cleanup category: {id}"))?;
        selected.push(category);
    }
    for id in parts.iter().flatten() {
        if !odysync_backends::cleanup::is_known_part(id) {
            return Err(format!("unknown program: {id}"));
        }
    }
    Ok(odysync_backends::cleanup::clean_parts(selected, parts)
        .await
        .into_iter()
        .map(|(c, o)| CleanupResultDto {
            id: c.id().to_string(),
            label: c.label().to_string(),
            removed_bytes: o.removed_bytes,
            removed_files: o.removed_files,
            skipped: o.skipped,
            skipped_said: o.skipped_said,
        })
        .collect())
}

/// Tasks and services that start with Windows. Only looks.
#[tauri::command]
pub async fn background_items()
-> Result<odysync_backends::startup_items::background::BackgroundReport, String> {
    tauri::async_runtime::spawn_blocking(
        odysync_backends::startup_items::background::background_items,
    )
    .await
    .map_err(|e| e.to_string())
}

/// Show a file in the platform's file manager.
///
/// Only an existing file is accepted, and it is passed as a single argument
/// with no shell in between, so a crafted name cannot become a command.
#[tauri::command]
pub async fn reveal_path(path: String) -> Result<(), String> {
    let p = std::path::PathBuf::from(&path);
    if !p.is_absolute() || !p.exists() {
        return Err("that file no longer exists".into());
    }
    #[cfg(windows)]
    let result = std::process::Command::new("explorer.exe")
        .arg(format!("/select,{}", p.display()))
        .spawn();
    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("open").arg("-R").arg(&p).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let result = std::process::Command::new("xdg-open")
        .arg(p.parent().unwrap_or(&p))
        .spawn();
    result.map(|_| ()).map_err(|e| e.to_string())
}

/// The only web address `open_paypal` opens.
const PAYPAL_URL: &str = "https://paypal.me/DevMercySF";

/// Open the PayPal page in the default browser. The address is fixed here,
/// so the web view cannot use this command to open anything else.
#[tauri::command]
pub async fn open_paypal() -> Result<(), String> {
    browse(PAYPAL_URL).map_err(|e| e.to_string())
}

/// The only web address `open_kofi` opens.
const KOFI_URL: &str = "https://ko-fi.com/senseiissei";

/// Open the Ko-fi page in the default browser. The address is fixed here,
/// so the web view cannot use this command to open anything else.
#[tauri::command]
pub async fn open_kofi() -> Result<(), String> {
    browse(KOFI_URL).map_err(|e| e.to_string())
}

/// `address` in the default browser. One that is part of this program or that
/// `programs::page_of` let through, never one that the window passed in.
pub(crate) fn browse(address: &str) -> std::io::Result<()> {
    let opener = if cfg!(windows) {
        "explorer.exe"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(opener)
        .arg(address)
        .spawn()
        .map(|_| ())
}

#[tauri::command]
pub async fn components_status()
-> Result<Vec<odysync_backends::components::ComponentStatus>, String> {
    Ok(odysync_backends::components::status().await)
}

#[tauri::command]
pub async fn component_install(
    id: String,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<String, String> {
    // An installer like any other: one at a time, and quitting asks first.
    let _claim = state.claim_apply()?;
    let _lock = crate::state::apply_lock()?;
    odysync_backends::components::install(&id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn device_health() -> Result<odysync_backends::device_health::HealthReport, String> {
    Ok(odysync_backends::device_health::report().await)
}

#[tauri::command]
pub async fn hardware() -> Result<odysync_backends::hardware::HardwareReport, String> {
    Ok(odysync_backends::hardware::report().await)
}

/// Open the maker's page for one item of [`hardware`]. The web view names the
/// item, not the address.
#[tauri::command]
pub async fn open_hardware_page(id: String) -> Result<(), Said> {
    let Some(page) = odysync_backends::hardware::page_of(&id).await else {
        return Err(Said::new(
            "hardware.page.unknown",
            "This device is no longer there, or its manufacturer has no page. Read the list again.",
        ));
    };
    browse(page).map_err(|e| {
        let en = "The page could not be opened: {detail}";
        Said::new("hardware.page.failed", en).with("detail", e.to_string())
    })
}

/// Install a maker's own program for drivers. Its setup opens and asks the user.
#[tauri::command]
pub async fn install_maker_program(
    package: String,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<odysync_backends::hardware::maker_programs::Setup, Said> {
    // An installer like any other: one at a time, and quitting asks first.
    let busy = |_| {
        Said::new(
            "optionalDrivers.busy",
            "Odysync is installing something else. Try again when that has finished.",
        )
    };
    let _claim = state.claim_apply().map_err(busy)?;
    let _lock = crate::state::apply_lock().map_err(busy)?;
    odysync_backends::hardware::maker_programs::install(&package)
        .await
        .map_err(|e| e.said())
}

#[tauri::command]
pub async fn privacy_switches() -> Result<PrivacyReport, Said> {
    privacy::switches().await.map_err(|e| e.said())
}

#[tauri::command]
pub async fn set_privacy_switch(id: PrivacyPolicy, on: bool) -> Result<PrivacyReport, Said> {
    privacy::set(id, on).await.map_err(|e| e.said())
}

/// Open the page of the Windows settings that belongs to a switch.
#[tauri::command]
pub async fn open_privacy_settings(id: PrivacyPolicy) -> Result<(), String> {
    browse(match id {
        PrivacyPolicy::AdvertisingId => "ms-settings:privacy",
        PrivacyPolicy::TailoredExperiences | PrivacyPolicy::DiagnosticData => {
            "ms-settings:privacy-feedback"
        }
    })
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn device_problems() -> Result<Vec<odysync_backends::devices::DeviceProblem>, Said> {
    let found = odysync_backends::devices::problems().await;
    found.map_err(|e| e.said())
}

#[cfg(windows)]
impl From<odysync_backends::driver_backup::BackupManifest> for DriverBackupDto {
    fn from(m: odysync_backends::driver_backup::BackupManifest) -> Self {
        Self {
            package_count: m.packages.len(),
            size_bytes: m.total_size_bytes(),
            complete: m.is_complete(),
            not_restorable: m.not_restorable(),
            id: m.id,
            created_at: m.created_at,
            reason: m.reason,
            said: m.said,
            automatic: m.automatic,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct DriverBackupDto {
    pub id: String,
    pub created_at: String,
    pub reason: String,
    /// The reason in a form that can be translated, if Odysync gave it.
    pub said: Option<Said>,
    /// Made before a driver update, not by the user.
    pub automatic: bool,
    pub package_count: usize,
    pub size_bytes: u64,
    pub complete: bool,
    /// Why it cannot be restored from, if it cannot.
    pub not_restorable: Option<Said>,
}

/// Why a command did nothing: one of the codes the window knows, or a
/// sentence it can translate.
#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum Refused {
    Code(String),
    #[cfg(windows)]
    Said(Said),
}

impl From<String> for Refused {
    fn from(code: String) -> Self {
        Self::Code(code)
    }
}

impl Refused {
    #[cfg(windows)]
    fn from_error(e: &(dyn std::error::Error + 'static)) -> Self {
        match e.downcast_ref::<odysync_core::error::Error>() {
            Some(e) => Self::Said(e.said()),
            None => Self::Code(e.to_string()),
        }
    }
}

#[tauri::command]
pub async fn driver_backups() -> Result<Vec<DriverBackupDto>, String> {
    #[cfg(windows)]
    {
        let list = tokio::task::spawn_blocking(odysync_backends::driver_backup::list_backups)
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        Ok(list.into_iter().map(DriverBackupDto::from).collect())
    }
    #[cfg(not(windows))]
    {
        Ok(Vec::new())
    }
}

#[tauri::command]
pub async fn driver_backup_create(reason: String) -> Result<DriverBackupDto, Refused> {
    #[cfg(windows)]
    {
        let reason = if reason.trim().is_empty() {
            "taken from the Odysync app".to_string()
        } else {
            reason.trim().chars().take(200).collect()
        };
        let m = odysync_backends::driver_backup::create_backup(&reason)
            .await
            .map_err(|e| Refused::from_error(&*e))?;
        Ok(m.into())
    }
    #[cfg(not(windows))]
    {
        let _ = reason;
        Err(Refused::Code("driver backups are a Windows feature".into()))
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct DriverRestoreDto {
    pub restored: Vec<String>,
    pub already_current: Vec<String>,
    pub failed: Vec<String>,
    pub kept: Vec<KeptDriverDto>,
    pub unused: Vec<String>,
    pub after_restart: Vec<String>,
    pub reboot_required: bool,
}

/// A device that stays with another driver than the saved one.
#[derive(Debug, Clone, Serialize)]
pub struct KeptDriverDto {
    pub said: Said,
    /// What to pass to `driver_backup_remove_newer`. `None`: it cannot be
    /// removed.
    pub removable: Option<String>,
}

#[cfg(windows)]
impl From<odysync_backends::driver_backup::RestoreReport> for DriverRestoreDto {
    fn from(r: odysync_backends::driver_backup::RestoreReport) -> Self {
        Self {
            restored: r.restored,
            already_current: r.already_current,
            failed: r.failed,
            kept: r
                .kept
                .iter()
                .map(|k| KeptDriverDto {
                    said: k.said(),
                    removable: k.in_use.clone().filter(|_| k.removable()),
                })
                .collect(),
            unused: r.unused,
            after_restart: r.after_restart,
            reboot_required: r.reboot_required,
        }
    }
}

#[tauri::command]
pub async fn driver_backup_restore(
    id: String,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<DriverRestoreDto, Refused> {
    let _claim = state.claim_apply()?;
    #[cfg(windows)]
    {
        let _lock = crate::state::apply_lock()?;
        odysync_backends::driver_backup::restore(&id)
            .await
            .map(DriverRestoreDto::from)
            .map_err(|e| Refused::from_error(&*e))
    }
    #[cfg(not(windows))]
    {
        let _ = id;
        Err(Refused::Code("driver backups are a Windows feature".into()))
    }
}

/// The second step after a restore in which another driver won: remove that
/// one. The window asks first.
#[tauri::command]
pub async fn driver_backup_remove_newer(
    id: String,
    package: String,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<DriverRestoreDto, Refused> {
    let _claim = state.claim_apply()?;
    #[cfg(windows)]
    {
        let _lock = crate::state::apply_lock()?;
        odysync_backends::driver_backup::remove_newer(&id, &package)
            .await
            .map(DriverRestoreDto::from)
            .map_err(|e| Refused::from_error(&*e))
    }
    #[cfg(not(windows))]
    {
        let _ = (id, package);
        Err(Refused::Code("driver backups are a Windows feature".into()))
    }
}

#[tauri::command]
pub async fn driver_backup_prune(keep: usize) -> Result<usize, String> {
    #[cfg(windows)]
    {
        tokio::task::spawn_blocking(move || odysync_backends::driver_backup::prune(keep.max(1)))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    {
        let _ = keep;
        Ok(0)
    }
}

#[tauri::command]
pub async fn disk_optimization_plan()
-> Result<Vec<odysync_backends::cleanup::VolumeOptimization>, String> {
    odysync_backends::cleanup::plan_disk_optimization()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn disk_optimization_run() -> Result<Vec<Said>, String> {
    let plan = odysync_backends::cleanup::plan_disk_optimization()
        .await
        .map_err(|e| e.to_string())?;
    Ok(odysync_backends::cleanup::run_disk_optimization(&plan).await)
}

/// How long the last starts of Windows took.
#[tauri::command]
pub async fn boot_times() -> Result<odysync_backends::boot_time::StartTimes, String> {
    tauri::async_runtime::spawn_blocking(odysync_backends::boot_time::read)
        .await
        .map_err(|e| e.to_string())
}

/// Whether Windows optimizes the drives by itself; `None` on other systems.
#[tauri::command]
pub async fn disk_optimization_schedule()
-> Result<Option<odysync_backends::disk_schedule::DriveSchedule>, Said> {
    odysync_backends::disk_schedule::drive_schedule()
        .await
        .map_err(|e| e.said())
}
