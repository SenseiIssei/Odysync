//! No driver is installed before the one it replaces is saved.
//!
//! The rule sits here and in the two places that install drivers, not in a
//! front-end, so neither the app nor the command line nor automatic care can
//! get around it.

use std::future::Future;
use std::path::{Path, PathBuf};

use odysync_core::Said;
use odysync_core::error::{Error, Result};

use super::in_use::{self, Device};
use super::{
    BackedUpPackage, BackupManifest, DriverPackage, SavedDevice, backups_in, export, is_protected,
    list_packages, measure_dir, new_backup_dir, remove_superseded, safe_backup_path,
    saved_inf_hash, writable_root, write_manifest,
};
use crate::windows_update::driver::is_firmware;

/// What has to stay free on the disk after the export.
const RESERVE_BYTES: u64 = 1024 * 1024 * 1024;

/// Proof that the current driver can be brought back.
#[derive(Debug)]
#[non_exhaustive]
pub struct Protected {
    /// `None`: nothing had to be saved, because the driver in use is part of
    /// Windows or the device has none.
    pub backup: Option<String>,
    pub size_bytes: u64,
}

/// Run `install` once `save` has succeeded, and not at all otherwise.
pub async fn install_once_saved<T, F>(
    save: impl Future<Output = Result<Protected>>,
    install: impl FnOnce(Protected) -> F,
) -> Result<T>
where
    F: Future<Output = Result<T>>,
{
    let protected = save.await?;
    install(protected).await
}

/// Save what the devices with one of `hardware_ids` run on. `update` is the
/// name of what is about to be installed. Firmware is refused: there is no way
/// back from it.
pub async fn save_for(update: &str, hardware_ids: &[String]) -> Result<Protected> {
    let mut firmware = false;
    let choose = |all| {
        let chosen = in_use::matching(all, hardware_ids);
        firmware = chosen.iter().any(|d| d.firmware);
        // Nothing is saved for what is not going to be installed.
        if firmware { Vec::new() } else { chosen }
    };
    let saved = save_chosen(update, choose).await;
    match firmware {
        true => Err(Error::Said(is_firmware())),
        false => saved,
    }
}

/// Save what the devices run on that `choose` picks from all that Windows
/// knows, plugged in or not.
pub async fn save_chosen(
    update: &str,
    choose: impl FnOnce(Vec<Device>) -> Vec<Device>,
) -> Result<Protected> {
    // Installing needs these rights as well, so the rules turn the update down
    // long before this. Whoever gets here without them is told why.
    if !odysync_core::platform::is_elevated() {
        return Err(no_rights(update));
    }
    let failed = |e: anyhow::Error| not_saved(update, e.to_string());
    let devices = choose(in_use::known().await.map_err(failed)?);
    let store = DriverStore {
        packages: list_packages().await.map_err(failed)?,
    };
    let root = writable_root().map_err(failed)?;
    save(&store, &root, update, &devices).await
}

fn not_saved(update: &str, detail: String) -> Error {
    let en = "{name} was not installed, because the current driver could not be saved: {detail}";
    let said = Said::new("driverBackup.notSaved", en);
    Error::Said(said.with("name", update).with("detail", detail))
}

fn no_rights(update: &str) -> Error {
    let en = "{name} was not installed: without administrator rights the current driver \
              cannot be saved.";
    Error::Said(Said::new("driverBackup.noRights", en).with("name", update))
}

fn device_unknown(update: &str) -> Error {
    let en = "{name} was not installed: the device it is for was not found, \
              so its current driver could not be saved";
    Error::Said(Said::new("driverBackup.deviceUnknown", en).with("name", update))
}

fn no_space(update: &str, needed: u64, free: u64) -> Error {
    let mb = |bytes: u64| bytes / (1024 * 1024);
    let en = format!(
        "{{name}} was not installed: saving the current driver needs {} MB, and only {} MB are free",
        mb(needed),
        mb(free)
    );
    let said = Said::new("driverBackup.noSpace", &en).with("name", update);
    Error::Said(said.with("needed", needed).with("free", free))
}

/// What the rule needs from Windows. A trait, so that tests can say no.
pub(super) trait Store: Sync {
    /// The vendor's name for a published package, `None` if there is none.
    fn original_name(&self, published: &str) -> Option<String>;
    fn size_bytes(&self, original: &str) -> u64;
    /// `None` when it cannot be told.
    fn free_bytes(&self, dir: &Path) -> Option<u64>;
    fn inf_hash(&self, published: &str) -> Option<String>;
    /// Whether only administrators can change `backup`. What others can change
    /// is never restored, so it saves nothing.
    fn is_protected(&self, backup: &Path) -> bool;
    fn export(
        &self,
        package: &DriverPackage,
        into: &Path,
    ) -> impl Future<Output = std::result::Result<BackedUpPackage, String>> + Send;
}

struct DriverStore {
    packages: Vec<DriverPackage>,
}

impl Store for DriverStore {
    fn original_name(&self, published: &str) -> Option<String> {
        self.packages
            .iter()
            .find(|p| p.published_name == published)
            .map(|p| p.original_name.clone())
    }

    /// Windows keeps every version in a folder of its own, named after the
    /// INF. The largest counts, for there is no telling which one is exported.
    fn size_bytes(&self, original: &str) -> u64 {
        let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        let store = PathBuf::from(windows).join(r"System32\DriverStore\FileRepository");
        let prefix = format!("{original}_");
        std::fs::read_dir(store)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| {
                let name = e.file_name().to_string_lossy().to_ascii_lowercase();
                name.starts_with(&prefix)
            })
            .map(|e| measure_dir(&e.path()).1)
            .max()
            .unwrap_or(0)
    }

    fn free_bytes(&self, dir: &Path) -> Option<u64> {
        free_bytes(dir)
    }

    fn inf_hash(&self, published: &str) -> Option<String> {
        super::hash_file(&in_use::published_inf(published))
    }

    fn is_protected(&self, backup: &Path) -> bool {
        is_protected(backup)
    }

    async fn export(
        &self,
        package: &DriverPackage,
        into: &Path,
    ) -> std::result::Result<BackedUpPackage, String> {
        export(package, into).await
    }
}

#[cfg(windows)]
fn free_bytes(dir: &Path) -> Option<u64> {
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    use windows::core::HSTRING;

    let mut free = 0u64;
    // SAFETY: the path and the number outlive the call.
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(dir), Some(&mut free), None, None) }.ok()?;
    Some(free)
}

#[cfg(not(windows))]
fn free_bytes(_dir: &Path) -> Option<u64> {
    None
}

/// The rule itself.
pub(super) async fn save<S: Store>(
    store: &S,
    root: &Path,
    update: &str,
    devices: &[Device],
) -> Result<Protected> {
    if devices.is_empty() {
        return Err(device_unknown(update));
    }

    // Which packages, and which devices each one serves.
    let mut wanted: Vec<(DriverPackage, String, Vec<SavedDevice>)> = Vec::new();
    for device in devices {
        let user = SavedDevice {
            id: device.instance_id.clone(),
            name: device.name.clone(),
        };
        for published in device.packages() {
            if let Some(known) = wanted.iter_mut().find(|w| w.0.published_name == published) {
                known.2.push(user.clone());
                continue;
            }
            let gone = || not_saved(update, format!("{published} is not in the driver store"));
            let package = DriverPackage {
                published_name: published.to_string(),
                original_name: store.original_name(published).ok_or_else(gone)?,
            };
            let hash = store.inf_hash(published).ok_or_else(gone)?;
            wanted.push((package, hash, vec![user.clone()]));
        }
    }
    if wanted.is_empty() {
        tracing::info!(
            update,
            "no driver to save: the one in use is part of Windows"
        );
        return Ok(Protected {
            backup: None,
            size_bytes: 0,
        });
    }

    // Trying the same update twice must not save the same driver twice: the
    // copy would push out the one before it.
    let hashes: Vec<&str> = wanted.iter().map(|w| w.1.as_str()).collect();
    if let Some(have) = already_saved(store, root, &hashes) {
        tracing::info!(update, backup = %have.id, "the current driver is saved already");
        return Ok(Protected {
            size_bytes: have.total_size_bytes(),
            backup: Some(have.id),
        });
    }

    let needed: u64 = wanted
        .iter()
        .map(|w| store.size_bytes(&w.0.original_name))
        .sum();
    let free = store
        .free_bytes(root)
        .ok_or_else(|| not_saved(update, "the free disk space is unknown".into()))?;
    if needed.saturating_add(RESERVE_BYTES) > free {
        return Err(no_space(update, needed, free));
    }

    let (id, dir) = new_backup_dir(root).map_err(|e| not_saved(update, e.to_string()))?;
    let done = async {
        let mut packages = Vec::new();
        for (package, hash, users) in wanted {
            let mut saved = store.export(&package, &dir).await?;
            // The exit code says that something was written. This says that it
            // is the driver the device runs on.
            if saved_inf_hash(&dir, &saved).as_ref() != Some(&hash) {
                return Err(format!(
                    "the copy of {} is not the driver in use",
                    package.published_name
                ));
            }
            let main = devices
                .iter()
                .find(|d| d.driver.as_ref() == Some(&package.published_name));
            saved.version = main.and_then(|d| d.version.clone());
            saved.extension = main.is_none();
            saved.devices = users;
            packages.push(saved);
        }
        let manifest = BackupManifest {
            id: id.clone(),
            created_at: jiff::Timestamp::now().to_string(),
            reason: format!("before installing {update}"),
            said: Some(
                Said::new("driverBackup.before", "before installing {name}").with("name", update),
            ),
            automatic: true,
            packages,
            failures: Vec::new(),
            unprotected: None,
        };
        write_manifest(&dir, &manifest).map_err(|e| e.to_string())?;
        if !store.is_protected(&dir) {
            return Err(format!(
                "other programs could change the copy in {}",
                dir.display()
            ));
        }
        Ok(manifest)
    }
    .await;

    match done {
        Ok(manifest) => {
            tracing::info!(update, backup = %id, size = manifest.total_size_bytes(),
                "the current driver is saved");
            remove_superseded(root);
            Ok(Protected {
                backup: Some(id),
                size_bytes: manifest.total_size_bytes(),
            })
        }
        Err(detail) => {
            let _ = std::fs::remove_dir_all(&dir);
            Err(not_saved(update, detail))
        }
    }
}

/// A backup that holds every one of these packages, with all its files, and
/// that a restore would accept.
fn already_saved<S: Store>(store: &S, root: &Path, hashes: &[&str]) -> Option<BackupManifest> {
    backups_in(root).ok()?.into_iter().find(|backup| {
        let Ok(dir) = safe_backup_path(root, &backup.id) else {
            return false;
        };
        // The folder names come from a file, so they are checked like any id.
        let whole = |p: &BackedUpPackage| {
            safe_backup_path(&dir, &p.directory)
                .is_ok_and(|files| measure_dir(&files) == (p.file_count, p.size_bytes))
        };
        let intact: Vec<String> = backup
            .packages
            .iter()
            .filter(|p| whole(p))
            // Without its devices a restore cannot say what became of them.
            .filter(|p| !p.devices.is_empty())
            .filter_map(|p| saved_inf_hash(&dir, p))
            .collect();
        hashes.iter().all(|h| intact.iter().any(|own| own == h)) && store.is_protected(&dir)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[derive(Default)]
    struct Fake {
        free: Option<u64>,
        size: u64,
        fail: bool,
        /// Report success and write another driver.
        wrong: bool,
        /// Others can change what is written.
        open: bool,
        exports: AtomicUsize,
    }

    fn inf_text(published: &str) -> String {
        format!("the inf of {published}")
    }

    impl Store for Fake {
        fn original_name(&self, published: &str) -> Option<String> {
            (published != "oem99.inf").then(|| format!("vendor-{published}"))
        }
        fn size_bytes(&self, _original: &str) -> u64 {
            self.size
        }
        fn free_bytes(&self, _dir: &Path) -> Option<u64> {
            self.free
        }
        fn inf_hash(&self, published: &str) -> Option<String> {
            Some(super::super::hash_bytes(inf_text(published).as_bytes()))
        }
        fn is_protected(&self, _backup: &Path) -> bool {
            !self.open
        }
        async fn export(
            &self,
            package: &DriverPackage,
            into: &Path,
        ) -> std::result::Result<BackedUpPackage, String> {
            self.exports.fetch_add(1, Ordering::SeqCst);
            if self.fail {
                return Err("exit code 5".into());
            }
            let dir = into.join(&package.published_name);
            std::fs::create_dir_all(&dir).unwrap();
            let text = if self.wrong {
                "another driver".into()
            } else {
                inf_text(&package.published_name)
            };
            std::fs::write(dir.join(&package.original_name), &text).unwrap();
            Ok(BackedUpPackage {
                published_name: package.published_name.clone(),
                original_name: package.original_name.clone(),
                directory: package.published_name.clone(),
                file_count: 1,
                size_bytes: text.len() as u64,
                ..BackedUpPackage::default()
            })
        }
    }

    fn roomy() -> Fake {
        Fake {
            free: Some(100 * RESERVE_BYTES),
            size: 1000,
            ..Fake::default()
        }
    }

    fn device(id: &str, driver: Option<&str>, extensions: &[&str]) -> Device {
        Device {
            instance_id: id.into(),
            name: format!("Device {id}"),
            driver: driver.map(Into::into),
            version: Some("1.0".into()),
            extensions: extensions.iter().map(|e| e.to_string()).collect(),
            ..Device::default()
        }
    }

    /// Run the rule in front of an install; tells whether the install ran.
    async fn attempt(store: &Fake, root: &Path, devices: &[Device]) -> (bool, Result<Protected>) {
        let ran = Cell::new(false);
        let result = install_once_saved(save(store, root, "Driver 2", devices), |saved| async {
            ran.set(true);
            Ok(saved)
        })
        .await;
        (ran.get(), result)
    }

    #[tokio::test]
    async fn nothing_is_installed_without_a_backup() {
        let gpu = [device("A", Some("oem1.inf"), &[])];
        let cases: [(&str, Fake, &[Device], &str); 7] = [
            (
                "the export fails",
                Fake {
                    fail: true,
                    ..roomy()
                },
                &gpu,
                "driverBackup.notSaved",
            ),
            (
                "another driver was exported",
                Fake {
                    wrong: true,
                    ..roomy()
                },
                &gpu,
                "driverBackup.notSaved",
            ),
            (
                "others can change the copy",
                Fake {
                    open: true,
                    ..roomy()
                },
                &gpu,
                "driverBackup.notSaved",
            ),
            (
                "the disk is full",
                Fake {
                    free: Some(RESERVE_BYTES + 999),
                    ..roomy()
                },
                &gpu,
                "driverBackup.noSpace",
            ),
            (
                "the free space is unknown",
                Fake {
                    free: None,
                    ..roomy()
                },
                &gpu,
                "driverBackup.notSaved",
            ),
            (
                "the device is unknown",
                roomy(),
                &[],
                "driverBackup.deviceUnknown",
            ),
            (
                "the package is not in the store",
                roomy(),
                &[device("A", Some("oem99.inf"), &[])],
                "driverBackup.notSaved",
            ),
        ];
        for (what, store, devices, id) in cases {
            let root = tempfile::tempdir().unwrap();
            let (installed, result) = attempt(&store, root.path(), devices).await;
            assert!(!installed, "{what}: it was installed anyway");
            assert_eq!(result.unwrap_err().said().id, id, "{what}");
            let left = std::fs::read_dir(root.path()).unwrap().count();
            assert_eq!(left, 0, "{what}: half a backup was left behind");
        }
    }

    #[tokio::test]
    async fn the_driver_and_its_extensions_are_saved_before_the_install() {
        let root = tempfile::tempdir().unwrap();
        let devices = [
            device("A", Some("oem1.inf"), &["oem2.inf"]),
            device("B", Some("oem1.inf"), &[]),
            device("C", Some("usbport.inf"), &[]),
        ];
        let (installed, result) = attempt(&roomy(), root.path(), &devices).await;
        assert!(installed);
        let id = result.unwrap().backup.unwrap();
        let backups = backups_in(root.path()).unwrap();
        assert_eq!(backups.len(), 1);
        assert_eq!(backups[0].id, id);
        assert!(backups[0].automatic);
        assert_eq!(backups[0].said.as_ref().unwrap().id, "driverBackup.before");
        assert!(backups[0].packages[1].extension);
        let names: Vec<_> = backups[0]
            .packages
            .iter()
            .map(|p| (p.published_name.as_str(), p.devices.len()))
            .collect();
        assert_eq!(names, [("oem1.inf", 2), ("oem2.inf", 1)]);
        assert_eq!(backups[0].packages[0].version.as_deref(), Some("1.0"));
    }

    #[tokio::test]
    async fn a_driver_that_is_part_of_windows_needs_no_backup() {
        for driver in [Some("usbport.inf"), None] {
            let root = tempfile::tempdir().unwrap();
            let store = roomy();
            let (installed, result) =
                attempt(&store, root.path(), &[device("A", driver, &[])]).await;
            assert!(installed);
            assert!(result.unwrap().backup.is_none());
            assert_eq!(store.exports.load(Ordering::SeqCst), 0);
        }
    }

    #[tokio::test]
    async fn a_second_attempt_uses_the_backup_of_the_first() {
        let root = tempfile::tempdir().unwrap();
        let store = roomy();
        let gpu = [device("A", Some("oem1.inf"), &[])];
        let first = attempt(&store, root.path(), &gpu).await.1.unwrap().backup;
        let second = attempt(&store, root.path(), &gpu).await.1.unwrap().backup;
        assert_eq!(first, second);
        assert_eq!(store.exports.load(Ordering::SeqCst), 1);

        // A file is gone: that copy no longer counts.
        let dir = root.path().join(first.clone().unwrap()).join("oem1.inf");
        std::fs::remove_file(dir.join("vendor-oem1.inf")).unwrap();
        let third = attempt(&store, root.path(), &gpu).await.1.unwrap().backup;
        assert_ne!(first, third);
        assert_eq!(store.exports.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn a_copy_others_can_change_does_not_count_as_a_backup() {
        let root = tempfile::tempdir().unwrap();
        let gpu = [device("A", Some("oem1.inf"), &[])];
        attempt(&roomy(), root.path(), &gpu).await.1.unwrap();
        let open = Fake {
            open: true,
            ..roomy()
        };
        let (installed, result) = attempt(&open, root.path(), &gpu).await;
        assert!(!installed);
        assert_eq!(result.unwrap_err().said().id, "driverBackup.notSaved");
        assert_eq!(open.exports.load(Ordering::SeqCst), 1, "it tried a new one");
    }

    #[tokio::test]
    async fn a_manifest_cannot_point_at_files_outside_its_backup() {
        let root = tempfile::tempdir().unwrap();
        let store = roomy();
        let gpu = [device("A", Some("oem1.inf"), &[])];
        let first = attempt(&store, root.path(), &gpu).await.1.unwrap().backup;
        let first = first.unwrap();
        let dir = root.path().join(&first);
        // The very files it needs, one folder further up.
        std::fs::rename(dir.join("oem1.inf"), root.path().join("elsewhere")).unwrap();
        let mut manifest = backups_in(root.path()).unwrap().remove(0);
        for place in ["../elsewhere".to_string(), {
            let elsewhere = root.path().join("elsewhere");
            elsewhere.display().to_string()
        }] {
            manifest.packages[0].directory = place;
            write_manifest(&dir, &manifest).unwrap();
            let hash = store.inf_hash("oem1.inf").unwrap();
            assert!(already_saved(&store, root.path(), &[&hash]).is_none());
            assert!(saved_inf_hash(&dir, &manifest.packages[0]).is_none());
        }
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn without_administrator_rights_nothing_is_installed() {
        if odysync_core::platform::is_elevated() {
            return;
        }
        let refused = install_once_saved(save_for("Driver 2", &[]), |_| async {
            panic!("installed without a backup");
            #[allow(unreachable_code)]
            Ok(())
        });
        let why = refused.await.unwrap_err().said();
        assert_eq!(why.id, "driverBackup.noRights");
    }
}
