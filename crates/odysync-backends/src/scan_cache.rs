//! What each source answered last time, kept on disk between scans.
//!
//! Two uses. The app shows these answers at once, marked with their age, while
//! the sources are asked again. And a source that was asked a moment ago, or
//! whose packages have not changed since, need not be asked a second time.
//!
//! Only answers are stored, never failures: "could not look" must not come
//! back later as "nothing found". And nothing here decides an installation:
//! every `apply` reads the installed version and the offered one again.

use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use odysync_core::model::{BackendKind, UpdateCandidate};
use serde::{Deserialize, Serialize};

use crate::scan::SourceScan;

/// A source that answered this recently is not asked again, unless the user
/// wants it to be. Opening the window twice is no reason for two scans.
pub const RECENT: Duration = Duration::from_secs(10 * 60);

/// The same for developer packages (pip, npm, cargo, go) when nothing was
/// installed or removed since. They are the slowest to ask and are never
/// updated without somebody choosing them.
pub const UNCHANGED: Duration = Duration::from_secs(6 * 60 * 60);

/// Older answers say more about the past than about now.
const FORGET: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// Another version of Odysync knows other programs and reads other formats.
const WRITTEN_BY: &str = env!("CARGO_PKG_VERSION");

/// One source's last answer.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    /// Seconds since 1970.
    pub checked_at: u64,
    /// [`local_state`] when it was asked.
    state: Option<u64>,
    pub candidates: Vec<UpdateCandidate>,
}

/// The last answer of every source, by backend id.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ScanCache {
    written_by: String,
    sources: BTreeMap<String, Entry>,
}

/// Seconds since 1970.
pub fn now() -> u64 {
    seconds(SystemTime::now())
}

fn seconds(at: SystemTime) -> u64 {
    at.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl ScanCache {
    /// Read the file at `path`. Anything unreadable, or written by another
    /// version, is the same as no file.
    pub fn load(path: &Path) -> Self {
        let cache: Self = std::fs::read(path)
            .ok()
            .and_then(|raw| serde_json::from_slice(&raw).ok())
            .unwrap_or_default();
        if cache.written_by == WRITTEN_BY {
            cache.without_expired(now())
        } else {
            Self::default()
        }
    }

    fn without_expired(mut self, now: u64) -> Self {
        self.sources
            .retain(|_, e| age(e, now).is_some_and(|a| a < FORGET));
        self
    }

    /// Write-then-rename, so an interrupted write leaves the old file.
    pub fn save(&mut self, path: &Path) -> std::io::Result<()> {
        self.written_by = WRITTEN_BY.to_string();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec(self)?)?;
        std::fs::rename(&tmp, path)
    }

    pub fn get(&self, kind: BackendKind) -> Option<&Entry> {
        self.sources.get(kind.id())
    }

    /// Adopt what a scan found. A source that failed keeps its last answer,
    /// with the age that answer really has.
    pub fn adopt(&mut self, results: &[SourceScan]) {
        for source in results {
            if source.reused {
                continue;
            }
            if let Ok(found) = &source.result {
                self.sources.insert(
                    source.kind.id().to_string(),
                    Entry {
                        checked_at: source.checked_at,
                        state: source.state,
                        candidates: found.clone(),
                    },
                );
            }
        }
    }

    /// The answer of `kind` if asking again could not tell anything new worth
    /// the wait. `changed_at` is when Odysync itself last installed something.
    pub fn still_good(
        &self,
        kind: BackendKind,
        state: Option<u64>,
        changed_at: Option<u64>,
        now: u64,
    ) -> Option<&Entry> {
        let entry = self.get(kind)?;
        // Not "before": both are whole seconds.
        if changed_at.is_some_and(|c| c >= entry.checked_at) || entry.state != state {
            return None;
        }
        let limit = if kind.is_developer_package() && state.is_some() {
            UNCHANGED
        } else {
            RECENT
        };
        (age(entry, now)? < limit).then_some(entry)
    }
}

/// `None` for an answer from the future: the clock was changed.
fn age(entry: &Entry, now: u64) -> Option<Duration> {
    now.checked_sub(entry.checked_at).map(Duration::from_secs)
}

/// When Odysync, on any front-end, last installed something: every run that
/// installs writes the history file.
pub fn last_install(history: &Path) -> Option<u64> {
    std::fs::metadata(history)
        .and_then(|m| m.modified())
        .ok()
        .map(seconds)
}

/// A number that changes when something is installed, updated or removed
/// through `kind`. `None` when that cannot be told from files.
pub fn local_state(kind: BackendKind) -> Option<u64> {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    let mut seen = false;
    for path in state_files(kind) {
        if let Ok(meta) = std::fs::metadata(&path)
            && let Ok(modified) = meta.modified()
        {
            seen = true;
            (path, modified, meta.len()).hash(&mut hasher);
        }
    }
    seen.then(|| hasher.finish())
}

fn home(var: &str, fallback: &str) -> Option<PathBuf> {
    std::env::var_os(var)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| Some(directories::BaseDirs::new()?.home_dir().join(fallback)))
}

/// The files and folders whose modification time is `kind`'s state.
fn state_files(kind: BackendKind) -> Vec<PathBuf> {
    match kind {
        BackendKind::Cargo => home("CARGO_HOME", ".cargo")
            .map(|d| vec![d.join(".crates2.json"), d.join(".crates.toml")])
            .unwrap_or_default(),
        BackendKind::Go => match std::env::var_os("GOBIN").filter(|v| !v.is_empty()) {
            Some(dir) => vec![dir.into()],
            None => home("GOPATH", "go")
                .map(|d| vec![d.join("bin")])
                .unwrap_or_default(),
        },
        #[cfg(windows)]
        BackendKind::Pip => pip_folders(),
        #[cfg(windows)]
        BackendKind::Npm => std::env::var_os("APPDATA")
            .map(|d| npm_folders(&PathBuf::from(d).join(r"npm\node_modules")))
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// Every `site-packages` the `pip` on `PATH` can install into.
///
/// `pip.exe` sits in `<Python>\Scripts`. Any other layout is not guessed at.
#[cfg(windows)]
fn pip_folders() -> Vec<PathBuf> {
    let Some(pip) = odysync_core::proc::find("pip") else {
        return Vec::new();
    };
    let Some(site) = pip
        .parent()
        .and_then(Path::parent)
        .map(|python| python.join(r"Lib\site-packages"))
        .filter(|site| site.is_dir())
    else {
        return Vec::new();
    };
    let mut all = vec![site];
    // `pip install --user`: one folder per Python version.
    if let Some(user) = std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("Python")) {
        all.extend(folders_in(&user).map(|d| d.join("site-packages")));
    }
    all.sort();
    all
}

/// The global folder and, inside it, each `@scope`: updating a scoped package
/// changes only the latter.
#[cfg(windows)]
fn npm_folders(global: &Path) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = folders_in(global)
        .filter(|d| {
            d.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with('@'))
        })
        .collect();
    all.push(global.to_path_buf());
    all.sort();
    all
}

#[cfg(windows)]
fn folders_in(dir: &Path) -> impl Iterator<Item = PathBuf> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
}

#[cfg(test)]
mod tests {
    use super::*;
    use odysync_core::error::Error;
    use odysync_core::model::PackageId;
    use odysync_core::version::Version;

    const NOW: u64 = 2_000_000_000;

    fn candidate(kind: BackendKind) -> UpdateCandidate {
        UpdateCandidate {
            id: PackageId::new(kind, "tool"),
            name: "Tool".into(),
            installed: Version::parse("1.0"),
            available: Version::parse("1.1"),
            size_bytes: None,
            expected_sha256: None,
        }
    }

    fn answered(kind: BackendKind, checked_at: u64, state: Option<u64>) -> SourceScan {
        SourceScan {
            kind,
            name: kind.id().to_string(),
            elapsed: Duration::ZERO,
            checked_at,
            state,
            reused: false,
            result: Ok(vec![candidate(kind)]),
        }
    }

    fn cache(kind: BackendKind, checked_at: u64, state: Option<u64>) -> ScanCache {
        let mut cache = ScanCache::default();
        cache.adopt(&[answered(kind, checked_at, state)]);
        cache
    }

    const HOUR: u64 = 3600;

    #[test]
    fn a_source_asked_a_moment_ago_is_not_asked_again() {
        let kind = BackendKind::Direct;
        let good = |age| {
            cache(kind, NOW - age, None)
                .still_good(kind, None, None, NOW)
                .is_some()
        };
        assert!(good(60));
        assert!(!good(RECENT.as_secs()));
    }

    #[test]
    fn developer_packages_rest_longer_while_nothing_changed() {
        let kind = BackendKind::Pip;
        let cache = cache(kind, NOW - 2 * HOUR, Some(1));
        assert!(cache.still_good(kind, Some(1), None, NOW).is_some());
        assert!(cache.still_good(kind, Some(2), None, NOW).is_none());
        // Unknown is not "unchanged".
        assert!(cache.still_good(kind, None, None, NOW).is_none());
        assert!(
            cache
                .still_good(kind, Some(1), None, NOW + UNCHANGED.as_secs())
                .is_none()
        );
    }

    #[test]
    fn an_unknown_state_gets_the_short_time_only() {
        let kind = BackendKind::Pip;
        let cache = cache(kind, NOW - 2 * HOUR, None);
        assert!(cache.still_good(kind, None, None, NOW).is_none());
    }

    #[test]
    fn nothing_from_before_an_install_is_used() {
        let kind = BackendKind::Direct;
        let cache = cache(kind, NOW - 60, None);
        assert!(cache.still_good(kind, None, Some(NOW - 30), NOW).is_none());
        assert!(cache.still_good(kind, None, Some(NOW - 60), NOW).is_none());
        assert!(cache.still_good(kind, None, Some(NOW - 90), NOW).is_some());
    }

    #[test]
    fn an_answer_from_the_future_is_not_used() {
        let kind = BackendKind::Direct;
        let cache = cache(kind, NOW + HOUR, None);
        assert!(cache.still_good(kind, None, None, NOW).is_none());
        assert!(cache.without_expired(NOW).get(kind).is_none());
    }

    /// "Could not look" keeps the old answer at its real age instead of
    /// becoming "nothing found".
    #[test]
    fn a_failure_is_never_stored() {
        let kind = BackendKind::Direct;
        let mut cache = cache(kind, NOW - HOUR, None);
        let mut failed = answered(kind, NOW, None);
        failed.result = Err(Error::Cancelled);
        cache.adopt(&[failed]);
        let entry = cache.get(kind).expect("kept");
        assert_eq!(entry.checked_at, NOW - HOUR);
        assert_eq!(entry.candidates.len(), 1);

        let mut never = ScanCache::default();
        let mut failed = answered(kind, NOW, None);
        failed.result = Err(Error::Cancelled);
        never.adopt(&[failed]);
        assert!(never.get(kind).is_none());
    }

    #[test]
    fn a_reused_answer_does_not_become_younger() {
        let kind = BackendKind::Direct;
        let mut cache = cache(kind, NOW - 300, None);
        let mut reused = answered(kind, NOW, None);
        reused.reused = true;
        cache.adopt(&[reused]);
        assert_eq!(cache.get(kind).unwrap().checked_at, NOW - 300);
    }

    #[test]
    fn it_survives_the_disk_but_not_another_version() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scan-cache.json");
        assert!(ScanCache::load(&path).get(BackendKind::Npm).is_none());

        cache(BackendKind::Npm, now(), Some(7)).save(&path).unwrap();
        let read = ScanCache::load(&path);
        let entry = read.get(BackendKind::Npm).expect("read back");
        assert_eq!(entry.state, Some(7));
        assert_eq!(entry.candidates[0].available.raw(), "1.1");

        let other = std::fs::read_to_string(&path)
            .unwrap()
            .replace(WRITTEN_BY, "0.0.1");
        std::fs::write(&path, other).unwrap();
        assert!(ScanCache::load(&path).get(BackendKind::Npm).is_none());

        std::fs::write(&path, "{ not a cache").unwrap();
        assert!(ScanCache::load(&path).get(BackendKind::Npm).is_none());
    }

    #[cfg(windows)]
    #[test]
    fn a_scoped_npm_package_changes_the_state() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("@scope").join("tool")).unwrap();
        std::fs::create_dir_all(dir.path().join("plain")).unwrap();
        let folders = npm_folders(dir.path());
        assert!(folders.contains(&dir.path().join("@scope")));
        assert!(!folders.contains(&dir.path().join("plain")));
        assert!(folders.contains(&dir.path().to_path_buf()));
    }
}
