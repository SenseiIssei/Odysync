//! Driver-store backup and restore.
//!
//! Updating a driver is the one routine operation that can leave a machine
//! unable to display anything, reach the network, or boot. `ROADMAP.md` is
//! honest that Odysync offers "prevention, not undo" — but for drivers
//! specifically Windows hands us a real undo for free, in `pnputil`, and not
//! using it was a choice worth reversing. This is the piece that makes the
//! hardware half of the tool defensible.
//!
//! ## Why nothing here parses a label
//!
//! `pnputil` output is fully localised. On a German machine `Published Name`
//! reads `Veröffentlichter Name`, and the console code page mangles the umlaut
//! on the way out. Keying on labels would reproduce exactly the defect the
//! winget table parser was rewritten to avoid.
//!
//! So [`parse_enum_drivers`] reads *values*, not labels: an `oem<n>.inf` token
//! is a published name in every locale, any other `*.inf` token in the same
//! record is the original name, and neither contains a character the code page
//! can damage. Export and restore go through exit codes alone.
//!
//! ## What restore can and cannot do
//!
//! Restore re-adds the saved packages to the driver store and asks Windows to
//! install them on matching devices. It is not a forced downgrade: Windows
//! ranks driver packages, and if the newer package is still in the store it may
//! keep winning. [`restore`] looks at the devices afterwards and says which
//! driver won. Removing the newer package is a separate, destructive step,
//! [`remove_newer`], and never happens on its own.
//!
//! ## Two kinds of backup
//!
//! The ones a person asks for, usually of everything, and the ones [`before`]
//! makes of the driver that is about to be replaced. Each kind is cleaned up by
//! its own rule, so a run of updates never pushes out a backup somebody made.
//!
//! ## Where backups lie
//!
//! Restoring installs drivers with administrator rights, so it only takes them
//! from a folder that nobody else can change. Making a backup, of either kind,
//! therefore needs those rights too. Up to 3.2 backups went to the user's
//! folder. They are still listed and never deleted, but not restored from, and
//! they do not count as the backup an update needs.

mod before;
mod in_use;
#[cfg(all(test, windows))]
mod on_a_real_device;
mod restore;

pub use before::{Protected, install_once_saved, save_chosen, save_for};
pub use in_use::{Device, connected, known};
pub use restore::{KeptDriver, RestoreReport, remove_newer, restore};

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use odysync_core::error::Error;
use odysync_core::{Said, proc};
use sha2::{Digest, Sha256};

/// Enumerating the store is a local registry walk; exporting copies files.
const ENUM_TIMEOUT: Duration = Duration::from_secs(120);
/// A full driver-store export is hundreds of megabytes on a laptop with vendor
/// packages installed, so this is generous.
const EXPORT_TIMEOUT: Duration = Duration::from_secs(30 * 60);
/// Restoring re-adds packages one at a time; each may prompt Windows to
/// reinstall a device.
const RESTORE_TIMEOUT: Duration = Duration::from_secs(10 * 60);

/// Name of the manifest written into each backup directory.
const MANIFEST_FILENAME: &str = "odysync-driver-backup.json";

/// How many drivers to keep per device, of those saved before an update.
const KEEP_PER_DEVICE: usize = 2;

/// Above this total, only the newest backup of each device is kept. One NVIDIA
/// display driver alone was measured at 2.9 GB.
const KEEP_BYTES: u64 = 3 * 1024 * 1024 * 1024;

/// `ERROR_NO_MORE_ITEMS`, which `pnputil /add-driver /install` returns when the
/// package was added but **no device needed it** — every matching device
/// already had a driver at least as good.
///
/// This is the normal outcome of restoring a package that is still current,
/// and it is also what happens in the case the module documents at length:
/// Windows ranks driver packages, so if the newer one is still in the store it
/// keeps winning and nothing is installed. Reporting either as a failure would
/// make a working restore look broken, and would train users to ignore the
/// error line that matters.
///
/// Found by running a real restore elevated: the first version of this code
/// reported "Re-added 0 package(s); 1 failed" for an operation that had done
/// exactly what it should.
const ERROR_NO_MORE_ITEMS: i32 = 259;

/// One third-party driver package in the Windows driver store.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriverPackage {
    /// The store's own name for it, e.g. `oem23.inf`. This is what
    /// `pnputil /export-driver` and `/delete-driver` accept.
    pub published_name: String,
    /// The vendor's name for it, e.g. `amdacpbus.inf`. Only for display.
    pub original_name: String,
}

/// A device a saved package was in use on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedDevice {
    /// The device instance id.
    pub id: String,
    pub name: String,
}

/// One package as it was saved into a backup.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackedUpPackage {
    pub published_name: String,
    pub original_name: String,
    /// Directory name inside the backup, always the published name.
    pub directory: String,
    pub file_count: usize,
    pub size_bytes: u64,
    #[serde(default)]
    pub version: Option<String>,
    /// Extends the driver of its devices rather than being it.
    #[serde(default)]
    pub extension: bool,
    /// Empty in backups from before 3.3 and for a driver no device used.
    #[serde(default)]
    pub devices: Vec<SavedDevice>,
}

/// The record written alongside a backup's files.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupManifest {
    /// Directory name and handle for `--to`, e.g. `2026-07-27T14-05-33Z`.
    pub id: String,
    pub created_at: String,
    /// Why the backup was taken, e.g. `"before applying 3 driver updates"`.
    pub reason: String,
    /// The reason in a form that can be translated, if Odysync gave it.
    #[serde(default)]
    pub said: Option<Said>,
    /// Made by Odysync before it installed a driver, not by a person.
    #[serde(default)]
    pub automatic: bool,
    pub packages: Vec<BackedUpPackage>,
    /// Packages that could not be exported, with the reason.
    ///
    /// A partial backup is still worth keeping — one unexportable package
    /// should not discard the other eighty — but it must not be mistaken for a
    /// complete one.
    pub failures: Vec<String>,
    /// Where it lies, if other programs can change it there. Found out when it
    /// is read, whatever the file says.
    #[serde(default, skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub unprotected: Option<PathBuf>,
}

/// Why a backup in `dir` is not restored from, and what the user can do.
fn unprotected(dir: &Path) -> Said {
    Said::new(
        "driverBackup.unprotected",
        "This backup is in {path}, where other programs could change it. Odysync \
         therefore does not install drivers from it. It is kept, and you can still \
         choose that folder for a driver in Device Manager.",
    )
    .with("path", dir.display().to_string())
}

fn needs_admin() -> anyhow::Error {
    let en = "Changing the driver store and its backups needs administrator rights.";
    Error::Said(Said::new("driverBackup.needsAdmin", en)).into()
}

impl BackupManifest {
    /// Why Odysync does not restore from it, if it does not.
    pub fn not_restorable(&self) -> Option<Said> {
        self.unprotected.as_deref().map(unprotected)
    }

    /// Whether every package in the store made it into the backup.
    pub fn is_complete(&self) -> bool {
        self.failures.is_empty()
    }

    pub fn total_size_bytes(&self) -> u64 {
        self.packages.iter().map(|p| p.size_bytes).sum()
    }
}

// ── Parsing ─────────────────────────────────────────────────────────────────

/// Extract the driver packages from `pnputil /enum-drivers` output.
///
/// Records are separated by blank lines. Within a record the published name is
/// the `oem<n>.inf` token and the original name is the other `.inf` token —
/// both are values rather than labels, so this is unaffected by the display
/// language and by the console code page mangling non-ASCII characters.
pub fn parse_enum_drivers(stdout: &str) -> Vec<DriverPackage> {
    let mut out = Vec::new();

    for block in blocks(stdout) {
        let mut published: Option<String> = None;
        let mut original: Option<String> = None;

        for token in inf_tokens(&block) {
            if is_published_name(&token) {
                published.get_or_insert(token);
            } else {
                original.get_or_insert(token);
            }
        }

        if let Some(published_name) = published {
            let original_name = original.unwrap_or_else(|| published_name.clone());
            // The same package cannot legitimately appear twice, and a
            // duplicate would be exported twice into the same directory.
            if !out
                .iter()
                .any(|p: &DriverPackage| p.published_name == published_name)
            {
                out.push(DriverPackage {
                    published_name,
                    original_name,
                });
            }
        }
    }

    out
}

/// Split `pnputil` output into one block per driver package.
///
/// Blocks are separated by a blank line — but `pnputil` is a Windows console
/// program, so its blank line is `\r\n\r\n`. Splitting the raw text on `"\n\n"`
/// finds no match at all, collapsing the entire output into a single block and
/// yielding exactly **one** package. That is not a hypothetical: it read 1
/// package on a machine with 215, and the unit tests missed it because they
/// were written with `\n` line endings and so only ever tested their own
/// assumption. Accumulating lines and breaking on a blank one sidesteps the
/// line-ending question rather than trying to enumerate its forms.
fn blocks(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();

    for line in text.lines() {
        if line.trim().is_empty() {
            if !current.is_empty() {
                out.push(std::mem::take(&mut current));
            }
        } else {
            current.push_str(line);
            current.push('\n');
        }
    }
    if !current.is_empty() {
        out.push(current);
    }

    out
}

/// Every `*.inf` token in `text`, lowercased, in order of appearance.
fn inf_tokens(text: &str) -> Vec<String> {
    text.split(|c: char| c.is_whitespace())
        .map(|w| w.trim_matches(|c: char| c == '(' || c == ')' || c == ',' || c == ':'))
        .filter(|w| w.len() > 4 && w.to_ascii_lowercase().ends_with(".inf"))
        .map(|w| w.to_ascii_lowercase())
        .collect()
}

/// Is this the driver store's own name for a package — `oem23.inf`?
fn is_published_name(name: &str) -> bool {
    let Some(digits) = name
        .strip_prefix("oem")
        .and_then(|rest| rest.strip_suffix(".inf"))
    else {
        return false;
    };
    !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit())
}

// ── Locations ───────────────────────────────────────────────────────────────

/// The folder of the user where backups went up to 3.2.
fn old_root() -> Option<PathBuf> {
    let dirs = directories::ProjectDirs::from("dev", "SenseiIssei", "Odysync")?;
    Some(dirs.data_local_dir().join("driver-backup"))
}

/// Root directory holding every backup, one subdirectory per backup. It may
/// not be there yet.
fn backup_root() -> Result<PathBuf> {
    #[cfg(windows)]
    return Ok(crate::admin_folder::path("Drivers")?);
    #[cfg(not(windows))]
    anyhow::bail!("driver backups are a Windows feature")
}

/// [`backup_root`], made if it is missing.
fn writable_root() -> Result<PathBuf> {
    #[cfg(windows)]
    {
        use crate::admin_folder::{Readers, open};
        if !odysync_core::platform::is_elevated() {
            return Err(needs_admin());
        }
        Ok(open("Drivers", Readers::Everybody)?)
    }
    #[cfg(not(windows))]
    backup_root()
}

/// Whether nobody but administrators can change anything in `dir`.
fn is_protected(dir: &Path) -> bool {
    #[cfg(windows)]
    return crate::admin_folder::all_protected(dir);
    #[cfg(not(windows))]
    {
        let _ = dir;
        false
    }
}

/// Reject a backup id that is not a single plain directory name.
///
/// Ids reach us from the CLI and from the GUI, and they are joined onto the
/// backup root. `..\..\Windows\System32` must not turn a restore into an
/// arbitrary-directory read or a prune into an arbitrary-directory delete.
fn safe_backup_path(root: &Path, id: &str) -> Result<PathBuf> {
    if id.is_empty() {
        anyhow::bail!("backup id is empty");
    }
    if id.contains('/') || id.contains('\\') || id.contains(':') {
        anyhow::bail!("backup id {id:?} contains a path separator");
    }
    let mut components = Path::new(id).components();
    match (components.next(), components.next()) {
        (Some(std::path::Component::Normal(_)), None) => {}
        _ => anyhow::bail!("backup id {id:?} is not a plain directory name"),
    }
    Ok(root.join(id))
}

/// A timestamp usable as a directory name on Windows, where `:` is illegal.
fn backup_id_for(now: jiff::Timestamp) -> String {
    now.strftime("%Y-%m-%dT%H-%M-%SZ").to_string()
}

// ── Enumerate ───────────────────────────────────────────────────────────────

/// Every third-party driver package currently in the store.
///
/// Works unelevated.
pub async fn list_packages() -> Result<Vec<DriverPackage>> {
    if !cfg!(windows) {
        return Ok(Vec::new());
    }
    let out = proc::run("pnputil", &["/enum-drivers"], ENUM_TIMEOUT).await?;
    Ok(parse_enum_drivers(&out.stdout))
}

// ── Backup ──────────────────────────────────────────────────────────────────

/// Export every third-party driver package into a fresh backup directory.
///
/// Each package gets its own subdirectory named after its published name.
/// `pnputil /export-driver` writes a single package's files *flat* into the
/// target directory, so exporting several into one directory would let two
/// packages overwrite each other's files.
///
/// Requires elevation, because the backup goes where only administrators can
/// change it.
pub async fn create_backup(reason: &str) -> Result<BackupManifest> {
    let packages = list_packages().await?;
    create_backup_of(reason, &packages).await
}

/// [`create_backup`] over a caller-supplied package list.
pub async fn create_backup_of(reason: &str, packages: &[DriverPackage]) -> Result<BackupManifest> {
    let root = writable_root()?;
    let (id, dir) = new_backup_dir(&root)?;
    // Only for the report of a later restore, so not knowing is no reason to
    // go without a backup.
    let devices = in_use::known().await.unwrap_or_default();

    let mut saved = Vec::new();
    let mut failures = Vec::new();
    for package in packages {
        match export(package, &dir).await {
            Ok(mut done) => {
                let name = Some(&package.published_name);
                let main = devices.iter().find(|d| d.driver.as_ref() == name);
                done.version = main.and_then(|d| d.version.clone());
                done.devices = devices
                    .iter()
                    .filter(|d| d.packages().any(|p| p == package.published_name))
                    .map(|d| SavedDevice {
                        id: d.instance_id.clone(),
                        name: d.name.clone(),
                    })
                    .collect();
                done.extension = main.is_none() && !done.devices.is_empty();
                saved.push(done);
            }
            Err(why) => failures.push(format!("{}: {why}", package.published_name)),
        }
    }

    let manifest = BackupManifest {
        id: id.clone(),
        created_at: jiff::Timestamp::now().to_string(),
        reason: reason.to_string(),
        said: None,
        automatic: false,
        packages: saved,
        failures,
        unprotected: None,
    };

    write_manifest(&dir, &manifest)?;
    if let Err(e) = check_protected(&dir) {
        // Better now than when it is needed.
        let _ = std::fs::remove_dir_all(&dir);
        return Err(e);
    }

    tracing::info!(
        id = %manifest.id,
        packages = manifest.packages.len(),
        failed = manifest.failures.len(),
        size = manifest.total_size_bytes(),
        "driver backup written"
    );

    Ok(manifest)
}

/// A fresh directory for a backup, and its id.
fn new_backup_dir(root: &Path) -> Result<(String, PathBuf)> {
    let time = backup_id_for(jiff::Timestamp::now());
    // Two drivers in one second are possible, two backups in one folder not.
    for n in 1..100 {
        let id = match n {
            1 => time.clone(),
            n => format!("{time}-{n:02}"),
        };
        let dir = safe_backup_path(root, &id)?;
        match std::fs::create_dir(&dir) {
            Ok(()) => return Ok((id, dir)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.into()),
        }
    }
    anyhow::bail!("too many driver backups at {time}")
}

fn write_manifest(dir: &Path, manifest: &BackupManifest) -> Result<()> {
    let text = serde_json::to_string_pretty(manifest)?;
    Ok(std::fs::write(dir.join(MANIFEST_FILENAME), text)?)
}

fn check_protected(dir: &Path) -> Result<()> {
    if is_protected(dir) {
        return Ok(());
    }
    anyhow::bail!(
        "the backup in {} could be changed by other programs, so it cannot be restored",
        dir.display()
    )
}

/// Backup `id` and the folder it lies in, if it may be restored from.
///
/// The only way to a backup whose drivers are installed or take the place of
/// others. The folder is checked before anything in it is read.
fn open_restorable(id: &str) -> Result<(PathBuf, BackupManifest)> {
    let dir = restorable(&backup_root()?, old_root().as_deref(), id)?;
    let text = std::fs::read_to_string(dir.join(MANIFEST_FILENAME))
        .map_err(|e| anyhow::anyhow!("no driver backup {id:?}: {e}"))?;
    Ok((dir, serde_json::from_str(&text)?))
}

/// The directory of backup `id`, if it may be restored from.
fn restorable(root: &Path, old: Option<&Path>, id: &str) -> Result<PathBuf> {
    let dir = safe_backup_path(root, id)?;
    if dir.is_dir() {
        if !is_protected(&dir) {
            return Err(Error::Said(unprotected(&dir)).into());
        }
        return Ok(dir);
    }
    if let Some(old) = old {
        let dir = safe_backup_path(old, id)?;
        if dir.is_dir() {
            return Err(Error::Said(unprotected(&dir)).into());
        }
    }
    anyhow::bail!("no driver backup {id:?}")
}

/// Export one package into a folder of its own below `backup`. Leaves nothing
/// behind when it fails.
async fn export(package: &DriverPackage, backup: &Path) -> Result<BackedUpPackage, String> {
    // The published name is `oem<n>.inf` and nothing else — `is_published_name`
    // enforced that — so it cannot escape the backup directory.
    let target = backup.join(&package.published_name);
    std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
    let to = target.display().to_string();
    let args = ["/export-driver", &package.published_name, &to];
    let why = match proc::run("pnputil", &args, EXPORT_TIMEOUT).await {
        Ok(out) if out.success() => {
            let (file_count, size_bytes) = measure_dir(&target);
            // An export that reports success but wrote nothing is a failed
            // export wearing a zero exit code. Counting the files is the only
            // way to tell, and a backup entry that restores nothing is worse
            // than an honest failure.
            if file_count > 0 {
                return Ok(BackedUpPackage {
                    published_name: package.published_name.clone(),
                    original_name: package.original_name.clone(),
                    directory: package.published_name.clone(),
                    file_count,
                    size_bytes,
                    ..BackedUpPackage::default()
                });
            }
            "exported no files".to_string()
        }
        Ok(out) => format!("failed with exit code {}", out.code),
        Err(e) => e.to_string(),
    };
    let _ = std::fs::remove_dir_all(&target);
    Err(why)
}

/// What tells one driver package from another: the content of its INF.
fn hash_file(path: &Path) -> Option<String> {
    std::fs::read(path).ok().map(|bytes| hash_bytes(&bytes))
}

fn hash_bytes(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// [`hash_file`] of the INF in a backup.
fn saved_inf_hash(backup: &Path, package: &BackedUpPackage) -> Option<String> {
    let dir = safe_backup_path(backup, &package.directory).ok()?;
    hash_file(&safe_backup_path(&dir, &package.original_name).ok()?)
}

/// File count and total size under `dir`, recursively. Never fails.
fn measure_dir(dir: &Path) -> (usize, u64) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return (0, 0);
    };

    let mut count = 0;
    let mut size = 0;
    for entry in entries.flatten() {
        match entry.metadata() {
            Ok(m) if m.is_file() => {
                count += 1;
                size += m.len();
            }
            Ok(m) if m.is_dir() => {
                let (c, s) = measure_dir(&entry.path());
                count += c;
                size += s;
            }
            _ => {}
        }
    }
    (count, size)
}

// ── List, restore, prune ────────────────────────────────────────────────────

/// Every backup on disk, newest first.
///
/// A directory without a readable manifest is skipped rather than erroring:
/// one corrupt backup must not hide the others, which are the ones the user
/// needs when something has already gone wrong.
///
/// Those in the user's folder are among them, marked as
/// [`unprotected`](BackupManifest::unprotected).
pub fn list_backups() -> Result<Vec<BackupManifest>> {
    if !cfg!(windows) {
        return Ok(Vec::new());
    }
    let mut out = backups_in(&backup_root()?)?;
    if let Some(old) = old_root() {
        for mut backup in backups_in(&old)? {
            if let Ok(dir) = safe_backup_path(&old, &backup.id) {
                backup.unprotected = Some(dir);
                out.push(backup);
            }
        }
    }
    out.sort_by(|a, b| b.id.cmp(&a.id));
    Ok(out)
}

/// The backups in `root`, newest first. None if it is not there.
fn backups_in(root: &Path) -> Result<Vec<BackupManifest>> {
    let mut out = Vec::new();
    let entries = match std::fs::read_dir(root) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(out),
        Err(e) => return Err(e.into()),
    };

    for entry in entries.flatten() {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if !entry.path().is_dir() {
            continue;
        }
        let manifest_path = entry.path().join(MANIFEST_FILENAME);
        match std::fs::read_to_string(&manifest_path) {
            Ok(text) => match serde_json::from_str::<BackupManifest>(&text) {
                // The folder it was found in names it, not the file: the id is
                // what a restore or a removal is given.
                Ok(m) => out.push(BackupManifest { id: name, ..m }),
                Err(e) => tracing::warn!(path = %manifest_path.display(), error = %e,
                    "skipping a driver backup with an unreadable manifest"),
            },
            Err(e) => tracing::warn!(path = %manifest_path.display(), error = %e,
                "skipping a driver backup with no manifest"),
        }
    }
    // Ids are `%Y-%m-%dT%H-%M-%SZ`, which sorts lexicographically by time.
    out.sort_by(|a, b| b.id.cmp(&a.id));
    Ok(out)
}

/// Delete all but the `keep` newest backups that a person made. Returns how
/// many were removed.
///
/// A full driver-store export runs to gigabytes, so keeping every one would
/// quietly fill the disk of the machine we are meant to be looking after. The
/// ones made before an update have a rule of their own, see [`superseded`].
/// Backups in the user's folder are neither counted nor removed.
pub fn prune(keep: usize) -> Result<usize> {
    let root = backup_root()?;
    let elevated = odysync_core::platform::is_elevated();
    if !elevated && !beyond(&backups_in(&root)?, keep).is_empty() {
        return Err(needs_admin());
    }
    prune_in(&root, keep)
}

fn prune_in(root: &Path, keep: usize) -> Result<usize> {
    let backups = backups_in(root)?;
    Ok(remove(root, beyond(&backups, keep).into_iter()))
}

/// The ids of a person's own backups after the `keep` newest.
fn beyond(newest_first: &[BackupManifest], keep: usize) -> Vec<&str> {
    newest_first
        .iter()
        .filter(|b| !b.automatic)
        .skip(keep)
        .map(|b| b.id.as_str())
        .collect()
}

fn remove<'a>(root: &Path, ids: impl Iterator<Item = &'a str>) -> usize {
    let mut removed = 0;
    for id in ids {
        let gone = safe_backup_path(root, id).and_then(|dir| Ok(std::fs::remove_dir_all(dir)?));
        match gone {
            Ok(()) => removed += 1,
            Err(e) => tracing::warn!(id, error = %e, "could not remove an old driver backup"),
        }
    }
    removed
}

/// Which automatic backups are no longer needed. `newest_first` as from
/// [`list_backups`].
///
/// Two per device, and only one as soon as all of them together are over
/// `limit`. The newest of a device is never given up for space: it is the one
/// that gets the machine back.
fn superseded(newest_first: &[BackupManifest], limit: u64) -> Vec<&str> {
    let mut seen: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    let mut ranked: Vec<(usize, &BackupManifest)> = Vec::new();
    for backup in newest_first.iter().filter(|b| b.automatic) {
        let mut devices: Vec<&str> = backup
            .packages
            .iter()
            .flat_map(|p| p.devices.iter().map(|d| d.id.as_str()))
            .collect();
        devices.sort_unstable();
        devices.dedup();
        // 0 for the newest of at least one device.
        let rank = devices.iter().map(|d| seen.get(d).copied().unwrap_or(0));
        ranked.push((rank.min().unwrap_or(usize::MAX), backup));
        for device in devices {
            *seen.entry(device).or_default() += 1;
        }
    }
    let size = |of: &dyn Fn(usize) -> bool| -> u64 {
        let kept = ranked.iter().filter(|(rank, _)| of(*rank));
        kept.map(|(_, b)| b.total_size_bytes()).sum()
    };
    let mut total = size(&|rank| rank == 0);
    ranked
        .iter()
        .filter(|(rank, backup)| {
            if *rank == 0 {
                return false;
            }
            let more = backup.total_size_bytes();
            let keep = *rank < KEEP_PER_DEVICE && total.saturating_add(more) <= limit;
            if keep {
                total += more;
            }
            !keep
        })
        .map(|(_, backup)| backup.id.as_str())
        .collect()
}

/// Remove what [`superseded`] names. Failing to is no reason to stop anything.
fn remove_superseded(root: &Path) {
    if let Ok(backups) = backups_in(root) {
        remove(root, superseded(&backups, KEEP_BYTES).into_iter());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Real `pnputil /enum-drivers` output from a German Windows 11 machine,
    /// including the code-page damage the console does to the umlauts. The
    /// point of the test is that none of that matters.
    const GERMAN_OUTPUT: &str = "Microsoft-PnP-Hilfsprogramm\n\n\
         Ver\u{fffd}ffentlichter Name:     oem23.inf\n\
         Originalname:      amdacpbus.inf\n\
         Anbietername:      AMD\n\
         Klassenname:         System\n\
         Klassen-GUID:         {4d36e97d-e325-11ce-bfc1-08002be10318}\n\
         Treiberversion:     05/09/2023 6.0.0.71\n\n\
         Ver\u{fffd}ffentlichter Name:     oem51.inf\n\
         Originalname:      amdacpbusext.inf\n\
         Anbietername:      AMD\n\
         Klassenname:         Extension\n\n\
         Ver\u{fffd}ffentlichter Name:     oem11.inf\n\
         Originalname:      amdafd.inf\n\
         Anbietername:      AMD\n";

    const ENGLISH_OUTPUT: &str = "Microsoft PnP Utility\n\n\
         Published Name:     oem23.inf\n\
         Original Name:      amdacpbus.inf\n\
         Provider Name:      AMD\n\
         Class Name:         System\n\n\
         Published Name:     oem51.inf\n\
         Original Name:      amdacpbusext.inf\n\
         Provider Name:      AMD\n";

    /// `pnputil` is a Windows console program: its blank line is `\r\n\r\n`.
    /// Every parser test runs against both line endings, because the version
    /// of this parser that split on `"\n\n"` passed the LF-only tests and then
    /// read 1 package on a machine with 215.
    fn crlf(text: &str) -> String {
        text.replace('\n', "\r\n")
    }

    #[test]
    fn crlf_output_parses_the_same_as_lf() {
        let lf = parse_enum_drivers(ENGLISH_OUTPUT);
        let crlf_parsed = parse_enum_drivers(&crlf(ENGLISH_OUTPUT));
        assert_eq!(lf.len(), 2);
        assert_eq!(crlf_parsed, lf, "CRLF output parsed differently");
    }

    #[test]
    fn every_record_is_found_not_just_the_first() {
        // The collapse-to-one-block failure mode yields exactly one package
        // regardless of how many are present, so a count is the assertion that
        // catches it.
        for text in [GERMAN_OUTPUT.to_string(), crlf(GERMAN_OUTPUT)] {
            assert_eq!(parse_enum_drivers(&text).len(), 3, "records were merged");
        }
    }

    #[test]
    fn parses_localised_output_identically_to_english() {
        let de = parse_enum_drivers(GERMAN_OUTPUT);
        let en = parse_enum_drivers(ENGLISH_OUTPUT);

        assert_eq!(de.len(), 3);
        assert_eq!(en.len(), 2);
        // The first two records are the same packages in both languages.
        assert_eq!(de[0], en[0]);
        assert_eq!(de[1], en[1]);
    }

    #[test]
    fn reads_the_published_and_original_names() {
        let packages = parse_enum_drivers(ENGLISH_OUTPUT);
        assert_eq!(packages[0].published_name, "oem23.inf");
        assert_eq!(packages[0].original_name, "amdacpbus.inf");
    }

    #[test]
    fn the_banner_line_does_not_become_a_package() {
        // "Microsoft PnP Utility" is its own block before the first record and
        // contains no .inf token, so it must produce nothing.
        assert!(parse_enum_drivers("Microsoft PnP Utility\n\n").is_empty());
        assert!(parse_enum_drivers("").is_empty());
    }

    #[test]
    fn a_record_without_a_published_name_is_skipped() {
        // Not every block pnputil emits is a driver package; one without an
        // oem<n>.inf token cannot be exported and must not be listed.
        let text = "Published Name:\nOriginal Name:      loose.inf\n";
        assert!(parse_enum_drivers(text).is_empty());
    }

    #[test]
    fn duplicate_packages_are_collapsed() {
        for text in [
            format!("{ENGLISH_OUTPUT}\n{ENGLISH_OUTPUT}"),
            crlf(&format!("{ENGLISH_OUTPUT}\n{ENGLISH_OUTPUT}")),
        ] {
            let packages = parse_enum_drivers(&text);
            assert_eq!(packages.len(), 2, "a duplicate would be exported twice");
        }
    }

    #[test]
    fn only_oem_numbered_names_count_as_published() {
        assert!(is_published_name("oem23.inf"));
        assert!(is_published_name("oem0.inf"));
        assert!(!is_published_name("oem.inf"));
        assert!(!is_published_name("oemabc.inf"));
        assert!(!is_published_name("amdacpbus.inf"));
        assert!(!is_published_name("myoem23.inf"));
    }

    #[test]
    fn published_names_cannot_escape_the_backup_directory() {
        // Directory names come from `published_name`, so the shape check is
        // what keeps a hostile enum output from writing outside the backup.
        for hostile in [
            "../oem1.inf",
            "..\\oem1.inf",
            "oem1.inf/../..",
            "C:\\oem1.inf",
        ] {
            assert!(!is_published_name(hostile), "accepted {hostile:?}");
        }
    }

    #[test]
    fn a_backup_id_must_be_a_plain_directory_name() {
        let root = Path::new("C:\\backups");
        assert!(safe_backup_path(root, "2026-07-27T14-05-33Z").is_ok());
        for hostile in ["..", "../etc", "..\\Windows", "C:\\Windows", "a/b", ""] {
            assert!(
                safe_backup_path(root, hostile).is_err(),
                "accepted {hostile:?}"
            );
        }
    }

    #[test]
    fn the_backup_id_is_a_legal_windows_directory_name() {
        let ts: jiff::Timestamp = "2026-07-27T14:05:33Z".parse().unwrap();
        let id = backup_id_for(ts);
        assert_eq!(id, "2026-07-27T14-05-33Z");
        // `:` is illegal in a Windows path component, which is the whole
        // reason this is not just an RFC 3339 string.
        assert!(!id.contains(':'));
    }

    #[test]
    fn backup_ids_sort_newest_first_lexicographically() {
        let mut ids = [
            "2026-07-27T14-05-33Z",
            "2026-07-27T09-00-00Z",
            "2025-12-31T23-59-59Z",
        ];
        ids.sort_by(|a, b| b.cmp(a));
        assert_eq!(ids[0], "2026-07-27T14-05-33Z");
        assert_eq!(ids[2], "2025-12-31T23-59-59Z");
    }

    #[test]
    fn the_no_more_items_code_is_the_documented_one() {
        // ERROR_NO_MORE_ITEMS. Named rather than inlined so the next person
        // does not have to look up what 259 meant.
        assert_eq!(ERROR_NO_MORE_ITEMS, 259);
    }

    #[test]
    fn a_manifest_with_failures_is_not_complete() {
        let mut m = BackupManifest {
            id: "x".into(),
            created_at: "x".into(),
            reason: "test".into(),
            said: None,
            automatic: false,
            packages: Vec::new(),
            failures: Vec::new(),
            unprotected: None,
        };
        assert!(m.is_complete());
        m.failures.push("oem1.inf: denied".into());
        assert!(!m.is_complete());
    }

    #[test]
    fn a_manifest_round_trips_through_json() {
        let m = BackupManifest {
            id: "2026-07-27T14-05-33Z".into(),
            created_at: "2026-07-27T14:05:33Z".into(),
            reason: "before applying 3 driver updates".into(),
            said: None,
            automatic: false,
            packages: vec![BackedUpPackage {
                published_name: "oem23.inf".into(),
                original_name: "amdacpbus.inf".into(),
                directory: "oem23.inf".into(),
                file_count: 10,
                size_bytes: 4096,
                ..BackedUpPackage::default()
            }],
            failures: vec!["oem9.inf: denied".into()],
            unprotected: None,
        };
        let text = serde_json::to_string(&m).unwrap();
        let back: BackupManifest = serde_json::from_str(&text).unwrap();
        assert_eq!(back.id, m.id);
        assert_eq!(back.packages.len(), 1);
        assert_eq!(back.total_size_bytes(), 4096);
        assert!(!back.is_complete());
    }

    /// Backups are what somebody needs on a bad day, also after an update.
    #[test]
    fn a_manifest_from_an_older_version_is_still_read() {
        let old = r#"{"id":"2026-07-27T14-05-33Z","created_at":"x","reason":"manual","packages":[
            {"published_name":"oem1.inf","original_name":"a.inf","directory":"oem1.inf",
             "file_count":1,"size_bytes":5}],"failures":[]}"#;
        let read: BackupManifest = serde_json::from_str(old).unwrap();
        assert!(!read.automatic, "a person made it");
        assert!(read.packages[0].devices.is_empty());
    }

    fn backup(id: &str, automatic: bool, size_bytes: u64, devices: &[&str]) -> BackupManifest {
        BackupManifest {
            id: id.into(),
            created_at: String::new(),
            reason: String::new(),
            said: None,
            automatic,
            packages: vec![BackedUpPackage {
                size_bytes,
                devices: devices
                    .iter()
                    .map(|d| SavedDevice {
                        id: d.to_string(),
                        name: String::new(),
                    })
                    .collect(),
                ..BackedUpPackage::default()
            }],
            failures: Vec::new(),
            unprotected: None,
        }
    }

    #[test]
    fn two_backups_per_device_are_kept_and_a_persons_own_never_counted() {
        let all = [
            backup("6", true, 1, &["gpu"]),
            backup("5", false, 1, &["gpu", "net"]),
            backup("4", true, 1, &["gpu"]),
            backup("3", true, 1, &["gpu"]),
            backup("2", true, 1, &["net"]),
            backup("1", true, 1, &["gpu"]),
        ];
        assert_eq!(superseded(&all, 100), ["3", "1"]);
    }

    #[test]
    fn the_limit_takes_older_backups_but_never_the_last_one_of_a_device() {
        let all = [
            backup("4", true, 90, &["gpu"]),
            backup("3", true, 90, &["gpu"]),
            backup("2", true, 20, &["net"]),
            backup("1", true, 5, &["net"]),
        ];
        assert_eq!(superseded(&all, 100), ["3", "1"]);
        assert_eq!(superseded(&all, 120), ["3"]);
    }

    #[test]
    fn two_backups_in_one_second_do_not_share_a_folder() {
        let root = tempfile::tempdir().unwrap();
        let (first, _) = new_backup_dir(root.path()).unwrap();
        let (second, dir) = new_backup_dir(root.path()).unwrap();
        assert_ne!(first, second);
        assert!(second > first, "the later one sorts as the newer one");
        assert!(dir.is_dir());
    }

    /// A backup as it lies on disk.
    #[cfg(windows)]
    fn on_disk(root: &Path, id: &str) -> PathBuf {
        let manifest = BackupManifest {
            id: id.into(),
            created_at: "2026-12-01T10:00:00Z".into(),
            reason: "test".into(),
            said: None,
            automatic: false,
            packages: Vec::new(),
            failures: Vec::new(),
            unprotected: None,
        };
        let dir = root.join(id);
        std::fs::create_dir_all(&dir).unwrap();
        let text = serde_json::to_string(&manifest).unwrap();
        std::fs::write(dir.join(MANIFEST_FILENAME), text).unwrap();
        dir
    }

    #[cfg(windows)]
    fn refusal(result: Result<PathBuf>) -> Said {
        match result.unwrap_err().downcast::<Error>().unwrap() {
            Error::Said(said) => said,
            other => panic!("{other:?}"),
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_backup_in_the_users_folder_is_kept_but_not_restored() {
        let (new, old) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let dir = on_disk(old.path(), "2026-12-01T10-00-00Z");

        let why = refusal(restorable(
            new.path(),
            Some(old.path()),
            "2026-12-01T10-00-00Z",
        ));
        assert_eq!(why.id, "driverBackup.unprotected");
        assert!(why.en.contains(&dir.display().to_string()), "{}", why.en);
        assert!(dir.join(MANIFEST_FILENAME).is_file());

        let missing = restorable(new.path(), Some(old.path()), "2026-12-02T10-00-00Z");
        assert!(
            missing
                .unwrap_err()
                .to_string()
                .contains("no driver backup")
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_backup_others_can_change_is_refused_wherever_it_lies() {
        if odysync_core::platform::is_elevated() {
            // Then what a test makes can belong to administrators alone.
            return;
        }
        let root = tempfile::tempdir().unwrap();
        on_disk(root.path(), "2026-12-01T10-00-00Z");
        let why = refusal(restorable(root.path(), None, "2026-12-01T10-00-00Z"));
        assert_eq!(why.id, "driverBackup.unprotected");
    }

    #[cfg(windows)]
    #[test]
    fn a_backup_cannot_claim_to_be_protected_or_not() {
        let text = r#"{"id":"x","created_at":"","reason":"","packages":[],"failures":[],
            "unprotected":"C:\\elsewhere"}"#;
        let read: BackupManifest = serde_json::from_str(text).unwrap();
        assert_eq!(read.unprotected, None);
    }

    #[cfg(windows)]
    #[test]
    fn pruning_keeps_the_newest() {
        let root = tempfile::tempdir().unwrap();
        for day in 1..=4 {
            on_disk(root.path(), &format!("2026-12-0{day}T10-00-00Z"));
        }
        assert_eq!(prune_in(root.path(), 2).unwrap(), 2);
        let mut left: Vec<_> = backups_in(root.path()).unwrap();
        left.sort_by(|a, b| a.id.cmp(&b.id));
        let ids: Vec<_> = left.iter().map(|b| b.id.as_str()).collect();
        assert_eq!(ids, ["2026-12-03T10-00-00Z", "2026-12-04T10-00-00Z"]);
        assert_eq!(prune_in(&root.path().join("missing"), 1).unwrap(), 0);
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn without_administrator_rights_no_backup_is_made() {
        if odysync_core::platform::is_elevated() {
            return;
        }
        // Refused before anything is exported.
        let e = create_backup_of("test", &[]).await.unwrap_err();
        assert!(
            matches!(e.downcast::<Error>(), Ok(Error::Said(s)) if s.id == "driverBackup.needsAdmin")
        );
    }
}
