//! Disk cleanup: measure first, then remove only what was asked for.
//!
//! The rules and the model live in [`odysync_core::cleanup`], which is pure and
//! tested on every platform. This module is the part that touches the disk, and
//! it is deliberately dull: a declarative table of targets, a directory walk
//! that measures, and a delete that refuses anything the table did not name.
//!
//! ## The shape of the safety argument
//!
//! Every path removed here has to satisfy three separate checks, and they are
//! independent on purpose — a mistake in one is caught by the next:
//!
//! 1. The category's roots are built from what Windows and the environment
//!    name, then filtered through [`is_safe_cleanup_root`]. An unset `%LOCALAPPDATA%` turning a
//!    root into `\Temp` is dropped here rather than acted on.
//! 2. The walk never follows a directory symlink, so a junction inside a cache
//!    cannot lead the delete somewhere else. A root that is itself reached
//!    through one is skipped.
//! 3. Every individual path is re-checked with [`is_within`] immediately before
//!    removal, against the root it was found under.
//!
//! Working files get time on top of that: an entry of the temporary folders or
//! of Windows Update's downloads stays while anything in it is younger than
//! [`CleanupCategory::min_age`], and all of it stays while a restart is pending.
//!
//! ## With administrator rights
//!
//! The user's own folders, and the variables that name them, can be changed by
//! every program of that user, also between a check and the removal. So a
//! process that has more rights than those programs leaves them alone and
//! cleans only folders of the computer that nobody else can put something in
//! the place of. See [`Reach`].
//!
//! ## What is not here
//!
//! No registry writes, no memory optimiser, no TCP tuning — see "What Odysync deliberately does not do" in README.md.
//! `Windows.old` is measured and reported but never deleted: it is owned by
//! TrustedInstaller, and a half-working reimplementation of Disk Cleanup that
//! fails partway through is worse than sending the user to the tool that works.

mod caches;
mod walk;
pub(crate) use walk::threads as walk_threads;

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use odysync_core::cleanup::{
    CleanupCategory, CleanupFinding, CleanupOutcome, is_safe_cleanup_root, is_within,
    looks_like_temp_dir,
};
use odysync_core::error::Result;
use odysync_core::said::Said;

pub use caches::is_known_part;

/// DISM's component cleanup genuinely takes several minutes on a machine that
/// has been servicing itself for years.
#[cfg(windows)]
const DISM_TIMEOUT: Duration = Duration::from_secs(45 * 60);

/// How the contents of a target are identified.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Strategy {
    /// Everything under the root.
    Contents,
    /// Only entries whose file name starts with one of these prefixes.
    ///
    /// The thumbnail cache shares `%LOCALAPPDATA%\Microsoft\Windows\Explorer`
    /// with other Explorer state, so clearing the whole directory would take
    /// more than was asked for.
    Prefixed(&'static [&'static str]),
    /// Only files whose name ends with one of these suffixes, matched without
    /// regard to case. Directories never match, so the walk does not descend.
    ///
    /// Explorer's recent-items folder keeps the jump lists — which hold the
    /// user's *pinned* items — in subdirectories next to the `.lnk` files;
    /// only the latter are the recently-opened list.
    Suffixed(&'static [&'static str]),
    /// Everything except entries with these names (exact, case-insensitive).
    ///
    /// `~/.cache` holds the thumbnail and browser caches, which are their own
    /// categories; counting them again here would double the total.
    Except(&'static [&'static str]),
}

/// One directory a category draws from.
#[derive(Debug, Clone)]
pub struct Target {
    pub category: CleanupCategory,
    pub root: PathBuf,
    pub strategy: Strategy,
}

/// Read an environment variable into a path, or `None` when it is unset.
///
/// Returning `None` rather than an empty path matters: joining onto an empty
/// path silently produces a root-relative one, which is how `%LOCALAPPDATA%`
/// being unset turns a cache path into `\Temp`.
fn env_path(name: &str) -> Option<PathBuf> {
    let value = std::env::var(name).ok()?;
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(PathBuf::from(trimmed))
    }
}

/// The Windows directory. Asked of Windows: `%SystemRoot%` can be set per user.
fn windows_dir() -> PathBuf {
    #[cfg(windows)]
    if let Some(system) = odysync_core::proc::system_directory()
        && let Some(windows) = system.parent()
    {
        return windows.to_path_buf();
    }
    PathBuf::from(r"C:\Windows")
}

/// Whose folders may be cleaned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reach {
    /// The user's own and the computer's, as far as the rights go.
    Everything,
    /// Only the computer's: this process has more rights than the programs
    /// that can change the user's folders.
    ComputerOnly,
}

impl Reach {
    fn now() -> Self {
        #[cfg(windows)]
        if odysync_core::platform::has_rights_the_user_lacks() {
            return Self::ComputerOnly;
        }
        Self::Everything
    }

    /// Why (part of) `category` is left alone, if it is.
    fn left_out(self, category: CleanupCategory) -> Option<Said> {
        use CleanupCategory::*;
        let has_own_folders = matches!(
            category,
            TempFiles
                | ThumbnailCache
                | RecentItems
                | RecycleBin
                | ErrorReports
                | CrashDumps
                | BrowserCache
                | ShaderCache
                | AppCaches
        );
        (self == Self::ComputerOnly && has_own_folders).then(own_folders)
    }
}

/// Why something in the user's folders is left as it is.
pub(crate) fn own_folders() -> Said {
    Said::new(
        "cleanup.note.ownFolders",
        "Your own folders are left alone while Odysync runs with administrator \
         rights. Start it normally to clean them.",
    )
}

/// Whether nobody but administrators can put something else in the place of
/// `path` or of a folder on the way there.
#[cfg(windows)]
pub(crate) fn stays_in_place(path: &Path) -> bool {
    use odysync_core::protected::{REPLACE, only_administrators_have};
    path.ancestors()
        .all(|p| only_administrators_have(p, REPLACE))
}

/// Where Windows keeps error reports of programs that run for everybody.
#[cfg(windows)]
fn shared_error_reports(reach: Reach) -> Option<PathBuf> {
    use windows::Win32::UI::Shell::FOLDERID_ProgramData;
    let data = crate::direct::private_dir::known_folder(&FOLDERID_ProgramData).ok()?;
    let reports = data.join(r"Microsoft\Windows\WER");
    (reach == Reach::Everything || stays_in_place(&reports)).then_some(reports)
}

#[cfg(not(windows))]
fn shared_error_reports(_reach: Reach) -> Option<PathBuf> {
    None
}

/// Every target on this machine, already filtered for root safety.
///
/// A root that does not exist is kept — measuring reports zero for it, which
/// is correct and keeps the table declarative. A root that is *unsafe* is
/// dropped and logged, because that indicates the environment lied to us.
pub fn targets() -> Vec<Target> {
    targets_for(Reach::now())
}

fn targets_for(reach: Reach) -> Vec<Target> {
    let mut out = if cfg!(windows) {
        windows_targets(reach)
    } else {
        unix_targets()
    };
    // Collapse duplicate roots — `%TEMP%` and `%TMP%` normally point at the
    // same place, and measuring it twice would double the reported total.
    out.sort_by(|a, b| a.root.cmp(&b.root));
    out.dedup_by(|a, b| a.category == b.category && a.root == b.root);
    out
}

/// Keep `root` only if the root-safety rule accepts it.
fn push_target(
    out: &mut Vec<Target>,
    category: CleanupCategory,
    root: PathBuf,
    strategy: Strategy,
) {
    if is_safe_cleanup_root(&root) {
        out.push(Target {
            category,
            root,
            strategy,
        });
    } else {
        tracing::warn!(
            category = category.id(),
            root = %root.display(),
            "refusing an unsafe cleanup root; the environment may be incomplete"
        );
    }
}

/// The per-user directories macOS and Linux keep caches and trash in.
///
/// Everything here is inside the user's home (or, for `$TMPDIR` on macOS,
/// the per-user folder under `/var/folders`). Nothing needs root, and
/// nothing outside the user's own files is ever a target.
fn unix_targets() -> Vec<Target> {
    let mut out: Vec<Target> = Vec::new();
    let Some(home) = env_path("HOME") else {
        return out;
    };

    if cfg!(target_os = "macos") {
        // `$TMPDIR` is per-user on macOS (`/var/folders/.../T`), unlike `/tmp`.
        if let Some(tmp) = env_path("TMPDIR") {
            push_target(
                &mut out,
                CleanupCategory::TempFiles,
                tmp,
                Strategy::Contents,
            );
        }
        push_target(
            &mut out,
            CleanupCategory::RecycleBin,
            home.join(".Trash"),
            Strategy::Contents,
        );
        push_target(
            &mut out,
            CleanupCategory::ErrorReports,
            home.join("Library").join("Logs").join("DiagnosticReports"),
            Strategy::Contents,
        );
        push_target(
            &mut out,
            CleanupCategory::AppCaches,
            home.join("Library").join("Caches"),
            // Browser caches are their own category.
            Strategy::Except(&[
                "google",
                "firefox",
                "microsoft edge",
                "com.microsoft.edgemac",
            ]),
        );
    } else {
        let data = env_path("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local").join("share"));
        let cache = env_path("XDG_CACHE_HOME").unwrap_or_else(|| home.join(".cache"));
        // Both halves of the freedesktop.org trash: the files and the
        // `.trashinfo` records that describe them.
        push_target(
            &mut out,
            CleanupCategory::RecycleBin,
            data.join("Trash").join("files"),
            Strategy::Contents,
        );
        push_target(
            &mut out,
            CleanupCategory::RecycleBin,
            data.join("Trash").join("info"),
            Strategy::Contents,
        );
        push_target(
            &mut out,
            CleanupCategory::ThumbnailCache,
            cache.join("thumbnails"),
            Strategy::Contents,
        );
        push_target(
            &mut out,
            CleanupCategory::RecentItems,
            data.clone(),
            Strategy::Prefixed(&["recently-used.xbel"]),
        );
        push_target(
            &mut out,
            CleanupCategory::AppCaches,
            cache,
            Strategy::Except(&[
                "thumbnails",
                "google-chrome",
                "chromium",
                "microsoft-edge",
                "mozilla",
            ]),
        );
    }
    out
}

fn windows_targets(reach: Reach) -> Vec<Target> {
    let mut out: Vec<Target> = Vec::new();
    let mut push = |category, root: PathBuf, strategy| {
        if is_safe_cleanup_root(&root) {
            out.push(Target {
                category,
                root,
                strategy,
            });
        } else {
            tracing::warn!(
                category = category.id(),
                root = %root.display(),
                "refusing an unsafe cleanup root; the environment may be incomplete"
            );
        }
    };

    let windows = windows_dir();
    // Without a variable there is no target.
    let own = |name: &str| match reach {
        Reach::Everything => env_path(name),
        Reach::ComputerOnly => None,
    };

    // Temporary files. `%TEMP%` and `%TMP%` are usually the same directory;
    // duplicates are collapsed after the table is built.
    for var in ["TEMP", "TMP"] {
        let Some(dir) = own(var) else { continue };
        if looks_like_temp_dir(&dir) {
            push(CleanupCategory::TempFiles, dir, Strategy::Contents);
        } else {
            tracing::warn!(root = %dir.display(), "%{var}% does not name a temporary folder");
        }
    }
    push(
        CleanupCategory::TempFiles,
        windows.join("Temp"),
        Strategy::Contents,
    );

    if let Some(local) = own("LOCALAPPDATA") {
        push(
            CleanupCategory::ThumbnailCache,
            local.join(r"Microsoft\Windows\Explorer"),
            Strategy::Prefixed(&["thumbcache_", "iconcache_"]),
        );
        push(
            CleanupCategory::ErrorReports,
            local.join(r"Microsoft\Windows\WER"),
            Strategy::Contents,
        );
        push(
            CleanupCategory::CrashDumps,
            local.join("CrashDumps"),
            Strategy::Contents,
        );
        // DirectX's own shader cache (the "DirectX Shader Cache" entry in
        // Disk Cleanup), then each GPU vendor's.
        for parts in [
            &["D3DSCache"][..],
            &["NVIDIA", "DXCache"],
            &["NVIDIA", "GLCache"],
            &["AMD", "DxCache"],
            &["AMD", "DxcCache"],
            &["AMD", "GLCache"],
            &["AMD", "VkCache"],
            &["Intel", "ShaderCache"],
        ] {
            let root = parts.iter().fold(local.clone(), |acc, p| acc.join(p));
            push(CleanupCategory::ShaderCache, root, Strategy::Contents);
        }
    }
    if let Some(profile) = own("USERPROFILE") {
        push(
            CleanupCategory::ShaderCache,
            profile
                .join("AppData")
                .join("LocalLow")
                .join("NVIDIA")
                .join("PerDriverVersion")
                .join("DXCache"),
            Strategy::Contents,
        );
    }

    if let Some(roaming) = own("APPDATA") {
        push(
            CleanupCategory::RecentItems,
            roaming.join("Microsoft").join("Windows").join("Recent"),
            Strategy::Suffixed(&[".lnk"]),
        );
    }

    if let Some(reports) = shared_error_reports(reach) {
        push(CleanupCategory::ErrorReports, reports, Strategy::Contents);
    }

    push(
        CleanupCategory::CrashDumps,
        windows.join("Minidump"),
        Strategy::Contents,
    );
    push(
        CleanupCategory::WindowsUpdateCache,
        windows.join(r"SoftwareDistribution\Download"),
        Strategy::Contents,
    );
    push(
        CleanupCategory::DeliveryOptimization,
        windows.join(r"ServiceProfiles\NetworkService\AppData\Local\Microsoft\Windows\DeliveryOptimization\Cache"),
        Strategy::Contents,
    );

    out
}

/// Does this entry belong to the target, per its strategy?
fn matches_strategy(strategy: Strategy, path: &Path) -> bool {
    match strategy {
        Strategy::Contents => true,
        Strategy::Prefixed(prefixes) => {
            let Some(name) = path
                .file_name()
                .map(|n| n.to_string_lossy().to_ascii_lowercase())
            else {
                return false;
            };
            prefixes.iter().any(|p| name.starts_with(p))
        }
        Strategy::Suffixed(suffixes) => {
            let Some(name) = path
                .file_name()
                .map(|n| n.to_string_lossy().to_ascii_lowercase())
            else {
                return false;
            };
            !path.is_dir() && suffixes.iter().any(|s| name.ends_with(s))
        }
        Strategy::Except(names) => {
            let Some(name) = path
                .file_name()
                .map(|n| n.to_string_lossy().to_ascii_lowercase())
            else {
                return false;
            };
            !names.iter().any(|n| n.eq_ignore_ascii_case(&name))
        }
    }
}

/// What a walk found.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Measured {
    bytes: u64,
    files: usize,
    /// In entries that are too recent to go.
    kept_bytes: u64,
    /// Folders that could not be read.
    unreadable: usize,
}

impl Measured {
    fn add(&mut self, other: Measured) {
        self.bytes += other.bytes;
        self.files += other.files;
        self.kept_bytes += other.kept_bytes;
        self.unreadable += other.unreadable;
    }
}

/// The newest moment an entry was created or changed.
///
/// Both, because unpacking keeps the date a file had in its archive. `None`
/// when the file system does not say.
fn last_touched(meta: &std::fs::Metadata) -> Option<SystemTime> {
    meta.modified().ok().max(meta.created().ok())
}

/// Was this touched after `cutoff`? Unknown counts as recent.
fn is_recent(meta: &std::fs::Metadata, cutoff: Option<SystemTime>) -> bool {
    cutoff.is_some_and(|cutoff| last_touched(meta).is_none_or(|t| t > cutoff))
}

/// The moment after which an entry is too recent, or `None` for no limit.
fn cutoff_for(min_age: Duration) -> Option<SystemTime> {
    (!min_age.is_zero()).then(|| {
        SystemTime::now()
            .checked_sub(min_age)
            .unwrap_or(SystemTime::UNIX_EPOCH)
    })
}

/// Size of a whole tree, and whether anything in it is recent. Links are
/// neither followed nor counted.
fn measure_tree(dir: &Path, cutoff: Option<SystemTime>) -> (Measured, bool) {
    let tree = walk::tree(dir, cutoff, &[]);
    (tree.found, tree.recent)
}

/// What the strategy matches directly under `dir`, never following a link.
///
/// A junction inside a cache, and Windows uses them liberally, would otherwise
/// make the walk wander into a tree the target never named, both inflating the
/// reported size and, worse, offering it up for deletion.
///
/// An entry is taken or kept as a whole: a program's unpacked folder is no use
/// with only its older half missing.
fn measure(dir: &Path, strategy: Strategy, cutoff: Option<SystemTime>) -> Measured {
    let mut total = Measured::default();
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) => {
            total.unreadable = usize::from(e.kind() != std::io::ErrorKind::NotFound);
            return total;
        }
    };

    let mut add = |mut found: Measured, recent: bool| {
        if recent {
            found = Measured {
                kept_bytes: found.bytes,
                unreadable: found.unreadable,
                ..Measured::default()
            };
        }
        total.add(found);
    };
    let mut folders = Vec::new();
    let mut folder_is_recent = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !matches_strategy(strategy, &path) {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_dir() {
            folders.push(path);
            folder_is_recent.push(is_recent(&meta, cutoff));
        } else if meta.is_file() {
            let found = Measured {
                bytes: meta.len(),
                files: 1,
                ..Measured::default()
            };
            add(found, is_recent(&meta, cutoff));
        }
    }
    for (tree, recent) in walk::trees(folders, cutoff, &[])
        .into_iter()
        .zip(folder_is_recent)
    {
        add(tree.found, recent || tree.recent);
    }

    total
}

/// The link on the way to `root`, if there is one.
///
/// [`is_within`] compares names, so a root that is a junction would pass every
/// check while its contents lie somewhere the table never named. Checked from
/// the user's own folder downwards: the way there belongs to the system, and
/// on macOS and some Linux systems it does contain links.
fn link_on_the_way(root: &Path, home: Option<&Path>) -> Option<PathBuf> {
    let inside_home = |p: &Path| home.is_some_and(|h| p != h && is_within(h, p));
    root.ancestors()
        .enumerate()
        .take_while(|(i, p)| *i == 0 || inside_home(p))
        .map(|(_, p)| p)
        .find(|p| std::fs::symlink_metadata(p).is_ok_and(|m| m.is_symlink()))
        .map(Path::to_path_buf)
}

fn home_dir() -> Option<PathBuf> {
    env_path(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
}

/// Remove a link itself, never what it points at.
fn remove_link(path: &Path, meta: &std::fs::Metadata) -> std::io::Result<()> {
    // Metadata of a link says neither "directory" nor "file", and Windows has
    // a different call for each.
    #[cfg(windows)]
    {
        use std::os::windows::fs::FileTypeExt;
        if meta.file_type().is_symlink_dir() {
            return std::fs::remove_dir(path);
        }
    }
    let _ = meta;
    std::fs::remove_file(path)
}

fn not_removed(path: &Path, why: &std::io::Error) -> Said {
    Said::new("cleanup.skip.failed", "{path}: {detail}")
        .with("path", path.display().to_string())
        .with("detail", why.to_string())
}

/// Why the first file that cannot go cannot go: a program has it open, runs it
/// or has it mapped into its memory. Nothing is changed.
#[cfg(windows)]
fn first_in_use(dir: &Path) -> Option<std::io::Error> {
    use std::os::windows::fs::OpenOptionsExt;
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) => return Some(e),
    };
    entries.flatten().find_map(|entry| {
        let meta = match entry.metadata() {
            Ok(meta) => meta,
            Err(e) => return Some(e),
        };
        if meta.is_symlink() {
            None
        } else if meta.is_dir() {
            first_in_use(&entry.path())
        } else {
            // Shared with nobody. Asking to write is what a running program
            // refuses; a read-only file would refuse it in any case.
            std::fs::OpenOptions::new()
                .read(true)
                .write(!meta.permissions().readonly())
                .share_mode(0)
                .open(entry.path())
                .err()
        }
    })
}

#[cfg(not(windows))]
fn first_in_use(_dir: &Path) -> Option<std::io::Error> {
    None
}

/// Remove a folder whole or, while anything in it is in use, not at all.
///
/// `remove_dir_all` deletes file by file until it meets one that is open, which
/// leaves a running program with half of its files. So the whole tree is asked
/// for first: every file by [`first_in_use`], then by renaming the folder, which
/// Windows refuses while anything in it is open. The second question alone is
/// not enough, a folder that a program was started from can be renamed.
/// Elsewhere a program keeps the open files that are deleted.
fn remove_whole(path: &Path, outcome: &mut CleanupOutcome) {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".odysync-old");
    let aside = path.with_file_name(name);

    let (before, _) = measure_tree(path, None);
    // Still there when an earlier run was interrupted.
    let free = match std::fs::symlink_metadata(&aside) {
        Ok(meta) if meta.is_dir() => std::fs::remove_dir_all(&aside),
        Ok(_) => Err(std::io::ErrorKind::AlreadyExists.into()),
        Err(_) => Ok(()),
    };
    let unused = free.and_then(|()| first_in_use(path).map_or(Ok(()), Err));
    if let Err(e) = unused.and_then(|()| std::fs::rename(path, &aside)) {
        outcome.skip(
            Said::new(
                "cleanup.skip.inUse",
                "{path}: in use or protected, left as it is ({detail})",
            )
            .with("path", path.display().to_string())
            .with("detail", e.to_string()),
        );
        return;
    }

    let mut left = Measured::default();
    if let Err(e) = std::fs::remove_dir_all(&aside) {
        // Not in use, but something in it may not be deleted. Count what is
        // left instead of guessing, and give it its name back.
        left = measure_tree(&aside, None).0;
        outcome.skip(not_removed(path, &e));
        if let Err(e) = std::fs::rename(&aside, path) {
            tracing::warn!(path = %aside.display(), error = %e, "could not rename it back");
        }
    }
    outcome.removed_bytes += before.bytes.saturating_sub(left.bytes);
    outcome.removed_files += before.files.saturating_sub(left.files);
}

/// Remove everything under `root` that the strategy matches and that is older
/// than `cutoff`.
///
/// Records what was removed and what refused to go. A file held open by a
/// running program is the normal case on Windows, not a failure worth
/// aborting for, so it is recorded and the walk continues.
fn remove_matching(
    root: &Path,
    strategy: Strategy,
    cutoff: Option<SystemTime>,
    outcome: &mut CleanupOutcome,
) {
    let careful = odysync_core::platform::has_rights_the_user_lacks();
    remove_matching_as(root, strategy, cutoff, careful, outcome);
}

/// `careful` when others who may do less than this process can change `root`.
fn remove_matching_as(
    root: &Path,
    strategy: Strategy,
    cutoff: Option<SystemTime>,
    careful: bool,
    outcome: &mut CleanupOutcome,
) {
    if let Some(link) = link_on_the_way(root, home_dir().as_deref()) {
        outcome.skip(
            Said::new(
                "cleanup.skip.link",
                "{path}: leads somewhere else, left alone",
            )
            .with("path", link.display().to_string()),
        );
        return;
    }
    // Everything below goes by path, so the root has to stay until the end.
    #[cfg(windows)]
    let pinned = match careful.then(|| odysync_core::files::Pinned::new(root)) {
        None => None,
        Some(Ok(pinned)) => Some(pinned),
        Some(Err(_)) if std::fs::symlink_metadata(root).is_err() => return,
        Some(Err(e)) => {
            outcome.skip(not_removed(root, &std::io::Error::other(e.to_string())));
            return;
        }
    };
    #[cfg(not(windows))]
    let _ = careful;
    let entries = match std::fs::read_dir(root) {
        Ok(entries) => entries,
        Err(e) => {
            if e.kind() != std::io::ErrorKind::NotFound {
                outcome.skip(not_removed(root, &e));
            }
            return;
        }
    };

    // Read to the end first: removing a folder renames it in here.
    let entries: Vec<_> = entries.flatten().collect();
    for entry in entries {
        #[cfg(windows)]
        if pinned
            .as_ref()
            .is_some_and(|p| p.name() == entry.file_name())
        {
            continue;
        }
        let path = entry.path();
        if !matches_strategy(strategy, &path) {
            continue;
        }

        // The third, independent check. The table said this root was safe and
        // the walk stayed inside it — this catches the case where neither of
        // those was true after all.
        if !is_within(root, &path) {
            tracing::error!(
                root = %root.display(),
                path = %path.display(),
                "refusing to delete a path outside its cleanup root"
            );
            outcome.skip(
                Said::new("cleanup.skip.outside", "{path}: outside its cleanup root")
                    .with("path", path.display().to_string()),
            );
            continue;
        }

        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if is_recent(&meta, cutoff) {
            continue;
        }

        // A symlink or junction is removed as a link, never recursed into.
        if meta.is_symlink() {
            if let Err(e) = remove_link(&path, &meta) {
                outcome.skip(not_removed(&path, &e));
            }
            continue;
        }

        if meta.is_dir() {
            if !measure_tree(&path, cutoff).1 {
                remove_whole(&path, outcome);
            }
        } else {
            let size = meta.len();
            match std::fs::remove_file(&path) {
                Ok(()) => {
                    outcome.removed_bytes += size;
                    outcome.removed_files += 1;
                }
                Err(e) => outcome.skip(not_removed(&path, &e)),
            }
        }
    }
}

// ── Scan ────────────────────────────────────────────────────────────────────

/// Measure every category. Changes nothing.
pub async fn scan() -> Vec<CleanupFinding> {
    tokio::task::spawn_blocking(scan_blocking)
        .await
        .unwrap_or_default()
}

fn scan_blocking() -> Vec<CleanupFinding> {
    let mut findings: Vec<CleanupFinding> = Vec::new();
    let restart_pending = odysync_core::platform::reboot_pending();
    let reach = Reach::now();
    let targets = targets_for(reach);
    let program_caches = caches::all(reach);
    let running = caches::running_programs();
    let home = home_dir();

    for category in &CleanupCategory::for_this_platform() {
        let mut finding = match category {
            CleanupCategory::RecycleBin if reach == Reach::ComputerOnly => {
                CleanupFinding::empty(*category)
            }
            CleanupCategory::RecycleBin if cfg!(windows) => measure_recycle_bin(),
            CleanupCategory::PreviousWindows => measure_previous_windows(),
            CleanupCategory::BrowserCache => {
                caches::measure(*category, &program_caches, &running, home.as_deref())
            }
            CleanupCategory::AppCaches if cfg!(windows) => {
                caches::measure(*category, &program_caches, &running, home.as_deref())
            }
            // DISM does not report what it would reclaim without doing the
            // analysis, which itself takes minutes. Offering the action with
            // an honest "size unknown" beats blocking a scan on it.
            CleanupCategory::ComponentStore => {
                CleanupFinding::empty(*category).with_notes(vec![Said::new(
                    "cleanup.note.componentStore",
                    "Size is only known once Windows analyses the component store, \
                     which takes several minutes.",
                )])
            }
            _ => measure_category(
                *category,
                targets.iter().filter(|t| t.category == *category),
                home.as_deref(),
                restart_pending,
            ),
        };
        if let Some(why) = reach.left_out(*category) {
            let mut notes = std::mem::take(&mut finding.said);
            notes.push(why);
            finding = finding.with_notes(notes);
        }
        findings.push(finding);
    }

    findings
}

/// Measure one category's targets and put into words what was left out.
fn measure_category<'a>(
    category: CleanupCategory,
    targets: impl Iterator<Item = &'a Target>,
    home: Option<&Path>,
    restart_pending: bool,
) -> CleanupFinding {
    let cutoff = cutoff_for(category.min_age());
    let mut total = Measured::default();
    let mut links = 0;
    for target in targets {
        if link_on_the_way(&target.root, home).is_some() {
            links += 1;
            continue;
        }
        total.add(measure(&target.root, target.strategy, cutoff));
    }

    let mut notes: Vec<Said> = Vec::new();
    if restart_pending && category.waits_for_restart() {
        // Offering it would be a promise `clean` does not keep.
        total.kept_bytes += std::mem::take(&mut total.bytes);
        total.files = 0;
        notes.push(restart_first());
    } else if total.kept_bytes > 0 {
        notes.push(
            Said::new(
                "cleanup.note.recent",
                "Files from the last {hours} hours stay; a program may still need them.",
            )
            .with("hours", category.min_age().as_secs() / 3600),
        );
    }
    if links > 0 {
        notes.push(Said::new(
            "cleanup.note.link",
            "A folder that is a link to another place is left alone.",
        ));
    }
    if total.unreadable > 0 {
        notes.push(
            Said::new(
                "cleanup.note.unreadable",
                "{n} folder(s) could not be read without administrator rights.",
            )
            .with("n", total.unreadable),
        );
    }

    CleanupFinding {
        bytes: total.bytes,
        file_count: total.files,
        kept_bytes: total.kept_bytes,
        unreadable: total.unreadable,
        ..CleanupFinding::empty(category)
    }
    .with_notes(notes)
}

fn report_only(name: &str) -> Said {
    Said::new(
        "cleanup.skip.reportOnly",
        "{category} is reported only; Odysync does not remove it",
    )
    .with("category", name)
}

fn restart_first() -> Said {
    Said::new(
        "cleanup.note.restart",
        "Windows is waiting for a restart and may still need these files.",
    )
}

/// Exact Recycle Bin size across every drive, via the shell's own accounting.
///
/// Walking `C:\$Recycle.Bin` would be wrong twice over: it is per-user and
/// permission-guarded, so the walk would under-report, and it is exactly the
/// kind of path the root-safety rule refuses.
#[cfg(windows)]
fn measure_recycle_bin() -> CleanupFinding {
    use windows::Win32::UI::Shell::{SHQUERYRBINFO, SHQueryRecycleBinW};

    let mut info = SHQUERYRBINFO {
        cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32,
        ..Default::default()
    };

    // SAFETY: `info` is a correctly sized SHQUERYRBINFO; a null path means
    // "every drive", which is what the Recycle Bin means to a user.
    let hr = unsafe { SHQueryRecycleBinW(None, &mut info) };
    match hr {
        Ok(()) => CleanupFinding {
            category: CleanupCategory::RecycleBin,
            bytes: info.i64Size.max(0) as u64,
            file_count: info.i64NumItems.max(0) as usize,
            ..CleanupFinding::empty(CleanupCategory::RecycleBin)
        },
        Err(e) => CleanupFinding::failed(CleanupCategory::RecycleBin, e.to_string()),
    }
}

#[cfg(not(windows))]
fn measure_recycle_bin() -> CleanupFinding {
    CleanupFinding::empty(CleanupCategory::RecycleBin)
}

/// Measure `Windows.old`, which is reported but never removed.
fn measure_previous_windows() -> CleanupFinding {
    let root = windows_dir()
        .parent()
        .map(|p| p.join("Windows.old"))
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows.old"));

    if !root.is_dir() {
        return CleanupFinding::empty(CleanupCategory::PreviousWindows);
    }

    let found = measure(&root, Strategy::Contents, None);
    CleanupFinding {
        bytes: found.bytes,
        file_count: found.files,
        unreadable: found.unreadable,
        ..CleanupFinding::empty(CleanupCategory::PreviousWindows)
    }
    .with_notes(vec![Said::new(
        "cleanup.note.previousWindows",
        "Reported only. These files are owned by TrustedInstaller; remove them \
         with Settings → System → Storage → Temporary files, which is built to \
         take ownership correctly.",
    )])
}

// ── Clean ───────────────────────────────────────────────────────────────────

/// Remove the categories in `selected`, and nothing else.
///
/// Categories the caller did not name are not touched, and a report-only
/// category is refused even if it was named — the caller having asked is not
/// enough when the operation is one this module has decided it cannot perform
/// correctly.
pub async fn clean(selected: Vec<CleanupCategory>) -> Vec<(CleanupCategory, CleanupOutcome)> {
    clean_parts(selected, None).await
}

/// [`clean`], with the programs whose caches may go named by their
/// [`CleanupPart::id`](odysync_core::cleanup::CleanupPart::id).
///
/// Without a list only the caches go that cost nothing but a slower start.
pub async fn clean_parts(
    selected: Vec<CleanupCategory>,
    parts: Option<Vec<String>>,
) -> Vec<(CleanupCategory, CleanupOutcome)> {
    let restart_pending = odysync_core::platform::reboot_pending();
    let reach = Reach::now();
    clean_targets(selected, parts, targets_for(reach), restart_pending, reach).await
}

async fn clean_targets(
    selected: Vec<CleanupCategory>,
    parts: Option<Vec<String>>,
    targets: Vec<Target>,
    restart_pending: bool,
    reach: Reach,
) -> Vec<(CleanupCategory, CleanupOutcome)> {
    let mut results = Vec::new();

    for category in selected {
        if !category.applies_to_this_platform() {
            continue;
        }
        if category.is_report_only() {
            results.push((
                category,
                CleanupOutcome::refused(report_only(category.label())),
            ));
            continue;
        }

        if category.waits_for_restart() && restart_pending {
            results.push((category, CleanupOutcome::refused(restart_first())));
            continue;
        }

        let mut outcome = match category {
            CleanupCategory::RecycleBin if reach == Reach::ComputerOnly => {
                CleanupOutcome::default()
            }
            CleanupCategory::RecycleBin if cfg!(windows) => empty_recycle_bin().await,
            CleanupCategory::ComponentStore => run_component_cleanup().await,
            other => {
                let parts = parts.clone();
                let targets: Vec<Target> = targets
                    .iter()
                    .filter(|t| t.category == other)
                    .cloned()
                    .collect();
                tokio::task::spawn_blocking(move || {
                    let mut outcome = CleanupOutcome::default();
                    let cutoff = cutoff_for(other.min_age());
                    for target in &targets {
                        remove_matching(&target.root, target.strategy, cutoff, &mut outcome);
                    }
                    caches::clean(
                        other,
                        parts.as_deref(),
                        &caches::all(reach),
                        &caches::running_programs,
                        home_dir().as_deref(),
                        &mut outcome,
                    );
                    outcome
                })
                .await
                .unwrap_or_default()
            }
        };

        if let Some(why) = reach.left_out(category) {
            outcome.skip(why);
        }
        tracing::info!(
            category = category.id(),
            bytes = outcome.removed_bytes,
            files = outcome.removed_files,
            skipped = outcome.skipped.len(),
            "cleanup category finished"
        );
        results.push((category, outcome));
    }

    results
}

#[cfg(windows)]
async fn empty_recycle_bin() -> CleanupOutcome {
    use windows::Win32::UI::Shell::{SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHEmptyRecycleBinW};

    // Measured first, because once it is empty there is nothing left to count.
    let before = measure_recycle_bin();

    let result = tokio::task::spawn_blocking(|| {
        // SAFETY: a null window and null path mean "no UI, every drive".
        unsafe { SHEmptyRecycleBinW(None, None, SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI) }
    })
    .await;

    match result {
        Ok(Ok(())) => CleanupOutcome {
            removed_bytes: before.bytes,
            removed_files: before.file_count,
            ..CleanupOutcome::default()
        },
        Ok(Err(e)) => recycle_bin_failed(e.to_string()),
        Err(e) => recycle_bin_failed(e.to_string()),
    }
}

#[cfg(windows)]
fn recycle_bin_failed(detail: String) -> CleanupOutcome {
    CleanupOutcome::refused(
        Said::new(
            "cleanup.skip.recycleBin",
            "could not empty the Recycle Bin: {detail}",
        )
        .with("detail", detail),
    )
}

#[cfg(not(windows))]
async fn empty_recycle_bin() -> CleanupOutcome {
    CleanupOutcome::default()
}

/// `DISM /Online /Cleanup-Image /StartComponentCleanup`.
///
/// Deliberately without `/ResetBase`: that additionally makes every installed
/// update permanently un-uninstallable, which is a different and much larger
/// promise than "reclaim superseded components".
#[cfg(windows)]
async fn run_component_cleanup() -> CleanupOutcome {
    if !odysync_core::platform::is_elevated() {
        return CleanupOutcome::refused(Said::new(
            "cleanup.skip.admin",
            "component cleanup needs administrator rights",
        ));
    }

    let result = odysync_core::proc::run(
        "dism.exe",
        &["/Online", "/Cleanup-Image", "/StartComponentCleanup"],
        DISM_TIMEOUT,
    )
    .await;

    match result {
        // DISM does not report the bytes it reclaimed, and inventing a number
        // would be worse than admitting it.
        Ok(out) if out.success() => CleanupOutcome::default(),
        Ok(out) => CleanupOutcome::refused(
            Said::new("cleanup.skip.exit", "{tool} exited with code {code}")
                .with("tool", "DISM")
                .with("code", out.code),
        ),
        Err(e) => CleanupOutcome::refused(
            Said::new("cleanup.skip.notStarted", "could not run {tool}: {detail}")
                .with("tool", "DISM")
                .with("detail", e.to_string()),
        ),
    }
}

#[cfg(not(windows))]
async fn run_component_cleanup() -> CleanupOutcome {
    CleanupOutcome::default()
}

// ── Large files ─────────────────────────────────────────────────────────────

/// One large file found in the user's home directory.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LargeFile {
    pub path: PathBuf,
    pub bytes: u64,
}

/// What a large-file search found, and whether it finished.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct LargeFileReport {
    /// Largest first.
    pub files: Vec<LargeFile>,
    /// Files looked at.
    pub scanned: u64,
    /// Set when the time budget ran out before the walk finished, so the list
    /// is the largest files *seen*, not necessarily the largest that exist.
    pub truncated: bool,
}

/// The `limit` largest files of at least `min_bytes` under the user's home.
///
/// **Report only.** Nothing here deletes, moves or even opens a file: what is
/// "large and unneeded" is a judgement only the user can make, and a cleaner
/// that guesses is how photo libraries get lost. The front-ends offer to show
/// a file in its folder, nothing more.
///
/// Symlinks and junctions are not followed, so a link into a network share or
/// back up the tree cannot make the walk wander or loop. The walk stops after
/// `budget` and says so rather than taking as long as a full-disk hash would.
pub async fn largest_files(limit: usize, min_bytes: u64, budget: Duration) -> LargeFileReport {
    let Some(home) = env_path(if cfg!(windows) { "USERPROFILE" } else { "HOME" }) else {
        return LargeFileReport::default();
    };
    tokio::task::spawn_blocking(move || largest_files_under(&home, limit, min_bytes, budget))
        .await
        .unwrap_or_default()
}

pub fn largest_files_under(
    root: &Path,
    limit: usize,
    min_bytes: u64,
    budget: Duration,
) -> LargeFileReport {
    use std::cmp::Reverse;
    use std::collections::BinaryHeap;

    /// What one thread has seen: the smallest of its largest files is on top.
    #[derive(Default)]
    struct Part {
        largest: BinaryHeap<Reverse<(u64, PathBuf)>>,
        scanned: u64,
    }

    let deadline = std::time::Instant::now() + budget;
    let (parts, truncated) = walk::each_folder(
        walk::threads(),
        vec![root.to_path_buf()],
        Some(deadline),
        Part::default,
        |part, _, folder, folders| {
            let Ok(entries) = std::fs::read_dir(folder) else {
                return;
            };
            for entry in entries.flatten() {
                let Ok(meta) = entry.metadata() else { continue };
                if meta.is_symlink() {
                    continue;
                }
                if meta.is_dir() {
                    folders.push(entry.path());
                } else if meta.is_file() {
                    part.scanned += 1;
                    let size = meta.len();
                    let full = part.largest.len() >= limit;
                    let too_small = full && part.largest.peek().is_none_or(|l| size < l.0.0);
                    if size >= min_bytes && !too_small {
                        part.largest.push(Reverse((size, entry.path())));
                        if part.largest.len() > limit {
                            part.largest.pop();
                        }
                    }
                }
            }
        },
    );

    let mut report = LargeFileReport {
        truncated,
        ..LargeFileReport::default()
    };
    let mut files = Vec::new();
    for part in parts {
        report.scanned += part.scanned;
        files.extend(
            part.largest
                .into_iter()
                .map(|Reverse((bytes, path))| LargeFile { path, bytes }),
        );
    }
    files.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.path.cmp(&b.path)));
    files.truncate(limit);
    report.files = files;
    report
}

// ── Disk optimisation ───────────────────────────────────────────────────────

/// One volume and what optimising it would actually mean.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct VolumeOptimization {
    pub drive: String,
    /// `SSD`, `HDD` or whatever Windows reported.
    pub media_type: String,
    /// The operation appropriate to the media: `Retrim`, `Defrag`, or `None`
    /// for a drive that is left alone.
    pub operation: String,
    /// Why it is left alone.
    pub said: Option<Said>,
}

impl VolumeOptimization {
    #[cfg_attr(not(windows), allow(dead_code))]
    fn of(drive: String, media_type: String) -> Self {
        let operation = operation_for(&media_type);
        Self {
            said: operation.is_none().then(|| {
                Said::new(
                    "disk.unknownType",
                    "Windows does not say whether {drive} is an SSD or a hard disk, so it is \
                     left alone.",
                )
                .with("drive", drive.as_str())
            }),
            operation: operation.unwrap_or("None").to_string(),
            drive,
            media_type,
        }
    }
}

/// What to do with a drive of this type, or `None` to leave it alone.
///
/// Windows says `Unspecified` for drives it cannot tell apart, SSDs behind a
/// RAID controller among them, so only a certain hard disk is defragmented.
#[cfg_attr(not(windows), allow(dead_code))]
fn operation_for(media_type: &str) -> Option<&'static str> {
    if media_type.eq_ignore_ascii_case("SSD") {
        Some("Retrim")
    } else if media_type.eq_ignore_ascii_case("HDD") {
        Some("Defrag")
    } else {
        None
    }
}

/// Which volumes could be optimised, and how.
///
/// The media type decides the operation and there is no user override:
/// defragmenting an SSD writes the whole drive for no benefit and spends its
/// erase cycles, so "defrag everything" is not offered.
#[cfg(windows)]
pub async fn plan_disk_optimization() -> Result<Vec<VolumeOptimization>> {
    let script = r#"
$ErrorActionPreference = 'SilentlyContinue'
$out = @()
foreach ($p in (Get-PhysicalDisk)) {
  foreach ($d in ($p | Get-Disk | Get-Partition | Get-Volume)) {
    if ($d.DriveLetter) {
      $out += [pscustomobject]@{
        Drive = "$($d.DriveLetter):"
        MediaType = "$($p.MediaType)"
      }
    }
  }
}
$out | ConvertTo-Json -Compress
"#;

    #[derive(serde::Deserialize)]
    struct Row {
        #[serde(rename = "Drive")]
        drive: String,
        #[serde(rename = "MediaType")]
        media_type: String,
    }

    let out = odysync_core::proc::powershell(script, Duration::from_secs(120)).await?;
    let rows: Vec<Row> = odysync_backends_parse_json(&out.stdout);

    Ok(rows
        .into_iter()
        .map(|r| VolumeOptimization::of(r.drive, r.media_type))
        .collect())
}

#[cfg(not(windows))]
pub async fn plan_disk_optimization() -> Result<Vec<VolumeOptimization>> {
    Ok(Vec::new())
}

/// Run the optimisation each volume's media type calls for.
///
/// Needs elevation. `Optimize-Volume` chooses `-ReTrim` for an SSD and
/// `-Defrag` for spinning rust; the caller does not get to pick, because
/// defragmenting an SSD writes the whole drive for no benefit.
#[cfg(windows)]
pub async fn run_disk_optimization(plan: &[VolumeOptimization]) -> Vec<Said> {
    let mut lines = Vec::new();

    if !odysync_core::platform::is_elevated() {
        return vec![Said::new(
            "cleanup.skip.admin",
            "This needs administrator rights.",
        )];
    }

    for volume in plan {
        let Some(letter) = volume.drive.chars().next() else {
            continue;
        };
        // The drive letter is the only interpolated value and it is a single
        // character taken from Windows' own output, so it cannot carry a
        // quote or a statement separator.
        if !letter.is_ascii_alphabetic() {
            continue;
        }

        let (flag, what) = match operation_for(&volume.media_type) {
            Some("Retrim") => ("-ReTrim", "TRIM"),
            Some("Defrag") => ("-Defrag", "Defrag"),
            _ => {
                lines.extend(volume.said.clone());
                continue;
            }
        };
        let script = format!("Optimize-Volume -DriveLetter {letter} {flag} -Verbose");

        let ran = odysync_core::proc::powershell(&script, Duration::from_secs(4 * 60 * 60)).await;
        let tool = format!("{} {what}", volume.drive);
        lines.extend(crate::maintenance::step(&tool, &ran, |_| None));
    }

    lines
}

#[cfg(not(windows))]
pub async fn run_disk_optimization(_plan: &[VolumeOptimization]) -> Vec<Said> {
    Vec::new()
}

/// Reuse the security module's tolerant PowerShell JSON parsing, which handles
/// a single object being emitted where an array was expected.
#[cfg(windows)]
fn odysync_backends_parse_json<T: serde::de::DeserializeOwned>(stdout: &str) -> Vec<T> {
    crate::security::parse_ps_json(stdout)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_largest_files_are_reported_largest_first_and_nothing_is_deleted() {
        let dir = tempfile::tempdir().unwrap();
        let nested = dir.path().join("a").join("b");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(dir.path().join("small.bin"), vec![0u8; 10]).unwrap();
        std::fs::write(dir.path().join("mid.bin"), vec![0u8; 2_000]).unwrap();
        std::fs::write(nested.join("big.bin"), vec![0u8; 5_000]).unwrap();
        std::fs::write(nested.join("bigger.bin"), vec![0u8; 9_000]).unwrap();

        let report = largest_files_under(dir.path(), 2, 1_000, Duration::from_secs(30));
        assert!(!report.truncated);
        assert_eq!(report.scanned, 4);
        let names: Vec<_> = report
            .files
            .iter()
            .map(|f| f.path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, vec!["bigger.bin", "big.bin"]);
        assert_eq!(report.files[0].bytes, 9_000);

        // Report-only: everything is still there.
        assert!(dir.path().join("small.bin").exists());
        assert!(nested.join("bigger.bin").exists());
    }

    #[test]
    fn the_largest_files_are_the_same_however_the_folders_are_shared_out() {
        let dir = tempfile::tempdir().unwrap();
        let mut all = Vec::new();
        for n in 0..60u64 {
            let folder = dir.path().join((n % 12).to_string()).join("x");
            std::fs::create_dir_all(&folder).unwrap();
            let path = folder.join(format!("{n}.bin"));
            // Three of each size, so that some tie.
            std::fs::write(&path, vec![0u8; 1_000 + (n / 3) as usize]).unwrap();
            all.push((std::cmp::Reverse(1_000 + n / 3), path));
        }
        all.sort();
        for limit in [0, 1, 10, 100] {
            for _ in 0..10 {
                let report = largest_files_under(dir.path(), limit, 1_001, Duration::from_secs(30));
                assert_eq!((report.scanned, report.truncated), (60, false));
                let sizes: Vec<_> = report.files.iter().map(|f| f.bytes).collect();
                let wanted = all.iter().map(|f| f.0.0).filter(|b| *b > 1_000);
                assert_eq!(sizes, wanted.take(limit).collect::<Vec<_>>());
            }
        }
        let report = largest_files_under(dir.path(), 10, 1, Duration::ZERO);
        assert!(report.truncated && report.files.is_empty());
    }

    #[test]
    fn files_below_the_threshold_are_not_reported() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("tiny.bin"), vec![0u8; 10]).unwrap();
        let report = largest_files_under(dir.path(), 10, 1_000, Duration::from_secs(30));
        assert!(report.files.is_empty());
        assert_eq!(report.scanned, 1);
    }

    #[test]
    fn an_exhausted_time_budget_is_reported_rather_than_hidden() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("x.bin"), vec![0u8; 10]).unwrap();
        let report = largest_files_under(dir.path(), 10, 1, Duration::ZERO);
        assert!(report.truncated);
    }

    #[test]
    fn the_suffix_strategy_matches_files_but_never_directories() {
        let dir = tempfile::tempdir().unwrap();
        let lnk = dir.path().join("Report.LNK");
        std::fs::write(&lnk, b"x").unwrap();
        let jump_lists = dir.path().join("AutomaticDestinations.lnk");
        std::fs::create_dir_all(&jump_lists).unwrap();
        let strategy = Strategy::Suffixed(&[".lnk"]);
        assert!(matches_strategy(strategy, &lnk));
        assert!(!matches_strategy(strategy, &jump_lists));
        assert!(!matches_strategy(strategy, &dir.path().join("notes.txt")));
    }

    #[test]
    fn the_except_strategy_leaves_named_entries_alone() {
        let strategy = Strategy::Except(&["thumbnails", "mozilla"]);
        let dir = Path::new("cache");
        assert!(!matches_strategy(strategy, &dir.join("thumbnails")));
        assert!(!matches_strategy(strategy, &dir.join("Mozilla")));
        assert!(matches_strategy(strategy, &dir.join("pip")));
    }

    #[test]
    fn every_target_root_passes_the_root_safety_rule() {
        for t in targets() {
            assert!(
                is_safe_cleanup_root(&t.root),
                "{} root {} is unsafe",
                t.category.id(),
                t.root.display()
            );
            assert!(
                t.category.applies_to_this_platform(),
                "{} has a target on a platform it does not apply to",
                t.category.id()
            );
        }
    }

    use super::*;

    #[test]
    fn an_unset_variable_yields_no_path_rather_than_an_empty_one() {
        // The failure this prevents: joining onto an empty path produces a
        // root-relative one, so `%LOCALAPPDATA%\Temp` becomes `\Temp`.
        assert_eq!(env_path("ODYSYNC_DEFINITELY_UNSET_VARIABLE"), None);
    }

    #[test]
    fn every_target_root_passes_the_safety_rule() {
        // `targets()` filters, so this asserts the filter is actually applied
        // rather than that the table happens to be safe.
        for target in targets() {
            assert!(
                is_safe_cleanup_root(&target.root),
                "unsafe root survived: {}",
                target.root.display()
            );
        }
    }

    /// Only looks: no folder is changed.
    #[cfg(windows)]
    #[test]
    fn with_more_rights_only_folders_of_the_computer_are_cleaned() {
        let own = home_dir().expect("a user folder");
        let targets = targets_for(Reach::ComputerOnly);
        assert!(targets.iter().any(|t| t.root == windows_dir().join("Temp")));
        for target in &targets {
            assert!(!is_within(&own, &target.root), "{:?}", target.root);
        }
        assert!(caches::all(Reach::ComputerOnly).is_empty());
        // Without them the user's own are there as before.
        assert!(
            targets_for(Reach::Everything)
                .iter()
                .any(|t| is_within(&own, &t.root))
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_folder_of_the_user_does_not_stay_in_place() {
        assert!(stays_in_place(&windows_dir()));
        if !odysync_core::platform::is_elevated() {
            let dir = tempfile::tempdir().unwrap();
            assert!(!stays_in_place(dir.path()));
        }
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn what_is_left_out_with_more_rights_is_said() {
        // Neither has a target, so nothing is removed.
        for category in [CleanupCategory::RecycleBin, CleanupCategory::ShaderCache] {
            let reach = Reach::ComputerOnly;
            let done = clean_targets(vec![category], None, Vec::new(), false, reach).await;
            let outcome = &done[0].1;
            assert_eq!(outcome.removed_files, 0);
            assert_eq!(outcome.skipped_said[0].id, "cleanup.note.ownFolders");
        }
        let computers = CleanupCategory::WindowsUpdateCache;
        assert!(Reach::ComputerOnly.left_out(computers).is_none());
        assert!(
            Reach::Everything
                .left_out(CleanupCategory::TempFiles)
                .is_none()
        );
    }

    #[test]
    fn no_target_root_is_duplicated() {
        // %TEMP% and %TMP% are normally the same directory; counting it twice
        // would double the reported reclaimable space.
        let targets = targets();
        for (i, a) in targets.iter().enumerate() {
            for b in targets.iter().skip(i + 1) {
                assert!(
                    !(a.category == b.category && a.root == b.root),
                    "duplicate target: {} {}",
                    a.category.id(),
                    a.root.display()
                );
            }
        }
    }

    #[test]
    fn the_prefix_strategy_matches_only_the_named_files() {
        let strategy = Strategy::Prefixed(&["thumbcache_", "iconcache_"]);
        // Built with `join` so the file name is the last component on every
        // platform; a `C:\x\...` literal is a single file name on Unix.
        let dir = Path::new("x");
        assert!(matches_strategy(strategy, &dir.join("thumbcache_256.db")));
        assert!(matches_strategy(strategy, &dir.join("iconcache_32.db")));
        // The Explorer directory holds more than caches, and clearing all of
        // it would take state the user did not offer up.
        assert!(!matches_strategy(strategy, &dir.join("Settings.dat")));
        assert!(!matches_strategy(strategy, &dir.join("NotAThumbcache.db")));
    }

    #[test]
    fn the_contents_strategy_matches_everything() {
        assert!(matches_strategy(
            Strategy::Contents,
            Path::new(r"C:\x\anything.at.all")
        ));
    }

    #[test]
    fn measuring_a_missing_directory_reports_zero_rather_than_failing() {
        let found = measure(
            Path::new(r"C:\odysync-definitely-not-a-directory-xyz"),
            Strategy::Contents,
            None,
        );
        assert_eq!(found, Measured::default());
    }

    #[test]
    fn a_folder_that_cannot_be_read_is_not_an_empty_one() {
        // Listing a file fails like a refused folder does, on every platform.
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("not-a-folder");
        std::fs::write(&root, b"x").unwrap();
        assert_eq!(measure(&root, Strategy::Contents, None).unreadable, 1);

        let target = Target {
            category: CleanupCategory::ShaderCache,
            root,
            strategy: Strategy::Contents,
        };
        let found = measure_category(target.category, [&target].into_iter(), None, false);
        assert_eq!(found.unreadable, 1);
        assert!(found.note.unwrap().contains("could not be read"));
    }

    /// Everything the test just wrote is older than this.
    fn everything_is_old() -> Option<SystemTime> {
        Some(SystemTime::now() + Duration::from_secs(3600))
    }

    #[test]
    fn a_recent_file_keeps_the_whole_entry_it_is_in() {
        let dir = tempfile::tempdir().unwrap();
        let unpacked = dir.path().join("installer").join("deep");
        std::fs::create_dir_all(&unpacked).unwrap();
        std::fs::write(unpacked.join("setup.dat"), [0u8; 100]).unwrap();
        std::fs::write(dir.path().join("loose.tmp"), [0u8; 10]).unwrap();

        let cutoff = cutoff_for(Duration::from_secs(3600));
        let found = measure(dir.path(), Strategy::Contents, cutoff);
        assert_eq!((found.bytes, found.files, found.kept_bytes), (0, 0, 110));
        let mut outcome = CleanupOutcome::default();
        remove_matching(dir.path(), Strategy::Contents, cutoff, &mut outcome);
        assert_eq!(outcome.removed_files, 0);
        assert!(unpacked.join("setup.dat").exists());
        assert!(dir.path().join("loose.tmp").exists());

        let found = measure(dir.path(), Strategy::Contents, everything_is_old());
        assert_eq!((found.bytes, found.files, found.kept_bytes), (110, 2, 0));
        let mut outcome = CleanupOutcome::default();
        remove_matching(
            dir.path(),
            Strategy::Contents,
            everything_is_old(),
            &mut outcome,
        );
        assert_eq!((outcome.removed_bytes, outcome.removed_files), (110, 2));
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    /// An archive's files keep their old date; the unpacked copy is new.
    #[cfg(windows)]
    #[test]
    fn a_new_file_with_an_old_date_is_recent() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("unpacked.dll");
        let file = std::fs::File::create(&path).unwrap();
        file.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000))
            .unwrap();
        drop(file);
        let meta = std::fs::symlink_metadata(&path).unwrap();
        assert!(is_recent(&meta, cutoff_for(Duration::from_secs(3600))));
    }

    /// A folder link that needs no special rights to create.
    fn link_dir(target: &Path, link: &Path) {
        #[cfg(windows)]
        {
            let made = std::process::Command::new("cmd")
                .args(["/c", "mklink", "/J"])
                .arg(link)
                .arg(target)
                .output()
                .unwrap();
            assert!(made.status.success());
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(target, link).unwrap();
    }

    #[test]
    fn a_link_inside_a_cache_goes_and_its_target_stays() {
        let dir = tempfile::tempdir().unwrap();
        let precious = dir.path().join("precious");
        let cache = dir.path().join("cache");
        std::fs::create_dir_all(&precious).unwrap();
        std::fs::create_dir_all(&cache).unwrap();
        std::fs::write(precious.join("photo.jpg"), b"x").unwrap();
        link_dir(&precious, &cache.join("link"));

        assert_eq!(measure(&cache, Strategy::Contents, None).files, 0);
        let mut outcome = CleanupOutcome::default();
        remove_matching(&cache, Strategy::Contents, None, &mut outcome);
        assert!(outcome.skipped.is_empty(), "{:?}", outcome.skipped);
        assert!(std::fs::symlink_metadata(cache.join("link")).is_err());
        assert!(precious.join("photo.jpg").exists());
    }

    #[test]
    fn a_root_reached_through_a_link_is_not_touched() {
        let dir = tempfile::tempdir().unwrap();
        let precious = dir.path().join("precious");
        std::fs::create_dir_all(precious.join("Cache")).unwrap();
        std::fs::write(precious.join("Cache").join("photo.jpg"), b"x").unwrap();
        let home = dir.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        let link = home.join("app");
        link_dir(&precious, &link);

        // The root itself is the link.
        let mut outcome = CleanupOutcome::default();
        remove_matching(&link, Strategy::Contents, None, &mut outcome);
        assert_eq!(outcome.skipped.len(), 1);
        assert!(precious.join("Cache").join("photo.jpg").exists());

        // A folder above it is.
        assert_eq!(
            link_on_the_way(&link.join("Cache"), Some(&home)),
            Some(link)
        );
        assert_eq!(link_on_the_way(&home, Some(&home)), None);
    }

    /// Turn an empty folder into a junction where it is, as anybody can who
    /// may write in it.
    #[cfg(windows)]
    fn turn_into_link(folder: &Path, target: &Path) -> std::io::Result<()> {
        use std::os::windows::ffi::OsStrExt;
        use std::os::windows::fs::OpenOptionsExt;
        use std::os::windows::io::AsRawHandle;
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn DeviceIoControl(
                device: *mut std::ffi::c_void,
                code: u32,
                input: *const u8,
                input_size: u32,
                output: *mut u8,
                output_size: u32,
                returned: *mut u32,
                overlapped: *mut std::ffi::c_void,
            ) -> i32;
        }
        const FSCTL_SET_REPARSE_POINT: u32 = 0x0009_00a4;
        const FILE_WRITE_ATTRIBUTES: u32 = 0x100;
        const NOT_FOLLOWED: u32 = 0x0220_0000;

        let to: Vec<u16> = std::ffi::OsStr::new(r"\??\")
            .encode_wide()
            .chain(target.as_os_str().encode_wide())
            .collect();
        let bytes = to.len() as u16 * 2;
        // Where the name is and how long, twice, then both with their ends.
        let mut data: Vec<u16> = vec![0, bytes, bytes + 2, 0];
        data.extend(to);
        data.extend([0, 0]);
        let mut input = 0xa000_0003u32.to_le_bytes().to_vec();
        input.extend((data.len() as u16 * 2).to_le_bytes());
        input.extend([0, 0]);
        input.extend(data.iter().flat_map(|c| c.to_le_bytes()));

        let folder = std::fs::OpenOptions::new()
            .access_mode(FILE_WRITE_ATTRIBUTES)
            .custom_flags(NOT_FOLLOWED)
            .open(folder)?;
        let mut returned = 0;
        // SAFETY: the handle is open, and the input has the given size.
        let done = unsafe {
            DeviceIoControl(
                folder.as_raw_handle(),
                FSCTL_SET_REPARSE_POINT,
                input.as_ptr(),
                input.len() as u32,
                std::ptr::null_mut(),
                0,
                &mut returned,
                std::ptr::null_mut(),
            )
        };
        if done == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn a_pinned_folder_cannot_be_put_elsewhere() {
        let dir = tempfile::tempdir().unwrap();
        let precious = dir.path().join("precious");
        std::fs::create_dir(&precious).unwrap();
        std::fs::write(precious.join("photo.jpg"), b"x").unwrap();
        let above = dir.path().join("above");
        let root = above.join("root");
        std::fs::create_dir_all(&root).unwrap();

        let pinned = odysync_core::files::Pinned::new(&root).unwrap();
        assert!(turn_into_link(&root, &precious).is_err());
        assert!(std::fs::rename(&root, dir.path().join("moved")).is_err());
        assert!(std::fs::rename(&above, dir.path().join("moved")).is_err());
        assert!(std::fs::remove_file(root.join(pinned.name())).is_err());

        // Without it, the same is allowed: this is what it is there for.
        drop(pinned);
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
        turn_into_link(&root, &precious).unwrap();
        assert!(root.join("photo.jpg").exists());
        assert!(odysync_core::files::Pinned::new(&root).is_err());
        assert_eq!(std::fs::read_dir(&precious).unwrap().count(), 1);
    }

    #[cfg(windows)]
    #[test]
    fn with_more_rights_a_root_that_lies_elsewhere_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let precious = dir.path().join("precious");
        std::fs::create_dir_all(precious.join("Cache")).unwrap();
        std::fs::write(precious.join("Cache").join("photo.jpg"), b"x").unwrap();
        // Not in the user's folder, where links are looked for anyway.
        link_dir(&precious, &dir.path().join("service"));
        let clean = |root: &Path| {
            let mut outcome = CleanupOutcome::default();
            remove_matching_as(root, Strategy::Contents, None, true, &mut outcome);
            (outcome.removed_files, outcome.skipped.len())
        };
        assert_eq!(clean(&dir.path().join("service").join("Cache")), (0, 1));
        assert!(precious.join("Cache").join("photo.jpg").exists());
        assert_eq!(clean(&dir.path().join("missing")), (0, 0));

        // Everything else goes, and nothing of ours stays.
        assert_eq!(clean(&precious.join("Cache")), (1, 0));
        assert_eq!(
            std::fs::read_dir(precious.join("Cache")).unwrap().count(),
            0
        );
    }

    /// Somebody swaps folders for links all the time while they are removed.
    #[cfg(windows)]
    #[test]
    fn a_folder_swapped_for_a_link_takes_nothing_with_it() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let dir = tempfile::tempdir().unwrap();
        let precious = dir.path().join("precious");
        std::fs::create_dir_all(precious.join("m")).unwrap();
        std::fs::write(precious.join("photo.jpg"), b"x").unwrap();
        std::fs::write(precious.join("m").join("a.dat"), b"x").unwrap();
        let root = dir.path().join("root");
        std::fs::create_dir(&root).unwrap();

        let done = AtomicBool::new(false);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                while !done.load(Ordering::Relaxed) {
                    // Never through a link, so whatever is missing in the end
                    // was not removed here.
                    let (app, other) = (root.join("app"), root.join("other"));
                    if std::fs::create_dir(&app).is_ok() {
                        let _ = turn_into_link(&app, &precious);
                    }
                    let _ = std::fs::create_dir(&other);
                    if std::fs::create_dir(other.join("m")).is_ok() {
                        let _ = turn_into_link(&other.join("m"), &precious);
                    }
                }
            });
            for _ in 0..300 {
                let mut outcome = CleanupOutcome::default();
                remove_matching_as(&root, Strategy::Contents, None, true, &mut outcome);
            }
            done.store(true, Ordering::Relaxed);
        });
        assert!(precious.join("photo.jpg").exists());
        assert!(precious.join("m").join("a.dat").exists());
    }

    #[test]
    fn nothing_is_offered_that_waits_for_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.bin"), [0u8; 50]).unwrap();
        let target = |category| Target {
            category,
            root: dir.path().to_path_buf(),
            strategy: Strategy::Contents,
        };

        let update = target(CleanupCategory::WindowsUpdateCache);
        let found = measure_category(update.category, [&update].into_iter(), None, true);
        assert!(!found.is_actionable());
        assert_eq!((found.bytes, found.kept_bytes), (0, 50));
        assert_eq!(found.said, [restart_first()]);
        assert_eq!(found.note, Some(restart_first().en));

        let shader = target(CleanupCategory::ShaderCache);
        let found = measure_category(shader.category, [&shader].into_iter(), None, true);
        assert_eq!((found.bytes, found.kept_bytes), (50, 0));
    }

    /// A folder as a program leaves it: some files on either side of the one
    /// that is in use.
    #[cfg(windows)]
    fn program_folder(cache: &Path) -> PathBuf {
        let folder = cache.join("app");
        std::fs::create_dir_all(folder.join("m")).unwrap();
        for name in ["a.dat", "m/used.dat", "z.dat"] {
            std::fs::write(folder.join(name), [0u8; 10]).unwrap();
        }
        folder
    }

    #[cfg(windows)]
    #[test]
    fn a_folder_with_an_open_file_is_kept_whole() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = tempfile::tempdir().unwrap();
        let folder = program_folder(dir.path());
        // Others may read and write it, but not delete it.
        let used = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1 | 2)
            .open(folder.join("m").join("used.dat"))
            .unwrap();

        let mut outcome = CleanupOutcome::default();
        remove_matching(dir.path(), Strategy::Contents, None, &mut outcome);
        assert_eq!(measure_tree(&folder, None).0.files, 3, "half deleted");
        assert_eq!((outcome.removed_files, outcome.skipped.len()), (0, 1));

        drop(used);
        let mut outcome = CleanupOutcome::default();
        remove_matching(dir.path(), Strategy::Contents, None, &mut outcome);
        assert_eq!((outcome.removed_files, outcome.removed_bytes), (3, 30));
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[cfg(windows)]
    #[test]
    fn a_folder_a_program_runs_from_is_kept_whole() {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let dir = tempfile::tempdir().unwrap();
        let folder = program_folder(dir.path());
        let program = folder.join("m").join("program.exe");
        std::fs::copy(windows_dir().join(r"System32\cmd.exe"), &program).unwrap();
        // Waits for input that never comes.
        let mut running = std::process::Command::new(&program)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .unwrap();

        let mut outcome = CleanupOutcome::default();
        remove_matching(dir.path(), Strategy::Contents, None, &mut outcome);
        let left = measure_tree(&folder, None).0.files;
        running.kill().unwrap();
        running.wait().unwrap();
        assert_eq!(left, 4, "half deleted");
        assert_eq!((outcome.removed_files, outcome.skipped.len()), (0, 1));
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn cleaning_waits_for_a_restart_too() {
        use std::os::windows::fs::FileTimesExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("left-over.tmp");
        let long_ago = SystemTime::now() - Duration::from_secs(48 * 60 * 60);
        let old = std::fs::FileTimes::new()
            .set_modified(long_ago)
            .set_created(long_ago);
        std::fs::File::create(&path)
            .unwrap()
            .set_times(old)
            .unwrap();
        let clean = |restart_pending| {
            let target = Target {
                category: CleanupCategory::TempFiles,
                root: dir.path().to_path_buf(),
                strategy: Strategy::Contents,
            };
            clean_targets(
                vec![target.category],
                None,
                vec![target],
                restart_pending,
                Reach::Everything,
            )
        };

        let results = clean(true).await;
        assert_eq!(results[0].1.skipped_said, [restart_first()]);
        assert!(path.exists());

        // The restart was the only thing in the way.
        let results = clean(false).await;
        assert_eq!(results[0].1.removed_files, 1);
        assert!(!path.exists());
    }

    /// Git and Cargo leave such files; they are not in use.
    #[test]
    fn a_read_only_file_does_not_keep_its_folder() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("app");
        std::fs::create_dir(&folder).unwrap();
        let file = folder.join("object");
        std::fs::write(&file, b"x").unwrap();
        let mut rights = std::fs::metadata(&file).unwrap().permissions();
        rights.set_readonly(true);
        std::fs::set_permissions(&file, rights).unwrap();

        let mut outcome = CleanupOutcome::default();
        remove_whole(&folder, &mut outcome);
        assert!(outcome.skipped.is_empty(), "{:?}", outcome.skipped);
        assert!(!folder.exists());
    }

    #[test]
    fn what_an_interrupted_run_left_behind_goes_too() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["Cache", "Cache.odysync-old"] {
            std::fs::create_dir(dir.path().join(name)).unwrap();
            std::fs::write(dir.path().join(name).join("f"), b"x").unwrap();
        }
        let mut outcome = CleanupOutcome::default();
        remove_whole(&dir.path().join("Cache"), &mut outcome);
        assert!(outcome.skipped.is_empty(), "{:?}", outcome.skipped);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn only_a_certain_hard_disk_is_defragmented() {
        assert_eq!(operation_for("SSD"), Some("Retrim"));
        assert_eq!(operation_for("HDD"), Some("Defrag"));
        for unknown in ["Unspecified", "SCM", "", "0"] {
            assert_eq!(operation_for(unknown), None, "{unknown}");
            // It is named, not left out.
            let volume = VolumeOptimization::of("E:".into(), unknown.into());
            assert_eq!(volume.operation, "None");
            assert_eq!(volume.said.unwrap().args["drive"], "E:");
        }
        assert!(
            VolumeOptimization::of("C:".into(), "SSD".into())
                .said
                .is_none()
        );
    }
}
