//! Maintenance action implementations.
//!
//! These are system-level housekeeping tasks — temp cleanup, Recycle Bin,
//! DISM/SFC health checks, and the startup-programs viewer — that are not
//! package updates and do not flow through the update policy.

use std::time::Duration;

use async_trait::async_trait;
use odysync_core::cleanup::{CleanupCategory, CleanupOutcome};
use odysync_core::error::{Error, Result};
use odysync_core::maintenance::{Maintenance, MaintenanceKind, MaintenanceResult};
use odysync_core::proc;
use odysync_core::said::Said;

/// Only the Windows maintenance actions shell out; elsewhere every action is
/// unsupported, so this would be dead code and `-D warnings` rejects it.
#[cfg(windows)]
const HEALTH_TIMEOUT: Duration = Duration::from_secs(60 * 60);

// ── Temp cleanup ────────────────────────────────────────────────────────────

pub struct TempCleanup;

impl Default for TempCleanup {
    fn default() -> Self {
        Self
    }
}

impl TempCleanup {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl Maintenance for TempCleanup {
    fn kind(&self) -> MaintenanceKind {
        MaintenanceKind::TempCleanup
    }

    async fn is_available(&self) -> bool {
        CleanupCategory::TempFiles.applies_to_this_platform()
    }

    async fn run(&self) -> Result<MaintenanceResult> {
        Ok(clean_one(self.kind(), CleanupCategory::TempFiles).await)
    }
}

/// Clean one category through [`crate::cleanup`], where the safety rules are.
async fn clean_one(kind: MaintenanceKind, category: CleanupCategory) -> MaintenanceResult {
    let outcome = crate::cleanup::clean(vec![category])
        .await
        .pop()
        .map(|(_, outcome)| outcome)
        .unwrap_or_default();
    describe(kind, &outcome)
}

/// Files in use are normal; removing nothing at all because of them is not.
fn describe(kind: MaintenanceKind, outcome: &CleanupOutcome) -> MaintenanceResult {
    let mut said = vec![
        Said::new("maintenance.removed", "Removed {n} file(s).").with("n", outcome.removed_files),
    ];
    if let Some(first) = outcome.skipped_said.first() {
        said.push(
            Said::new("maintenance.left", "Left in place: {n}. The first reason:")
                .with("n", outcome.skipped_said.len()),
        );
        said.push(first.clone());
    }
    MaintenanceResult::new(
        kind,
        outcome.removed_files > 0 || outcome.skipped_said.is_empty(),
        said,
    )
}

// ── Recycle Bin / Trash ─────────────────────────────────────────────────────

pub struct CleanRecycleBin;

impl Default for CleanRecycleBin {
    fn default() -> Self {
        Self
    }
}

impl CleanRecycleBin {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl Maintenance for CleanRecycleBin {
    fn kind(&self) -> MaintenanceKind {
        MaintenanceKind::CleanRecycleBin
    }

    async fn is_available(&self) -> bool {
        CleanupCategory::RecycleBin.applies_to_this_platform()
    }

    async fn run(&self) -> Result<MaintenanceResult> {
        Ok(clean_one(self.kind(), CleanupCategory::RecycleBin).await)
    }
}

// ── DISM + SFC (Windows only) ───────────────────────────────────────────────

pub struct SystemHealth;

impl Default for SystemHealth {
    fn default() -> Self {
        Self
    }
}

impl SystemHealth {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl Maintenance for SystemHealth {
    fn kind(&self) -> MaintenanceKind {
        MaintenanceKind::SystemHealth
    }

    async fn is_available(&self) -> bool {
        cfg!(windows)
    }

    async fn run(&self) -> Result<MaintenanceResult> {
        #[cfg(windows)]
        {
            if !odysync_core::platform::is_elevated() {
                return Err(Error::Said(Said::new(
                    "maintenance.needsAdmin",
                    "Checking and repairing system files needs administrator rights.",
                )));
            }

            // DISM first: SFC repairs from the store DISM repairs. Not only
            // after a failed `/ScanHealth`, whose exit code says that the scan
            // ran, not that the store is sound. A sound one is left as it is.
            let dism = proc::run(
                "DISM",
                &["/Online", "/Cleanup-Image", "/RestoreHealth"],
                HEALTH_TIMEOUT,
            )
            .await;
            let sfc = proc::run("sfc", &["/scannow"], HEALTH_TIMEOUT).await;

            let sfc_ok = matches!(&sfc, Ok(o) if o.success());
            let dism_ok = matches!(&dism, Ok(o) if o.success());

            let mut said = step("DISM", &dism, |_| None);
            said.extend(step("SFC", &sfc, |out| {
                let mut lines = out.stdout.lines().map(str::trim);
                lines.rfind(|l| !l.is_empty()).map(str::to_string)
            }));

            // Every stage has to pass. Reporting success on SFC alone hid a
            // failed DISM run behind a green result, which is exactly the case
            // someone runs this check to find out about.
            let success = sfc_ok && dism_ok;

            return Ok(MaintenanceResult::new(self.kind(), success, said));
        }
        #[cfg(not(windows))]
        {
            return Ok(not_here(self.kind()));
        }
    }
}

/// How one repair tool ended. `detail` is what it printed about a failure, in
/// its own wording; without that, its code has to do.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn step(
    tool: &str,
    result: &Result<proc::Output>,
    detail: impl Fn(&proc::Output) -> Option<String>,
) -> Vec<Said> {
    match result {
        Ok(out) if out.success() => {
            vec![Said::new("maintenance.step.ok", "{tool}: finished").with("tool", tool)]
        }
        Ok(out) => vec![match detail(out) {
            Some(detail) => Said::new("maintenance.step.failed", "{tool}: failed ({detail})")
                .with("tool", tool)
                .with("detail", detail),
            None => Said::new("maintenance.step.code", "{tool}: failed with code {code}")
                .with("tool", tool)
                .with("code", out.code),
        }],
        Err(e) => vec![
            Said::new(
                "maintenance.step.broken",
                "{tool}: did not finish. The reason:",
            )
            .with("tool", tool),
            e.said(),
        ],
    }
}

fn not_here(kind: MaintenanceKind) -> MaintenanceResult {
    let why = Said::new(
        "maintenance.platform",
        "{action} is not available on this platform",
    )
    .with("action", kind.id());
    MaintenanceResult::new(kind, false, vec![why])
}

// ── Startup programs viewer ─────────────────────────────────────────────────

pub struct StartupPrograms;

impl Default for StartupPrograms {
    fn default() -> Self {
        Self
    }
}

impl StartupPrograms {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl Maintenance for StartupPrograms {
    fn kind(&self) -> MaintenanceKind {
        MaintenanceKind::StartupPrograms
    }

    async fn is_available(&self) -> bool {
        true
    }

    async fn run(&self) -> Result<MaintenanceResult> {
        #[cfg(windows)]
        {
            let script = r#"
$ErrorActionPreference = 'SilentlyContinue'
Get-CimInstance Win32_StartupCommand |
  Select-Object Name, Command, Location |
  Sort-Object Name |
  Format-Table -AutoSize |
  Out-String -Width 4096
"#;
            let out = proc::powershell(script, Duration::from_secs(30)).await?;
            let text = out.stdout.trim().to_string();
            return Ok(MaintenanceResult {
                kind: MaintenanceKind::StartupPrograms,
                success: !text.is_empty(),
                summary: text,
                said: Vec::new(),
            });
        }
        #[cfg(not(windows))]
        {
            // On Linux, list systemd user units that are enabled.
            let out = proc::run(
                "systemctl",
                &["--user", "list-unit-files", "--state=enabled"],
                Duration::from_secs(15),
            )
            .await;
            let text = out?.stdout.trim().to_string();
            return Ok(MaintenanceResult {
                kind: MaintenanceKind::StartupPrograms,
                success: !text.is_empty(),
                summary: text,
                said: Vec::new(),
            });
        }
    }
}

/// All maintenance actions available on this platform.
pub fn all_maintenance() -> Vec<Box<dyn Maintenance>> {
    vec![
        Box::new(TempCleanup::new()),
        Box::new(CleanRecycleBin::new()),
        Box::new(SystemHealth::new()),
        Box::new(StartupPrograms::new()),
    ]
}

/// Run a single maintenance action by kind, returning its result.
pub async fn run_maintenance(kind: MaintenanceKind) -> Result<MaintenanceResult> {
    let actions = all_maintenance();
    let action = actions
        .into_iter()
        .find(|a| a.kind() == kind)
        .ok_or_else(|| Error::parse("maintenance", format!("{kind} is not implemented")))?;

    if !action.is_available().await {
        return Ok(not_here(kind));
    }

    action.run().await
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `/tmp` is shared between users and holds live sockets. Linux has no
    /// temporary folder this may empty, so running it there is harmless.
    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn the_shared_tmp_is_never_emptied() {
        let file = tempfile::NamedTempFile::new_in("/tmp").unwrap();
        assert!(!TempCleanup::new().is_available().await);
        TempCleanup::new().run().await.unwrap();
        assert!(file.path().exists());
    }

    #[test]
    fn removing_nothing_because_everything_refused_is_not_a_success() {
        let kind = MaintenanceKind::TempCleanup;
        let refused = CleanupOutcome::refused(Said::new("cleanup.skip.failed", "a: in use"));
        assert!(!describe(kind, &refused).success);
        assert!(describe(kind, &CleanupOutcome::default()).success);
        let partly = CleanupOutcome {
            removed_files: 3,
            ..refused
        };
        assert!(describe(kind, &partly).success);
        assert!(describe(kind, &partly).summary.contains("a: in use"));
    }

    #[test]
    fn a_failed_step_can_be_translated() {
        let ids = |said: Vec<Said>| said.into_iter().map(|s| s.id).collect::<Vec<_>>();
        let failed = |code| {
            Ok(proc::Output {
                code,
                stdout: String::new(),
                stderr: String::new(),
            })
        };
        let coded = step("DISM", &failed(87), |_| None);
        assert_eq!(coded[0].args["code"], 87);
        assert_eq!(ids(coded), ["maintenance.step.code"]);
        assert_eq!(
            ids(step("SFC", &failed(1), |_| Some("own words".into()))),
            ["maintenance.step.failed"]
        );
        assert_eq!(
            ids(step("SFC", &failed(0), |_| None)),
            ["maintenance.step.ok"]
        );
        let late = Err(Error::CommandTimeout {
            command: "sfc".into(),
            seconds: 5,
        });
        assert_eq!(
            ids(step("SFC", &late, |_| None)),
            ["maintenance.step.broken", "error.timeout"]
        );
    }

    #[test]
    fn all_maintenance_covers_every_kind() {
        let actions = all_maintenance();
        let kinds: Vec<MaintenanceKind> = actions.iter().map(|a| a.kind()).collect();
        assert!(kinds.contains(&MaintenanceKind::TempCleanup));
        assert!(kinds.contains(&MaintenanceKind::CleanRecycleBin));
        assert!(kinds.contains(&MaintenanceKind::SystemHealth));
        assert!(kinds.contains(&MaintenanceKind::StartupPrograms));
    }

    #[test]
    fn maintenance_kinds_have_distinct_ids() {
        let kinds = [
            MaintenanceKind::TempCleanup,
            MaintenanceKind::CleanRecycleBin,
            MaintenanceKind::SystemHealth,
            MaintenanceKind::StartupPrograms,
        ];
        let ids: Vec<&str> = kinds.iter().map(|k| k.id()).collect();
        let unique: std::collections::HashSet<_> = ids.iter().collect();
        assert_eq!(ids.len(), unique.len());
    }
}
