//! Putting a saved driver back, and saying what came of it.
//!
//! `pnputil /add-driver /install` reports that a package was added. It does
//! not report which driver a device runs on afterwards, and that is the only
//! thing the user wants to know: Windows ranks packages, and as long as the
//! newer one is in the store it can win again. So the devices are read before
//! and after, and the answer comes from there.

use std::collections::BTreeSet;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use odysync_core::error::Error;
use odysync_core::{Said, proc};

use super::in_use::{self, Device};
use super::{
    BackedUpPackage, ERROR_NO_MORE_ITEMS, RESTORE_TIMEOUT, backup_root, hash_file,
    is_published_name, list_packages, read_manifest, safe_backup_path, saved_inf_hash,
};

/// `ERROR_SUCCESS_REBOOT_REQUIRED` and `ERROR_SUCCESS_REBOOT_INITIATED`: it
/// worked, and a restart finishes it.
const NEEDS_RESTART: [i32; 2] = [3010, 1641];

/// A saved driver that is back in the store while a device runs on another.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeptDriver {
    /// The saved package that lost, by its name in the backup.
    pub package: String,
    pub device: String,
    /// The package the device uses instead, e.g. `oem60.inf`. `None` when that
    /// cannot be named, as for an extension.
    pub in_use: Option<String>,
    pub version: Option<String>,
}

impl KeptDriver {
    /// Whether [`remove_newer`] could take the other driver away.
    pub fn removable(&self) -> bool {
        self.in_use.as_deref().is_some_and(is_published_name)
    }

    pub fn said(&self) -> Said {
        Said::new(
            "driverBackup.kept",
            "{device} still uses the other driver (version {version}); \
             the saved one is back in the driver store",
        )
        .with("device", self.device.as_str())
        .with("version", self.version.as_deref().unwrap_or("?"))
    }
}

/// What a restore actually managed to do. Every package is in one list.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RestoreReport {
    /// A device runs on it now and did not before.
    pub restored: Vec<String>,
    /// A device ran on it all along.
    pub already_current: Vec<String>,
    /// Back in the store, but a device stays with another driver.
    #[serde(default)]
    pub kept: Vec<KeptDriver>,
    /// Back in the store, and no connected device uses it.
    #[serde(default)]
    pub unused: Vec<String>,
    /// Back in the store; the restart decides.
    #[serde(default)]
    pub after_restart: Vec<String>,
    pub failed: Vec<String>,
    /// Windows asked for a restart to finish installing at least one package.
    pub reboot_required: bool,
}

impl RestoreReport {
    /// Whether nothing failed and no device was left with another driver.
    pub fn is_success(&self) -> bool {
        self.failed.is_empty() && self.kept.is_empty()
    }
}

/// How `pnputil` ended.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Ended {
    Done,
    NeedsRestart,
    Failed(String),
}

fn ended(code: i32) -> Ended {
    match code {
        0 | ERROR_NO_MORE_ITEMS => Ended::Done,
        code if NEEDS_RESTART.contains(&code) => Ended::NeedsRestart,
        code => Ended::Failed(format!("failed with exit code {code}")),
    }
}

/// A connected device with the content of the packages it runs on.
struct Running {
    device: Device,
    hashes: BTreeSet<String>,
}

async fn running() -> Result<Vec<Running>> {
    let devices = in_use::connected().await?;
    Ok(devices
        .into_iter()
        .map(|device| Running {
            hashes: device
                .packages()
                .filter_map(|inf| hash_file(&in_use::published_inf(inf)))
                .collect(),
            device,
        })
        .collect())
}

/// Put one package into the list it belongs in.
fn judge(
    report: &mut RestoreReport,
    package: &BackedUpPackage,
    hash: Option<&str>,
    ended: Ended,
    before: &[Running],
    after: &[Running],
) {
    let name = package.published_name.clone();
    let restart = match ended {
        Ended::Failed(why) => return report.failed.push(format!("{name}: {why}")),
        Ended::NeedsRestart => true,
        Ended::Done => false,
    };
    report.reboot_required |= restart;

    let users = |devices: &[Running]| -> BTreeSet<String> {
        devices
            .iter()
            .filter(|r| hash.is_some_and(|h| r.hashes.contains(h)))
            .map(|r| r.device.instance_id.clone())
            .collect()
    };
    let (was, now) = (users(before), users(after));
    // The devices it was saved for, as far as they are connected.
    let others: Vec<&Running> = after
        .iter()
        .filter(|r| package.devices.iter().any(|d| d.id == r.device.instance_id))
        .filter(|r| !now.contains(&r.device.instance_id))
        .collect();

    if !others.is_empty() {
        if restart {
            return report.after_restart.push(name);
        }
        // An extension is not what its device names as the driver.
        let named = !package.extension;
        report.kept.extend(others.iter().map(|r| KeptDriver {
            package: name.clone(),
            device: r.device.name.clone(),
            in_use: r.device.driver.clone().filter(|_| named),
            version: r.device.version.clone().filter(|_| named),
        }));
    } else if now.is_empty() {
        if restart {
            report.after_restart.push(name);
        } else {
            report.unused.push(name);
        }
    } else if now.is_subset(&was) {
        report.already_current.push(name);
    } else {
        report.restored.push(name);
    }
}

fn needs_admin() -> anyhow::Error {
    let en = "changing the driver store needs administrator rights";
    Error::Said(Said::new("driverBackup.needsAdmin", en)).into()
}

/// Re-add the packages from backup `id` and let Windows install them where
/// they fit.
///
/// **This is not a forced downgrade.** A newer package in the store can win
/// again; [`RestoreReport::kept`] then says so, and taking that package away
/// is a step of its own, [`remove_newer`], that the user has to ask for.
///
/// Requires elevation: adding to the driver store is an administrator
/// operation, unlike exporting from it.
pub async fn restore(id: &str) -> Result<RestoreReport> {
    let root = backup_root()?;
    let manifest = read_manifest(&root, id)?;
    let dir = safe_backup_path(&root, id)?;
    if !odysync_core::platform::is_elevated() {
        return Err(needs_admin());
    }

    let before = running().await?;
    let mut results = Vec::new();
    for package in &manifest.packages {
        // `directory` came out of a JSON file on disk, so it is untrusted for
        // the same reason the offline cache's filenames are.
        let ended = match safe_backup_path(&dir, &package.directory) {
            Err(e) => Ended::Failed(e.to_string()),
            Ok(package_dir) => {
                let files = package_dir.join("*.inf").display().to_string();
                let args = ["/add-driver", &files, "/subdirs", "/install"];
                match proc::run("pnputil", &args, RESTORE_TIMEOUT).await {
                    Ok(out) => ended(out.code),
                    Err(e) => Ended::Failed(e.to_string()),
                }
            }
        };
        results.push((package, saved_inf_hash(&dir, package), ended));
    }
    let after = running().await?;

    let mut report = RestoreReport::default();
    for (package, hash, ended) in results {
        let hash = hash.as_deref();
        judge(&mut report, package, hash, ended, &before, &after);
    }
    report.reboot_required |= odysync_core::platform::reboot_pending();

    tracing::info!(
        id,
        restored = report.restored.len(),
        already_current = report.already_current.len(),
        kept = report.kept.len(),
        failed = report.failed.len(),
        "driver restore finished"
    );
    Ok(report)
}

/// Whether `published` may be removed so that the backup's driver takes over.
///
/// Only a vendor's package, only one that a device of this backup runs on, and
/// only while the saved one is in the store to take its place.
fn may_remove(
    published: &str,
    packages: &[BackedUpPackage],
    in_store: impl Fn(&BackedUpPackage) -> bool,
    now: &[Running],
) -> bool {
    is_published_name(published)
        && packages.iter().any(|package| {
            let replaces = now.iter().any(|r| {
                r.device.driver.as_deref() == Some(published)
                    && package.devices.iter().any(|d| d.id == r.device.instance_id)
            });
            replaces && !package.extension && in_store(package)
        })
}

/// Take away the newer driver `published` that won over backup `id`.
///
/// The second step after a [`restore`] that reported [`RestoreReport::kept`],
/// and never done without being asked for. Windows then installs the best
/// package that is left, and the answer again comes from the devices.
pub async fn remove_newer(id: &str, published: &str) -> Result<RestoreReport> {
    let root = backup_root()?;
    let manifest = read_manifest(&root, id)?;
    let dir = safe_backup_path(&root, id)?;
    if !odysync_core::platform::is_elevated() {
        return Err(needs_admin());
    }

    let before = running().await?;
    let store: BTreeSet<String> = list_packages()
        .await?
        .iter()
        .filter(|p| p.published_name != published)
        .filter_map(|p| hash_file(&in_use::published_inf(&p.published_name)))
        .collect();
    let in_store =
        |p: &BackedUpPackage| saved_inf_hash(&dir, p).is_some_and(|hash| store.contains(&hash));
    if !may_remove(published, &manifest.packages, in_store, &before) {
        let en = "{package} was not removed: the saved driver is not ready to take its place";
        let said = Said::new("driverBackup.notRemoved", en).with("package", published);
        return Err(Error::Said(said).into());
    }

    let args = ["/delete-driver", published, "/uninstall"];
    let out = proc::run("pnputil", &args, RESTORE_TIMEOUT).await?;
    let ended = ended(out.code);
    if ended == Ended::Done {
        // The device may be left without a driver for a moment. A scan makes
        // Windows look for the best one that remains.
        let _ = proc::run("pnputil", &["/scan-devices"], RESTORE_TIMEOUT).await;
    }
    let after = running().await?;

    let mut report = RestoreReport::default();
    for package in &manifest.packages {
        let hash = saved_inf_hash(&dir, package);
        judge(
            &mut report,
            package,
            hash.as_deref(),
            ended.clone(),
            &before,
            &after,
        );
    }
    tracing::info!(id, published, code = out.code, "removed the newer driver");
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::super::SavedDevice;
    use super::*;

    fn on(id: &str, driver: &str, hash: &str) -> Running {
        Running {
            device: Device {
                instance_id: id.into(),
                name: format!("Device {id}"),
                driver: Some(driver.into()),
                version: Some("2.0".into()),
                ..Device::default()
            },
            hashes: BTreeSet::from([hash.to_string()]),
        }
    }

    fn saved_for(ids: &[&str]) -> BackedUpPackage {
        BackedUpPackage {
            published_name: "oem1.inf".into(),
            devices: ids
                .iter()
                .map(|id| SavedDevice {
                    id: id.to_string(),
                    name: format!("Device {id}"),
                })
                .collect(),
            ..BackedUpPackage::default()
        }
    }

    fn judged(code: i32, before: &[Running], after: &[Running]) -> RestoreReport {
        let mut report = RestoreReport::default();
        let package = saved_for(&["A"]);
        judge(
            &mut report,
            &package,
            Some("old"),
            ended(code),
            before,
            after,
        );
        report
    }

    #[test]
    fn the_devices_decide_what_a_restore_did_not_the_exit_code() {
        let (old, new) = ([on("A", "oem1.inf", "old")], [on("A", "oem2.inf", "new")]);
        for code in [0, ERROR_NO_MORE_ITEMS] {
            assert_eq!(judged(code, &new, &old).restored, ["oem1.inf"]);
            assert_eq!(judged(code, &old, &old).already_current, ["oem1.inf"]);

            // The case this exists for: pnputil is content, the device is not
            // changed.
            let kept = judged(code, &new, &new);
            assert!(!kept.is_success());
            assert!(kept.restored.is_empty() && kept.already_current.is_empty());
            assert_eq!(kept.kept[0].in_use.as_deref(), Some("oem2.inf"));
            assert!(kept.kept[0].removable());
            assert_eq!(kept.kept[0].said().args["device"], "Device A");

            // Unplugged since the backup.
            assert_eq!(judged(code, &[], &[]).unused, ["oem1.inf"]);
        }
    }

    #[test]
    fn a_restart_that_is_needed_is_neither_success_nor_failure() {
        let new = [on("A", "oem2.inf", "new")];
        for code in NEEDS_RESTART {
            let report = judged(code, &new, &new);
            assert_eq!(report.after_restart, ["oem1.inf"]);
            assert!(report.reboot_required && report.is_success());
        }
        let denied = judged(5, &new, &new);
        assert_eq!(denied.failed, ["oem1.inf: failed with exit code 5"]);
        assert!(!denied.is_success());
    }

    #[test]
    fn a_kept_driver_of_windows_or_an_extension_is_not_offered_for_removal() {
        let own = [on("A", "display.inf", "")];
        assert!(!judged(0, &own, &own).kept[0].removable());

        let mut package = saved_for(&["A"]);
        package.extension = true;
        let new = [on("A", "oem2.inf", "new")];
        let mut report = RestoreReport::default();
        judge(&mut report, &package, Some("old"), Ended::Done, &new, &new);
        assert_eq!(report.kept[0].in_use, None, "the driver is not to blame");
    }

    #[test]
    fn only_the_driver_that_won_can_be_removed() {
        let packages = [saved_for(&["A"])];
        let now = [on("A", "oem2.inf", "new"), on("B", "oem3.inf", "other")];
        assert!(may_remove("oem2.inf", &packages, |_| true, &now));
        // Nothing would take its place.
        assert!(!may_remove("oem2.inf", &packages, |_| false, &now));
        // Belongs to a device this backup knows nothing about.
        assert!(!may_remove("oem3.inf", &packages, |_| true, &now));
        for hostile in ["display.inf", "oem2.inf /force", "*", ""] {
            let now = [on("A", hostile, "new")];
            assert!(!may_remove(hostile, &packages, |_| true, &now), "{hostile}");
        }
    }
}
