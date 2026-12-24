//! Caches that belong to one program: browsers, chat and game clients,
//! developer tools.
//!
//! Three rules on top of the ones every cleanup follows:
//!
//! 1. Only the cache folders themselves are named, never the profile they are
//!    in. Steam's `htmlcache` holds a browser's history and sign-ins next to
//!    its cache. A folder in which such a file does turn up is left alone.
//! 2. A cache goes whole or not at all, and only while its program is closed.
//!    A program that may be running counts as running.
//! 3. Unattended, a cache goes only from [`AUTOMATIC_FROM`] on: clearing a
//!    small one every week makes programs slower and frees nothing.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use odysync_core::cleanup::{
    AUTOMATIC_FROM, CleanupCategory, CleanupFinding, CleanupOutcome, CleanupPart,
    is_safe_cleanup_root,
};
use odysync_core::said::Said;

use super::{Measured, Reach, env_path, link_on_the_way, remove_whole, walk};

/// When a program's caches may go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Offer {
    /// Also unattended, from [`AUTOMATIC_FROM`] on.
    Automatic,
    /// Only when picked by name: it costs a download, or more.
    OnRequest,
    /// Shown, never removed.
    ReportOnly,
}

/// One program and the cache folders it has on this machine.
#[derive(Debug, Clone)]
pub(super) struct ProgramCache {
    pub(super) category: CleanupCategory,
    id: &'static str,
    name: &'static str,
    /// Names of the programs that use it, in lower case.
    programs: &'static [&'static str],
    dirs: Vec<PathBuf>,
    offer: Offer,
    /// Kept by a browser engine, so personal files may be close by.
    web: bool,
}

/// The names of all running programs in lower case, `None` when unknown.
pub(super) type Running = Option<HashSet<String>>;

impl ProgramCache {
    /// Unknown counts as running: not clearing a cache costs some space,
    /// breaking one that is in use costs more.
    fn is_running(&self, running: &Running) -> bool {
        running
            .as_ref()
            .is_none_or(|names| self.programs.iter().any(|p| names.contains(*p)))
    }

    /// What clearing it costs.
    fn consequence(&self) -> Said {
        match self.offer {
            Offer::Automatic => Said::new(
                "cleanup.part.cache",
                "Cached content only; sign-ins and settings stay. It loads slower once.",
            ),
            Offer::OnRequest if self.web => Said::new(
                "cleanup.part.cacheOnRequest",
                "Cached content only; sign-ins and settings stay. The next start takes longer.",
            ),
            Offer::OnRequest => Said::new(
                "cleanup.part.downloads",
                "Downloaded packages. They are fetched again when needed; until then, \
                 building without a network connection fails.",
            ),
            Offer::ReportOnly => Said::new(
                "cleanup.part.inUse",
                "Shown only: projects use these files directly.",
            ),
        }
    }

    /// The folders that are where they should be, and the reason for each that
    /// is not. What is in them is not looked at.
    fn folders(&self, home: Option<&Path>) -> (Vec<&Path>, Vec<Said>) {
        let mut usable = Vec::new();
        let mut refused = Vec::new();
        for dir in &self.dirs {
            if !dir.is_dir() {
                continue;
            }
            let why = if !is_safe_cleanup_root(dir) {
                Said::new("cleanup.skip.outside", "{path}: outside its cleanup root")
            } else if link_on_the_way(dir, home).is_some() {
                Said::new(
                    "cleanup.skip.link",
                    "{path}: leads somewhere else, left alone",
                )
            } else {
                usable.push(dir.as_path());
                continue;
            };
            refused.push(why.with("path", dir.display().to_string()));
        }
        (usable, refused)
    }

    /// Must a folder with this in it stay? Only a browser engine keeps
    /// personal files next to its cache; one that could not be read in full
    /// may hold them too.
    fn is_personal(&self, tree: &walk::Tree) -> bool {
        self.web && (tree.named || tree.found.unreadable > 0)
    }
}

/// Where browsers keep what must never go: history, cookies, passwords, and
/// what sites and programs store for themselves.
const PERSONAL: &[&str] = &[
    "cookies",
    "history",
    "login data",
    "login data for account",
    "web data",
    "local state",
    "local storage",
    "session storage",
    "indexeddb",
    "cookies.sqlite",
    "places.sqlite",
    "formhistory.sqlite",
    "logins.json",
    "key4.db",
];

/// May this be cleared while nobody is watching?
fn runs_unattended(offer: Offer, bytes: u64, running: bool) -> bool {
    offer == Offer::Automatic && !running && bytes >= AUTOMATIC_FROM
}

/// Measure the caches of one category, program by program.
///
/// The total is what clearing the category as a whole frees: not what waits
/// for its program to close, and not what has to be picked by name.
pub(super) fn measure(
    category: CleanupCategory,
    caches: &[ProgramCache],
    running: &Running,
    home: Option<&Path>,
) -> CleanupFinding {
    let mut finding = CleanupFinding::empty(category);
    let mut names: Vec<&str> = Vec::new();
    let caches: Vec<(&ProgramCache, Vec<&Path>)> = caches
        .iter()
        .filter(|c| c.category == category)
        .map(|c| (c, c.folders(home).0))
        .collect();
    // All programs in one go, so that no thread waits for the largest one.
    let folders = caches.iter().flat_map(|(_, folders)| folders);
    let folders = folders.map(|f| f.to_path_buf()).collect();
    let mut trees = walk::trees(folders, None, PERSONAL).into_iter();
    for (cache, folders) in caches {
        let mut found = Measured::default();
        for tree in trees.by_ref().take(folders.len()) {
            if !cache.is_personal(&tree) {
                found.add(tree.found);
            }
        }
        finding.unreadable += found.unreadable;
        if found.bytes == 0 {
            continue;
        }
        let is_running = cache.is_running(running);
        if cache.offer == Offer::Automatic {
            names.push(cache.name);
            if is_running {
                finding.kept_bytes += found.bytes;
            } else {
                finding.bytes += found.bytes;
                finding.file_count += found.files;
            }
        }
        let said = cache.consequence();
        finding.parts.push(CleanupPart {
            id: cache.id.into(),
            name: cache.name.into(),
            bytes: found.bytes,
            file_count: found.files,
            running: is_running,
            automatic: runs_unattended(cache.offer, found.bytes, is_running),
            report_only: cache.offer == Offer::ReportOnly,
            consequence: said.en.clone(),
            said,
        });
    }
    if finding.parts.is_empty() {
        return finding;
    }

    let mut notes = Vec::new();
    if !names.is_empty() {
        let note = if category == CleanupCategory::BrowserCache {
            Said::new(
                "cleanup.note.browsers",
                "{names}. Cached page assets only: cookies, logins and saved passwords are \
                 never touched. A browser that is running is skipped.",
            )
        } else {
            Said::new(
                "cleanup.note.apps",
                "{names}. Cached content only. A program that is running is skipped.",
            )
        };
        notes.push(note.with("names", names.join(", ")));
    }
    finding.with_notes(notes)
}

/// Clear one program's caches, if it is closed.
///
/// `running` is asked here and not once for all: clearing the one before may
/// have taken minutes, and the program may have been started since.
fn clear(
    cache: &ProgramCache,
    running: &Running,
    home: Option<&Path>,
    outcome: &mut CleanupOutcome,
) {
    let (mut usable, refused) = cache.folders(home);
    for why in refused {
        outcome.skip(why);
    }
    usable.retain(|dir| {
        let stays = cache.web && cache.is_personal(&walk::tree(dir, None, PERSONAL));
        if stays {
            outcome.skip(
                Said::new(
                    "cleanup.skip.personal",
                    "{path}: may hold more than a cache, left alone",
                )
                .with("path", dir.display().to_string()),
            );
        }
        !stays
    });
    if usable.is_empty() {
        return;
    }
    if cache.offer == Offer::ReportOnly {
        outcome.skip(super::report_only(cache.name));
        return;
    }
    if cache.is_running(running) {
        let why = if running.is_some() {
            Said::new(
                "cleanup.skip.running",
                "{name} is running; close it before clearing its cache",
            )
        } else {
            Said::new(
                "cleanup.skip.runningUnknown",
                "{name}: could not tell whether it is running, so its cache stays",
            )
        };
        outcome.skip(why.with("name", cache.name));
        return;
    }
    for dir in usable {
        remove_whole(dir, outcome);
    }
}

/// Clear the caches of one category: the ones named in `parts`, or without a
/// list those that cost nothing but a slower start.
pub(super) fn clean(
    category: CleanupCategory,
    parts: Option<&[String]>,
    caches: &[ProgramCache],
    running: &dyn Fn() -> Running,
    home: Option<&Path>,
    outcome: &mut CleanupOutcome,
) {
    for cache in caches.iter().filter(|c| c.category == category) {
        let wanted = match parts {
            Some(parts) => parts.iter().any(|p| p == cache.id),
            None => cache.offer == Offer::Automatic,
        };
        if wanted {
            clear(cache, &running(), home, outcome);
        }
    }
}

/// The names of all running programs, from one look at the whole list.
///
/// Programs of other users and elevated ones are included; asking for their
/// paths instead would leave them out.
#[cfg(windows)]
pub(super) fn running_programs() -> Running {
    use windows::Win32::Foundation::ERROR_NO_MORE_FILES;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows::core::Owned;

    let mut names = HashSet::new();
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    // SAFETY: the snapshot is a valid handle that `Owned` closes, and `entry`
    // carries its own size as both calls require.
    let end = unsafe {
        let snapshot = Owned::new(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?);
        let mut step = Process32FirstW(*snapshot, &mut entry);
        while step.is_ok() {
            let name = &entry.szExeFile;
            let length = name.iter().position(|c| *c == 0).unwrap_or(name.len());
            names.insert(String::from_utf16_lossy(&name[..length]).to_lowercase());
            step = Process32NextW(*snapshot, &mut entry);
        }
        step
    };
    // Any other end means that part of the list is missing.
    let complete = end.is_err_and(|e| e.code() == ERROR_NO_MORE_FILES.to_hresult());
    (complete && !names.is_empty()).then_some(names)
}

/// The names of all running programs. macOS lists full paths.
#[cfg(not(windows))]
pub(super) fn running_programs() -> Running {
    let out = std::process::Command::new("ps")
        .args(["-A", "-o", "comm="])
        .output()
        .ok()
        .filter(|out| out.status.success())?;
    let names: HashSet<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| line.trim().rsplit('/').next())
        .filter(|name| !name.is_empty())
        .map(str::to_lowercase)
        .collect();
    (!names.is_empty()).then_some(names)
}

/// Every program cache that may be looked at. All of them are the user's own.
pub(super) fn all(reach: Reach) -> Vec<ProgramCache> {
    match reach {
        Reach::Everything => known(),
        Reach::ComputerOnly => Vec::new(),
    }
}

/// Every program cache Odysync knows on this platform.
fn known() -> Vec<ProgramCache> {
    let mut out = browser_caches(&browsers());
    if cfg!(windows) {
        out.extend(windows_apps(&Folders {
            local: env_path("LOCALAPPDATA"),
            roaming: env_path("APPDATA"),
            profile: env_path("USERPROFILE"),
        }));
    }
    out
}

/// Is this the id of a program whose caches can be picked?
pub fn is_known_part(id: &str) -> bool {
    known().iter().any(|cache| cache.id == id)
}

/// Where Windows programs keep their data.
struct Folders {
    local: Option<PathBuf>,
    roaming: Option<PathBuf>,
    profile: Option<PathBuf>,
}

/// The caches of programs that are not browsers.
///
/// Not listed: Steam's `steamapps\downloading`. It looks like leftovers and is
/// a game that is still being downloaded. Nor Spotify, whose cache shares its
/// folder with the songs saved for listening offline, nor the JetBrains
/// programs, whose cache folder also holds the Local History of the user's
/// files.
fn windows_apps(folders: &Folders) -> Vec<ProgramCache> {
    let app = |id, name, programs, base: &Option<PathBuf>, inside: &[&str], offer, web| {
        base.as_ref().map(|base| ProgramCache {
            category: CleanupCategory::AppCaches,
            id,
            name,
            programs,
            dirs: inside.iter().map(|dir| base.join(dir)).collect(),
            offer,
            web,
        })
    };
    use Offer::{Automatic, OnRequest, ReportOnly};
    let Folders {
        local,
        roaming,
        profile,
    } = folders;
    [
        app(
            "discord",
            "Discord",
            &["discord.exe"],
            roaming,
            &[
                r"discord\Cache",
                r"discord\Code Cache",
                r"discord\GPUCache",
            ],
            Automatic,
            true,
        ),
        app(
            "steam",
            "Steam",
            &["steam.exe", "steamwebhelper.exe"],
            local,
            &[
                r"Steam\htmlcache\Cache",
                r"Steam\htmlcache\Code Cache",
                r"Steam\htmlcache\GPUCache",
                r"Steam\htmlcache\Default\Cache",
                r"Steam\htmlcache\Default\Code Cache",
                r"Steam\htmlcache\Default\GPUCache",
            ],
            Automatic,
            true,
        ),
        app(
            "vscode",
            "Visual Studio Code",
            &["code.exe"],
            roaming,
            &[
                r"Code\Cache",
                r"Code\CachedData",
                r"Code\CachedExtensionVSIXs",
                r"Code\Code Cache",
                r"Code\GPUCache",
            ],
            Automatic,
            true,
        ),
        app(
            "teams",
            "Microsoft Teams",
            &["ms-teams.exe"],
            local,
            &[
                r"Packages\MSTeams_8wekyb3d8bbwe\LocalCache\Microsoft\MSTeams\EBWebView\WV2Profile_tfw\Cache",
                r"Packages\MSTeams_8wekyb3d8bbwe\LocalCache\Microsoft\MSTeams\EBWebView\WV2Profile_tfw\Code Cache",
                r"Packages\MSTeams_8wekyb3d8bbwe\LocalCache\Microsoft\MSTeams\EBWebView\WV2Profile_tfw\GPUCache",
                r"Packages\MSTeams_8wekyb3d8bbwe\LocalCache\Microsoft\MSTeams\EBWebView\WV2Profile_tfl\Cache",
                r"Packages\MSTeams_8wekyb3d8bbwe\LocalCache\Microsoft\MSTeams\EBWebView\WV2Profile_tfl\Code Cache",
                r"Packages\MSTeams_8wekyb3d8bbwe\LocalCache\Microsoft\MSTeams\EBWebView\WV2Profile_tfl\GPUCache",
            ],
            OnRequest,
            true,
        ),
        app(
            "slack",
            "Slack",
            &["slack.exe"],
            roaming,
            &[r"Slack\Cache", r"Slack\Code Cache", r"Slack\GPUCache"],
            OnRequest,
            true,
        ),
        // Epic's own advice is to delete the `webcache` folders whole. That
        // signs the user out: cookies and storage are in there as well.
        app(
            "epic",
            "Epic Games Launcher",
            &["epicgameslauncher.exe", "epicwebhelper.exe"],
            local,
            &[
                r"EpicGamesLauncher\Saved\webcache\Cache",
                r"EpicGamesLauncher\Saved\webcache\Code Cache",
                r"EpicGamesLauncher\Saved\webcache\GPUCache",
                r"EpicGamesLauncher\Saved\webcache_4147\Cache",
                r"EpicGamesLauncher\Saved\webcache_4147\Code Cache",
                r"EpicGamesLauncher\Saved\webcache_4147\GPUCache",
                r"EpicGamesLauncher\Saved\webcache_4430\Cache",
                r"EpicGamesLauncher\Saved\webcache_4430\Code Cache",
                r"EpicGamesLauncher\Saved\webcache_4430\GPUCache",
            ],
            OnRequest,
            true,
        ),
        app(
            "npm",
            "npm",
            &["node.exe"],
            local,
            &[r"npm-cache\_cacache"],
            OnRequest,
            false,
        ),
        app(
            "yarn",
            "Yarn",
            &["node.exe"],
            local,
            &[r"Yarn\Cache"],
            OnRequest,
            false,
        ),
        app(
            "pip",
            "pip",
            &["python.exe", "pythonw.exe", "py.exe", "pip.exe"],
            local,
            &[r"pip\cache"],
            OnRequest,
            false,
        ),
        app(
            "uv",
            "uv",
            &["uv.exe", "uvx.exe"],
            local,
            &[r"uv\cache"],
            OnRequest,
            false,
        ),
        app(
            "cargo",
            "Cargo",
            &["cargo.exe", "rustc.exe", "rust-analyzer.exe"],
            profile,
            &[r".cargo\registry\cache", r".cargo\registry\src"],
            OnRequest,
            false,
        ),
        app(
            "gradle",
            "Gradle",
            &["java.exe", "javaw.exe", "studio64.exe", "idea64.exe"],
            profile,
            &[r".gradle\caches"],
            OnRequest,
            false,
        ),
        app(
            "nuget-http",
            "NuGet",
            &["dotnet.exe", "nuget.exe", "msbuild.exe", "devenv.exe"],
            local,
            &[r"NuGet\v3-cache"],
            OnRequest,
            false,
        ),
        app(
            "nuget-packages",
            "NuGet packages",
            &["dotnet.exe", "nuget.exe", "msbuild.exe", "devenv.exe"],
            profile,
            &[r".nuget\packages"],
            ReportOnly,
            false,
        ),
    ]
    .into_iter()
    .flatten()
    .collect()
}

// ── Browsers ────────────────────────────────────────────────────────────────

/// A browser whose cache Odysync knows how to find.
struct Browser {
    id: &'static str,
    /// Display name.
    name: &'static str,
    /// Its program, in lower case.
    programs: &'static [&'static str],
    /// The folder whose subfolders are the browser's profiles.
    profiles_root: Option<PathBuf>,
    /// Cache folders in each profile. Never `Network`, `Cookies` or
    /// `Login Data`: those are what a user would be furious to lose.
    cache_dirs: &'static [&'static str],
}

/// The cache folders that exist right now, per browser.
fn browser_caches(browsers: &[Browser]) -> Vec<ProgramCache> {
    browsers
        .iter()
        .map(|browser| {
            let profiles = browser
                .profiles_root
                .iter()
                .filter_map(|root| std::fs::read_dir(root).ok())
                .flat_map(|entries| entries.flatten())
                .map(|entry| entry.path());
            ProgramCache {
                category: CleanupCategory::BrowserCache,
                id: browser.id,
                name: browser.name,
                programs: browser.programs,
                dirs: profiles
                    .flat_map(|profile| browser.cache_dirs.iter().map(move |dir| profile.join(dir)))
                    .filter(|dir| dir.is_dir())
                    .collect(),
                offer: Offer::Automatic,
                web: true,
            }
        })
        .collect()
}

fn browsers() -> Vec<Browser> {
    if cfg!(windows) {
        windows_browsers()
    } else if cfg!(target_os = "macos") {
        mac_browsers()
    } else {
        linux_browsers()
    }
}

fn windows_browsers() -> Vec<Browser> {
    let local = env_path("LOCALAPPDATA");
    let roaming = env_path("APPDATA");
    let under = |base: &Option<PathBuf>, parts: &[&str]| {
        base.as_ref()
            .map(|b| parts.iter().fold(b.clone(), |acc, p| acc.join(p)))
    };

    vec![
        Browser {
            id: "chrome",
            name: "Google Chrome",
            programs: &["chrome.exe"],
            profiles_root: under(&local, &["Google", "Chrome", "User Data"]),
            cache_dirs: &["Cache", "Code Cache", "GPUCache"],
        },
        Browser {
            id: "edge",
            name: "Microsoft Edge",
            programs: &["msedge.exe"],
            profiles_root: under(&local, &["Microsoft", "Edge", "User Data"]),
            cache_dirs: &["Cache", "Code Cache", "GPUCache"],
        },
        Browser {
            id: "brave",
            name: "Brave",
            programs: &["brave.exe"],
            profiles_root: under(&local, &["BraveSoftware", "Brave-Browser", "User Data"]),
            cache_dirs: &["Cache", "Code Cache", "GPUCache"],
        },
        Browser {
            id: "opera",
            name: "Opera",
            programs: &["opera.exe"],
            // One folder each for Opera and Opera GX. Newer versions have
            // `Default` in it, older ones do not. The profile is in Roaming.
            profiles_root: under(&local, &["Opera Software"]),
            cache_dirs: &[
                "Cache",
                "Code Cache",
                "GPUCache",
                r"Default\Cache",
                r"Default\Code Cache",
                r"Default\GPUCache",
            ],
        },
        Browser {
            id: "vivaldi",
            name: "Vivaldi",
            programs: &["vivaldi.exe"],
            profiles_root: under(&local, &["Vivaldi", "User Data"]),
            cache_dirs: &["Cache", "Code Cache", "GPUCache"],
        },
        Browser {
            id: "firefox",
            name: "Mozilla Firefox",
            programs: &["firefox.exe"],
            // Firefox keeps its cache under Local and its profiles under
            // Roaming; the cache tree mirrors the profile names.
            profiles_root: under(&local, &["Mozilla", "Firefox", "Profiles"])
                .or_else(|| under(&roaming, &["Mozilla", "Firefox", "Profiles"])),
            cache_dirs: &["cache2"],
        },
    ]
}

/// On macOS the caches live apart from the profiles, under
/// `~/Library/Caches`, laid out per profile like the profiles themselves.
fn mac_browsers() -> Vec<Browser> {
    let caches = env_path("HOME").map(|h| h.join("Library").join("Caches"));
    let under = |parts: &[&str]| {
        caches
            .as_ref()
            .map(|b| parts.iter().fold(b.clone(), |acc, p| acc.join(p)))
    };
    vec![
        Browser {
            id: "chrome",
            name: "Google Chrome",
            programs: &["google chrome"],
            profiles_root: under(&["Google", "Chrome"]),
            cache_dirs: &["Cache", "Code Cache"],
        },
        Browser {
            id: "edge",
            name: "Microsoft Edge",
            programs: &["microsoft edge"],
            profiles_root: under(&["Microsoft Edge"]),
            cache_dirs: &["Cache", "Code Cache"],
        },
        Browser {
            id: "firefox",
            name: "Mozilla Firefox",
            programs: &["firefox"],
            profiles_root: under(&["Firefox", "Profiles"]),
            cache_dirs: &["cache2"],
        },
    ]
}

/// On Linux, under `~/.cache` per the XDG base-directory spec.
fn linux_browsers() -> Vec<Browser> {
    let cache = env_path("XDG_CACHE_HOME").or_else(|| env_path("HOME").map(|h| h.join(".cache")));
    let under = |parts: &[&str]| {
        cache
            .as_ref()
            .map(|b| parts.iter().fold(b.clone(), |acc, p| acc.join(p)))
    };
    vec![
        Browser {
            id: "chrome",
            name: "Google Chrome",
            programs: &["chrome"],
            profiles_root: under(&["google-chrome"]),
            cache_dirs: &["Cache", "Code Cache"],
        },
        Browser {
            id: "chromium",
            name: "Chromium",
            programs: &["chromium"],
            profiles_root: under(&["chromium"]),
            cache_dirs: &["Cache", "Code Cache"],
        },
        Browser {
            id: "edge",
            name: "Microsoft Edge",
            programs: &["msedge"],
            profiles_root: under(&["microsoft-edge"]),
            cache_dirs: &["Cache", "Code Cache"],
        },
        Browser {
            id: "firefox",
            name: "Mozilla Firefox",
            programs: &["firefox"],
            profiles_root: under(&["mozilla", "firefox"]),
            cache_dirs: &["cache2"],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: PathBuf) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, [0u8; 10]).unwrap();
    }

    /// Nothing but this test is running.
    fn all_closed() -> Running {
        Some(HashSet::from(["odysync".to_string()]))
    }

    fn started(program: &str) -> Running {
        Some(HashSet::from([program.to_string()]))
    }

    fn clean_all(
        category: CleanupCategory,
        parts: Option<&[&str]>,
        caches: &[ProgramCache],
        running: &Running,
    ) -> CleanupOutcome {
        let parts: Option<Vec<String>> =
            parts.map(|parts| parts.iter().map(|p| p.to_string()).collect());
        let mut outcome = CleanupOutcome::default();
        clean(
            category,
            parts.as_deref(),
            caches,
            &|| running.clone(),
            None,
            &mut outcome,
        );
        outcome
    }

    /// A browser with two profiles, and what it must never lose.
    fn browser(root: &Path) -> Vec<ProgramCache> {
        for profile in ["Default", "Profile 1"] {
            let profile = root.join(profile);
            write(profile.join("Cache").join("Cache_Data").join("f_0001"));
            write(profile.join("Code Cache").join("js").join("index"));
            for personal in ["History", "Login Data", "Cookies", "Web Data"] {
                write(profile.join(personal));
            }
            write(profile.join("Network").join("Cookies"));
            write(profile.join("Local Storage").join("leveldb").join("LOG"));
        }
        write(root.join("Local State"));
        browser_caches(&[Browser {
            id: "chrome",
            name: "Google Chrome",
            programs: &["chrome.exe"],
            profiles_root: Some(root.to_path_buf()),
            cache_dirs: &["Cache", "Code Cache", "GPUCache"],
        }])
    }

    #[test]
    fn a_closed_browser_loses_its_cache_and_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("User Data");
        let caches = browser(&root);
        let found = measure(CleanupCategory::BrowserCache, &caches, &all_closed(), None);
        assert_eq!((found.bytes, found.file_count), (40, 4));
        assert_eq!(found.parts.len(), 1);
        assert_eq!(found.parts[0].id, "chrome");

        let outcome = clean_all(CleanupCategory::BrowserCache, None, &caches, &all_closed());
        assert_eq!((outcome.removed_bytes, outcome.removed_files), (40, 4));
        assert!(outcome.skipped.is_empty(), "{:?}", outcome.skipped);
        for profile in ["Default", "Profile 1"] {
            let profile = root.join(profile);
            assert!(!profile.join("Cache").exists());
            assert!(!profile.join("Code Cache").exists());
            for personal in ["History", "Login Data", "Cookies", "Web Data"] {
                assert!(profile.join(personal).exists(), "{personal} is gone");
            }
            assert!(profile.join("Network").join("Cookies").exists());
            assert!(profile.join("Local Storage").join("leveldb").exists());
        }
        assert!(root.join("Local State").exists());
    }

    #[test]
    fn a_browser_that_runs_or_may_run_keeps_its_cache() {
        let dir = tempfile::tempdir().unwrap();
        let caches = browser(dir.path());
        for (running, why) in [
            (started("chrome.exe"), "cleanup.skip.running"),
            (None, "cleanup.skip.runningUnknown"),
        ] {
            let found = measure(CleanupCategory::BrowserCache, &caches, &running, None);
            assert_eq!((found.bytes, found.kept_bytes), (0, 40));
            assert!(found.parts[0].running);
            assert!(!found.parts[0].automatic);

            let outcome = clean_all(CleanupCategory::BrowserCache, None, &caches, &running);
            assert_eq!(outcome.removed_files, 0);
            assert_eq!(outcome.skipped_said[0].id, why);
            assert!(dir.path().join("Default").join("Cache").exists());
        }
    }

    #[test]
    fn a_cache_folder_with_something_personal_in_it_stays() {
        for personal in ["Cookies", "History", "Login Data", "key4.db"] {
            let dir = tempfile::tempdir().unwrap();
            let caches = browser(dir.path());
            let cache = dir.path().join("Default").join("Cache");
            write(cache.join("deep").join(personal));

            let outcome = clean_all(CleanupCategory::BrowserCache, None, &caches, &all_closed());
            assert!(cache.join("deep").join(personal).exists());
            assert_eq!(outcome.skipped_said[0].id, "cleanup.skip.personal");
            // The other profile and the other folder are still cleared.
            assert_eq!(outcome.removed_files, 3);
        }
    }

    #[test]
    fn unattended_means_large_closed_and_harmless() {
        assert_eq!(AUTOMATIC_FROM, 500 * 1024 * 1024);
        assert!(runs_unattended(Offer::Automatic, AUTOMATIC_FROM, false));
        assert!(!runs_unattended(
            Offer::Automatic,
            AUTOMATIC_FROM - 1,
            false
        ));
        assert!(!runs_unattended(Offer::Automatic, u64::MAX, true));
        assert!(!runs_unattended(Offer::OnRequest, u64::MAX, false));
        assert!(!runs_unattended(Offer::ReportOnly, u64::MAX, false));
    }

    /// The complete list. A program has to be added here on purpose.
    #[test]
    fn only_these_programs_are_ever_cleared_unattended() {
        let here = || Some(PathBuf::from("x"));
        let automatic: Vec<_> = windows_apps(&Folders {
            local: here(),
            roaming: here(),
            profile: here(),
        })
        .into_iter()
        .filter(|cache| cache.offer == Offer::Automatic)
        .map(|cache| cache.id)
        .collect();
        assert_eq!(automatic, ["discord", "steam", "vscode"]);
    }

    /// Programs in the places Windows gives them.
    #[cfg(windows)]
    fn apps(root: &Path) -> Vec<ProgramCache> {
        let folders = Folders {
            local: Some(root.join("Local")),
            roaming: Some(root.join("Roaming")),
            profile: Some(root.join("Profile")),
        };
        let steam = root.join(r"Local\Steam\htmlcache\Default");
        write(steam.join(r"Cache\Cache_Data\f_0001"));
        write(steam.join("History"));
        write(steam.join("Login Data"));
        write(steam.join(r"Network\Cookies"));
        write(root.join(r"Local\Steam\htmlcache\Local State"));
        write(root.join(r"Roaming\discord\Cache\Cache_Data\f_0001"));
        write(root.join(r"Roaming\discord\settings.json"));
        write(root.join(r"Local\npm-cache\_cacache\index"));
        write(root.join(r"Profile\.nuget\packages\a.dll"));
        windows_apps(&folders)
    }

    #[cfg(windows)]
    #[test]
    fn an_app_loses_its_cache_and_keeps_its_profile() {
        let dir = tempfile::tempdir().unwrap();
        let caches = apps(dir.path());
        let found = measure(CleanupCategory::AppCaches, &caches, &all_closed(), None);
        let ids: Vec<_> = found.parts.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["discord", "steam", "npm", "nuget-packages"]);
        assert_eq!(found.bytes, 20, "only what goes without being picked");

        let outcome = clean_all(CleanupCategory::AppCaches, None, &caches, &all_closed());
        assert_eq!(outcome.removed_files, 2);
        let steam = dir.path().join(r"Local\Steam\htmlcache");
        assert!(!steam.join(r"Default\Cache").exists());
        assert!(!dir.path().join(r"Roaming\discord\Cache").exists());
        for kept in [
            r"Local\Steam\htmlcache\Default\History",
            r"Local\Steam\htmlcache\Default\Login Data",
            r"Local\Steam\htmlcache\Default\Network\Cookies",
            r"Local\Steam\htmlcache\Local State",
            r"Roaming\discord\settings.json",
            r"Local\npm-cache\_cacache\index",
            r"Profile\.nuget\packages\a.dll",
        ] {
            assert!(dir.path().join(kept).exists(), "{kept} is gone");
        }
    }

    /// Every browser and every app with a browser in it: personal files next
    /// to each cache folder that is named, and in the folder above it.
    #[cfg(windows)]
    #[test]
    fn no_cache_takes_cookies_or_storage_with_it() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let baits = [
            "Cookies",
            r"Network\Cookies",
            r"Local Storage\leveldb\LOG",
            r"IndexedDB\a",
            r"Service Worker\b",
            "Login Data",
        ];
        let mut caches = windows_apps(&Folders {
            local: Some(root.join("Local")),
            roaming: Some(root.join("Roaming")),
            profile: Some(root.join("Profile")),
        });
        caches.retain(|cache| cache.web);
        for cache in &caches {
            cache.dirs.iter().for_each(|d| write(d.join("f_0001")));
        }
        for mut browser in windows_browsers() {
            let place = root.join(browser.id);
            for cache in browser.cache_dirs {
                write(place.join("Profile").join(cache).join("f_0001"));
            }
            browser.profiles_root = Some(place);
            caches.extend(browser_caches(&[browser]));
        }
        let dirs: Vec<PathBuf> = caches.iter().flat_map(|c| c.dirs.clone()).collect();
        let kept: Vec<PathBuf> = dirs
            .iter()
            .flat_map(|dir| baits.map(|bait| dir.parent().unwrap().join(bait)))
            .collect();
        kept.iter().for_each(|bait| write(bait.clone()));

        let ids: Vec<&str> = caches.iter().map(|c| c.id).collect();
        for id in ["opera", "vivaldi", "slack", "epic", "chrome", "discord"] {
            assert!(ids.contains(&id), "{id}");
        }
        for category in [CleanupCategory::BrowserCache, CleanupCategory::AppCaches] {
            let outcome = clean_all(category, Some(&ids), &caches, &all_closed());
            assert!(outcome.skipped.is_empty(), "{:?}", outcome.skipped);
        }
        for dir in dirs {
            assert!(!dir.exists(), "{} is still there", dir.display());
        }
        for bait in kept {
            assert!(bait.exists(), "{} is gone", bait.display());
        }
    }

    #[cfg(windows)]
    #[test]
    fn only_the_picked_program_is_cleared() {
        let dir = tempfile::tempdir().unwrap();
        let caches = apps(dir.path());
        let outcome = clean_all(
            CleanupCategory::AppCaches,
            Some(&["npm", "nuget-packages"]),
            &caches,
            &started("discord.exe"),
        );
        assert_eq!(outcome.removed_files, 1);
        assert!(!dir.path().join(r"Local\npm-cache\_cacache").exists());
        assert!(dir.path().join(r"Roaming\discord\Cache").exists());
        // Picking it does not lift the rule.
        assert!(dir.path().join(r"Profile\.nuget\packages\a.dll").exists());
        assert_eq!(outcome.skipped_said[0].id, "cleanup.skip.reportOnly");
    }

    #[test]
    fn the_running_programs_can_be_listed() {
        let names = running_programs().expect("a list");
        // The test itself is always in it. Linux cuts names off after 15
        // characters.
        let this = std::env::current_exe().unwrap();
        let this = this.file_name().unwrap().to_string_lossy().to_lowercase();
        let start: String = this.chars().take(15).collect();
        assert!(names.iter().any(|name| name.starts_with(&start)), "{this}");
    }

    #[test]
    fn every_declared_browser_folder_is_a_cache() {
        for browser in browsers() {
            for dir in browser.cache_dirs {
                assert!(
                    dir.to_lowercase().contains("cache"),
                    "{} declares a non-cache directory: {dir}",
                    browser.name
                );
            }
        }
    }

    /// The names are compared in lower case.
    #[test]
    fn every_program_name_is_in_lower_case() {
        for cache in known() {
            for program in cache.programs {
                assert_eq!(*program, program.to_lowercase());
            }
        }
    }
}
