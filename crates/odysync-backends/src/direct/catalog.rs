//! The curated list of apps Odysync can update straight from their publisher.
//!
//! ## Why a curated catalog, and not "any app with a website"
//!
//! The alternative — guess a download page from an app's name, scrape a link,
//! run whatever it points at — is how update tools end up installing adware.
//! Every entry here names three things a human checked against the real
//! publisher before it was added:
//!
//! 1. **where the version and the download come from** — a GitHub repository
//!    or a vendor's own update API, never a third-party mirror;
//! 2. **who signs the installer** — the Authenticode signer the download must
//!    carry, matched exactly. A valid signature from anybody else is refused;
//! 3. **what kind of installer it is** — so it can be run silently, and so it
//!    is only ever run over an install of the *same* kind (see
//!    [`InstallerKind::compatible_with`]).
//!
//! Apps whose publisher does not sign installers (7-Zip, AutoHotkey, PeaZip,
//! qBittorrent and others at the time of writing) are deliberately
//! absent: with nothing to pin, the only remaining check would be "the bytes
//! match the hash next to them", which proves the download was not corrupted,
//! not who made it.
//!
//! Everything in this module is pure and runs in tests on every platform.

use std::collections::BTreeMap;

use odysync_core::version::Version;
use regex::Regex;
use serde::Deserialize;

use super::signer::Signer;

/// The catalog shipped inside the binary.
pub(super) const EMBEDDED: &str = include_str!("catalog.json");

#[derive(Debug, Clone, Deserialize)]
pub struct Catalog {
    pub schema: u32,
    /// The day of CISA's list that the `exploited` entries were checked with.
    #[serde(default)]
    pub exploited_checked: String,
    pub apps: Vec<CatalogApp>,
}

impl Catalog {
    /// The catalog compiled into this build.
    ///
    /// Parsed on every call: it is a few kilobytes, read once per scan, and
    /// keeping it out of a global means a test can never observe another
    /// test's mutation.
    pub fn embedded() -> Catalog {
        serde_json::from_str(EMBEDDED).expect("the embedded catalog is validated by tests")
    }

    pub fn find(&self, id: &str) -> Option<&CatalogApp> {
        self.apps.iter().find(|a| a.id == id)
    }

    /// The entry behind a native id without its scope, and which of several
    /// installs side by side is meant: `git`, `dotnet-desktop:8.0-x64`. `None`
    /// unless the entry is known and names an install the way it has to.
    pub fn find_install_id<'a>(&self, id: &'a str) -> Option<(&CatalogApp, Option<&'a str>)> {
        let (id, instance) = match id.split_once(':') {
            Some((id, instance)) => (id, Some(instance)),
            None => (id, None),
        };
        let plain = |i: &str| {
            (1..=32).contains(&i.len())
                && i.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
        };
        let entry = self.find(id)?;
        (entry.side_by_side == instance.is_some() && instance.is_none_or(plain))
            .then_some((entry, instance))
    }

    /// The catalog entry that describes `app`, if any.
    ///
    /// The first match wins, and the tests assert no installed program can
    /// match two entries, so order never decides anything.
    #[cfg(test)]
    pub fn match_installed(&self, app: &InstalledApp) -> Option<&CatalogApp> {
        self.apps.iter().find(|entry| entry.matches(app))
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct CatalogApp {
    /// Stable id, used in package ids, holds and the CLI.
    pub id: String,
    pub name: String,
    pub homepage: String,
    #[serde(rename = "match")]
    pub matcher: Matcher,
    pub source: Source,
    pub installer: InstallerKind,
    /// Arguments appended after the installer kind's own silent switches.
    #[serde(default)]
    pub extra_args: Vec<String>,
    /// Arguments that only one scope needs, under `user` and `machine`. Some
    /// publishers ship one installer for both and let a switch decide; without
    /// it a per-user program could be installed a second time for everybody.
    #[serde(default)]
    pub scope_args: BTreeMap<String, Vec<String>>,
    /// Whom a first install is for. Only where a real one, or a real computer,
    /// has shown it; without it the program is updated but not installed anew.
    #[serde(default)]
    pub installs_for: Option<Scope>,
    /// Subject CN or O the installer's code signature must carry.
    pub signer: String,
    /// The organisation in the same certificate, where the signer's name is
    /// too general to stand alone.
    #[serde(default)]
    pub signer_organization: Option<String>,
    /// How the path of the running program ends, for installs that do not
    /// record where they live. Windows Installer packages usually do not.
    #[serde(default)]
    pub processes: Vec<String>,
    /// Parts of the path of the updater the program brings along. While it
    /// runs, nothing is installed.
    #[serde(default)]
    pub updaters: Vec<String>,
    /// Several versions are installed next to each other, and each is updated
    /// for itself. The named groups `line` and `arch` tell them apart.
    #[serde(default)]
    pub side_by_side: bool,
    /// Holes attackers use, with the version that closes each.
    #[serde(default)]
    pub exploited: Vec<crate::exploited::ExploitedHole>,
}

impl CatalogApp {
    pub fn matches(&self, app: &InstalledApp) -> bool {
        self.matcher.matches(app) && self.installer.compatible_with(app.technology)
    }

    /// Who has to have signed the installer.
    pub fn signer(&self) -> Signer<'_> {
        Signer {
            name: &self.signer,
            organization: self.signer_organization.as_deref(),
        }
    }

    /// `app` if this entry is about it, with the architecture its name states.
    /// The registry only tells what the installer was.
    pub fn recognise(&self, mut app: InstalledApp) -> Option<InstalledApp> {
        if !self.matches(&app) {
            return None;
        }
        if let Some(arch) = self.matcher.part(&app, "arch") {
            app.arch = match arch.to_ascii_lowercase().as_str() {
                "x64" => "x64",
                "x86" => "x86",
                "arm64" | "aarch64" => "arm64",
                _ => return None,
            };
        }
        Some(app)
    }

    /// Which of several installs side by side `app` is: `8.0-x64`.
    pub fn instance(&self, app: &InstalledApp) -> Option<String> {
        if !self.side_by_side {
            return None;
        }
        let line = self.matcher.part(app, "line");
        Some(
            line.into_iter()
                .chain([app.arch.to_string()])
                .collect::<Vec<_>>()
                .join("-"),
        )
    }

    /// What `app` is called in lists and messages.
    pub fn name_of(&self, app: &InstalledApp) -> String {
        if !self.side_by_side {
            return self.name.clone();
        }
        match self.matcher.part(app, "line") {
            Some(line) => format!("{} {line} ({})", self.name, app.arch),
            None => format!("{} ({})", self.name, app.arch),
        }
    }

    /// An install this entry would update, for tests and the catalog tool.
    pub fn example(&self, scope: Scope, arch: &'static str) -> InstalledApp {
        let (display_name, version) = match &self.source {
            Source::Mozilla { .. } => {
                let arch = if arch == "arm64" { "AArch64" } else { arch };
                (format!("{} ({arch} en-US)", self.name), "0")
            }
            Source::DotnetDesktop => (
                format!("Microsoft Windows Desktop Runtime - 10.0.0 ({arch})"),
                "10.0.0",
            ),
            Source::Latest { .. } if self.side_by_side => {
                (format!("{} ({arch}) - 14.0.0", self.name), "14.0.0")
            }
            // Sources that stay on a line need one that is alive.
            Source::Nodejs => (self.name.clone(), "24.0.0"),
            Source::Github {
                same_line: Some(_), ..
            } => (self.name.clone(), "7.6.0"),
            _ => (self.name.clone(), "0"),
        };
        InstalledApp {
            display_name,
            display_version: Some(version.into()),
            publisher: None,
            scope,
            arch,
            technology: self.installer.technology(),
            install_dir: None,
            uninstall: None,
        }
    }

    /// The program and arguments that install `file` for `scope`.
    pub fn install_command(&self, scope: Scope, file: String) -> (String, Vec<String>) {
        let own = self.installer_args(scope);
        match self.installer {
            InstallerKind::Msi => {
                let mut args = vec!["/i".to_string(), file];
                args.extend(own);
                ("msiexec.exe".to_string(), args)
            }
            _ => (file, own),
        }
    }

    /// What the installer gets to see on top of the computer's variables.
    ///
    /// Firefox's silent installer starts the default browser agent and waits
    /// for it without a limit. The agent has a profile of its own, which stays
    /// behind when Firefox is replaced by ESR in the same folder. ESR is the
    /// older one of the two, and opens a message about that on every install
    /// until this variable allows it to go on. Nothing else reads it: during a
    /// silent install Firefox runs background tasks only, and those never open
    /// a profile somebody browses with.
    pub fn installer_variables(&self) -> &'static [(&'static str, &'static str)] {
        match &self.source {
            Source::Mozilla { product, .. } if product == "firefox" => {
                &[("MOZ_ALLOW_DOWNGRADE", "1")]
            }
            _ => &[],
        }
    }

    /// Everything the installer is started with, apart from its own path.
    fn installer_args(&self, scope: Scope) -> Vec<String> {
        self.installer
            .silent_args()
            .iter()
            .map(|s| s.to_string())
            .chain(self.extra_args.iter().cloned())
            .chain(
                self.scope_args
                    .get(scope.as_str())
                    .into_iter()
                    .flatten()
                    .cloned(),
            )
            .collect()
    }
}

/// How an entry recognises an installed program in the OS's own list.
#[derive(Debug, Clone, Deserialize)]
pub struct Matcher {
    /// Regex over the program's display name. The named groups `arch`, `lang`
    /// and `line` mark what the name says about this install.
    pub display_name: String,
    /// Optional regex over the publisher, for names generic enough to collide.
    #[serde(default)]
    pub publisher: Option<String>,
    /// Both, compiled when first needed: every entry is held against every
    /// installed program.
    #[serde(skip)]
    compiled: std::sync::OnceLock<(Option<Regex>, Option<Regex>)>,
}

impl Matcher {
    fn compiled(&self) -> &(Option<Regex>, Option<Regex>) {
        self.compiled.get_or_init(|| {
            let publisher = self.publisher.as_deref();
            (
                Regex::new(&self.display_name).ok(),
                publisher.and_then(|p| Regex::new(p).ok()),
            )
        })
    }

    pub fn matches(&self, app: &InstalledApp) -> bool {
        let (name, publisher) = self.compiled();
        if !name
            .as_ref()
            .is_some_and(|re| re.is_match(&app.display_name))
        {
            return false;
        }
        match (&self.publisher, &app.publisher, publisher) {
            (None, ..) => true,
            (Some(_), Some(publisher), Some(re)) => re.is_match(publisher),
            // An entry that asks for a publisher and an app that does not
            // declare one do not match: the publisher check exists because
            // the name alone was judged too generic.
            _ => false,
        }
    }

    /// What the named group `group` finds in the name of `app`.
    pub fn part(&self, app: &InstalledApp, group: &str) -> Option<String> {
        let found = self.compiled().0.as_ref()?.captures(&app.display_name)?;
        Some(found.name(group)?.as_str().to_string())
    }
}

/// Where the latest version and its installer come from.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Source {
    /// The latest non-prerelease GitHub release of `repo`.
    Github {
        repo: String,
        /// Regex over the tag with a named group `v`, and optionally `rev`.
        tag: String,
        /// Asset-name regex per CPU architecture.
        assets: BTreeMap<String, String>,
        /// Assets for a per-user install, where the publisher ships a separate
        /// per-user installer. Falls back to `assets`.
        #[serde(default)]
        user_assets: BTreeMap<String, String>,
        /// Stay on the installed line: how many leading version numbers must
        /// not change. For publishers who keep several lines alive and where
        /// the newest one is not simply the next update. PowerShell 7.7 no
        /// longer ships a Windows Installer package, 7.6 still does and still
        /// gets security fixes.
        #[serde(default)]
        same_line: Option<usize>,
    },
    /// A vendor JSON endpoint per `<scope>-<arch>`, returning one object.
    Json {
        endpoints: BTreeMap<String, String>,
        version_field: String,
        url_field: String,
        #[serde(default)]
        sha256_field: Option<String>,
        /// Every download URL must start with this.
        download_prefix: String,
    },
    /// Node.js release index, staying on the installed major line.
    Nodejs,
    /// Firefox and Thunderbird, on the channel the install is on.
    Mozilla {
        /// `firefox` or `thunderbird`.
        product: String,
        /// `release` or `esr`.
        channel: String,
        arches: Vec<String>,
    },
    /// Chrome's stable channel, once everybody gets a version.
    Chrome,
    /// .NET Desktop Runtime, staying on the installed line.
    DotnetDesktop,
    /// An address per architecture that always leads to the newest installer.
    Latest {
        urls: BTreeMap<String, String>,
        /// Where it has to lead to.
        download_prefix: String,
    },
    /// A page on which the publisher writes its versions: a list of files, an
    /// update feed, a line of text. See [`TextSource`].
    Text(TextSource),
}

/// Every named group of `version` can be used as `{name}` in the addresses,
/// and only after their host. `{file}` is the name of the installer.
#[derive(Debug, Clone, Deserialize)]
pub struct TextSource {
    pub page: String,
    /// Regex with a group `v`. The highest version it finds counts.
    pub version: String,
    /// The installer's address per architecture.
    pub files: BTreeMap<String, String>,
    /// How the installer records its version, where that is not `{v}`.
    #[serde(default)]
    pub recorded: Option<String>,
    /// Where the publisher names the checksum. Left out, nobody does and the
    /// signature is the only proof. Named but not found is an error.
    #[serde(default)]
    pub checksum: Option<PublishedChecksum>,
    /// Stay on the installed line for as long as the page lists it: how many
    /// leading version numbers make a line.
    #[serde(default)]
    pub same_line: Option<usize>,
    /// Where the publisher says which version a newcomer should take, if that
    /// is not the highest one. A first install starts on its line.
    #[serde(default)]
    pub recommended: Option<Recommended>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Recommended {
    pub page: String,
    /// Regex with a group `v`. The first one counts.
    pub version: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PublishedChecksum {
    pub page: String,
    /// Regex with a group `sha256` or `sha512`, in hex or base64.
    pub pattern: String,
}

/// The installer technologies Odysync knows how to run silently.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum InstallerKind {
    /// Nullsoft: `/S`.
    Nsis,
    /// Inno Setup: `/VERYSILENT` and friends.
    Inno,
    /// Windows Installer, through `msiexec /i`.
    Msi,
    /// A bundle of the WiX toolset: `/quiet`.
    Burn,
    /// A setup of the publisher's own. The entry names every switch.
    Exe,
}

impl InstallerKind {
    /// Whether an installer of this kind may be run over `installed`.
    ///
    /// Running an MSI over an app that was installed by an `.exe`, or the
    /// other way round, does not upgrade it: the two technologies keep
    /// separate records, so the result is a second copy beside the first and
    /// two entries in Settings → Apps. Audacity moving from Inno Setup to MSI
    /// between major versions is the real case this prevents. Refusing is the
    /// conservative answer — the user can still move across by hand.
    pub fn compatible_with(&self, installed: Technology) -> bool {
        self.technology() == installed
    }

    /// What an install by this kind of installer is recorded as.
    pub fn technology(&self) -> Technology {
        match self {
            InstallerKind::Msi => Technology::Msi,
            InstallerKind::Inno => Technology::Inno,
            InstallerKind::Burn => Technology::Burn,
            InstallerKind::Nsis | InstallerKind::Exe => Technology::Other,
        }
    }

    /// The silent-install argument list, without the installer path itself.
    pub fn silent_args(&self) -> &'static [&'static str] {
        match self {
            InstallerKind::Nsis => &["/S"],
            // `/SP-` skips the "this will install..." prompt that older Inno
            // versions show even in silent mode; `/NORESTART` leaves the
            // reboot decision to the user, whom Odysync tells.
            InstallerKind::Inno => &["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/SP-"],
            InstallerKind::Msi => &["/qn", "/norestart"],
            InstallerKind::Burn => &["/install", "/quiet", "/norestart"],
            InstallerKind::Exe => &[],
        }
    }
}

/// How an installed program was installed, as far as the OS records it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Technology {
    /// `WindowsInstaller = 1` on the uninstall entry.
    Msi,
    /// An uninstall key ending in `_is1`, which is Inno Setup's convention.
    Inno,
    /// An entry that names a bundle in Windows' package cache.
    Burn,
    /// Anything else — NSIS, custom installers.
    Other,
}

/// Who an installed program was installed for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    /// `HKEY_LOCAL_MACHINE`: every user; updating needs administrator rights.
    Machine,
    /// `HKEY_CURRENT_USER`: just this user.
    User,
}

impl Scope {
    pub fn as_str(&self) -> &'static str {
        match self {
            Scope::Machine => "machine",
            Scope::User => "user",
        }
    }
}

/// One program from the OS's list of installed software.
#[derive(Debug, Clone)]
pub struct InstalledApp {
    pub display_name: String,
    pub display_version: Option<String>,
    pub publisher: Option<String>,
    pub scope: Scope,
    /// `x64`, `x86` or `arm64`.
    pub arch: &'static str,
    pub technology: Technology,
    /// Where the program lives, when the OS knows. Used to refuse updating an
    /// app that is running.
    pub install_dir: Option<std::path::PathBuf>,
    /// The command that removes it. Some name their release channel there.
    pub uninstall: Option<String>,
}

/// The latest release a source offers. Asked by a scan, some sources only
/// tell the version; asked for an install, address and checksum as well.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub url: String,
    pub sha256: Option<String>,
    /// Microsoft names this one for .NET.
    pub sha512: Option<String>,
    pub size_bytes: Option<u64>,
    /// When the publisher released it, where it says so.
    pub published: Option<jiff::Timestamp>,
    /// The publisher calls it a security update.
    pub security: bool,
}

// ── Pure helpers used by the resolvers ──────────────────────────────────────

/// The version a release tag stands for, per the entry's tag pattern.
///
/// The named group `v` is the version. An optional `rev` group is a
/// distribution revision, appended only when it is not `1` — Git for Windows
/// tags `v2.56.0.windows.1` as `2.56.0` and `v2.56.0.windows.2` as
/// `2.56.0.2`, and that is exactly how its installer records the version, so
/// comparing like with like needs the same rule.
pub fn version_from_tag(pattern: &str, tag: &str) -> Option<String> {
    let re = Regex::new(pattern).ok()?;
    let caps = re.captures(tag.trim())?;
    let version = caps.name("v")?.as_str().to_string();
    match caps.name("rev").map(|m| m.as_str()) {
        None | Some("1") | Some("") => Some(version),
        Some(rev) => Some(format!("{version}.{rev}")),
    }
}

/// The newest stable release on the same line as `installed`.
///
/// `parts` is how many leading numbers make a line: 2 keeps 7.6.x on 7.6.
pub fn pick_github_release<'a>(
    releases: &'a serde_json::Value,
    tag_pattern: &str,
    installed: &str,
    parts: usize,
) -> Option<&'a serde_json::Value> {
    let line = |v: &str| -> Option<Vec<u64>> {
        let numbers: Vec<u64> = v
            .trim()
            .split('.')
            .take(parts)
            .map(str::parse)
            .collect::<Result<_, _>>()
            .ok()?;
        (numbers.len() == parts).then_some(numbers)
    };
    let wanted = line(installed)?;
    let flag = |r: &serde_json::Value, name: &str| {
        r.get(name).and_then(serde_json::Value::as_bool) == Some(true)
    };
    releases
        .as_array()?
        .iter()
        .filter(|r| !flag(r, "draft") && !flag(r, "prerelease"))
        .filter_map(|r| {
            let version = version_from_tag(tag_pattern, r.get("tag_name")?.as_str()?)?;
            (line(&version)? == wanted).then(|| (Version::parse(&version), r))
        })
        .reduce(|best, next| {
            if best.0.is_upgrade_to(&next.0) {
                next
            } else {
                best
            }
        })
        .map(|(_, r)| r)
}

/// The asset-name pattern for this scope and architecture.
pub fn asset_pattern<'a>(
    assets: &'a BTreeMap<String, String>,
    user_assets: &'a BTreeMap<String, String>,
    scope: Scope,
    arch: &str,
) -> Option<&'a String> {
    if scope == Scope::User
        && let Some(p) = user_assets.get(arch)
    {
        return Some(p);
    }
    assets.get(arch)
}

/// A GitHub asset digest as a bare lowercase SHA-256, if it is one.
///
/// GitHub reports `"sha256:<hex>"`. Anything else — another algorithm, a
/// truncated value — is dropped rather than half-trusted.
pub fn sha256_from_digest(digest: Option<&str>) -> Option<String> {
    let hex = digest?.strip_prefix("sha256:")?;
    is_sha256_hex(hex).then(|| hex.to_ascii_lowercase())
}

pub fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Whether a GitHub download URL belongs to `repo`'s own releases.
///
/// Asset URLs are taken from the API response, so this is the check that a
/// response cannot point the download at a different project.
pub fn is_release_asset_of(repo: &str, url: &str) -> bool {
    let prefix = format!("https://github.com/{repo}/releases/download/");
    url.len() > prefix.len() && url[..prefix.len()].eq_ignore_ascii_case(&prefix)
}

/// How long a publisher may take to add the files to a release. Telegram's
/// installers for 7.5.3 came four days after the release itself.
const FILES_FOLLOW_WITHIN: jiff::SignedDuration = jiff::SignedDuration::from_hours(7 * 24);

/// Whether a release without the wanted file is young enough that the file is
/// probably still on its way. An older one has renamed or dropped it.
pub fn files_may_follow(release: &serde_json::Value, now: jiff::Timestamp) -> bool {
    release
        .get("published_at")
        .and_then(|v| v.as_str())
        .and_then(|v| v.parse::<jiff::Timestamp>().ok())
        .is_some_and(|published| now.duration_since(published) < FILES_FOLLOW_WITHIN)
}

/// The newest release on the same major line as `installed`, from Node.js's
/// `index.json`.
///
/// Node's major lines are where its breaking changes live; moving someone from
/// 22 to 24 is a decision about their projects, not a patch. So the update
/// offered is always the latest patch of the line already installed.
pub fn pick_nodejs_release(index: &serde_json::Value, installed: &str) -> Option<String> {
    let major = installed.trim().trim_start_matches('v').split('.').next()?;
    if major.is_empty() || !major.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let prefix = format!("v{major}.");
    // index.json is ordered newest first.
    index.as_array()?.iter().find_map(|release| {
        let version = release.get("version")?.as_str()?;
        version
            .starts_with(&prefix)
            .then(|| version.trim_start_matches('v').to_string())
    })
}

/// The SHA-256 for `file` from a `SHASUMS256.txt` body.
pub fn sha256_from_shasums(body: &str, file: &str) -> Option<String> {
    body.lines().find_map(|line| {
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let name = parts.next()?;
        (name == file && is_sha256_hex(hash)).then(|| hash.to_ascii_lowercase())
    })
}

/// What ships and what is proposed, so that a test holds for an entry before
/// and after it is proven.
#[cfg(test)]
pub fn with_drafts() -> Catalog {
    let drafts: Catalog = serde_json::from_str(include_str!("../../catalog/drafts.json")).unwrap();
    let mut all = Catalog::embedded();
    all.apps.extend(drafts.apps);
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str, publisher: Option<&str>, technology: Technology) -> InstalledApp {
        InstalledApp {
            display_name: name.into(),
            display_version: Some("1.0".into()),
            publisher: publisher.map(str::to_string),
            scope: Scope::Machine,
            arch: "x64",
            technology,
            install_dir: None,
            uninstall: None,
        }
    }

    /// PowerShell's real list in November 2026: the newest release has no
    /// installer Odysync can use, the installed line still gets fixes.
    #[test]
    fn a_line_is_kept_when_the_publisher_moves_on() {
        let releases = serde_json::json!([
            { "tag_name": "v7.7.0", "draft": false, "prerelease": false },
            { "tag_name": "v7.6.9", "draft": false, "prerelease": false },
            { "tag_name": "v7.6.10", "draft": false, "prerelease": false },
            { "tag_name": "v7.6.11", "draft": true, "prerelease": false },
            { "tag_name": "v7.7.0-rc.1", "draft": false, "prerelease": true },
            { "tag_name": "v7.4.22", "draft": false, "prerelease": false },
        ]);
        let tag = r"^v(?P<v>\d+\.\d+\.\d+)$";
        let pick = |installed: &str| {
            pick_github_release(&releases, tag, installed, 2).and_then(|r| r["tag_name"].as_str())
        };
        assert_eq!(pick("7.6.8.0"), Some("v7.6.10"));
        assert_eq!(pick("7.4.1"), Some("v7.4.22"));
        assert_eq!(pick("7.5.0"), None, "a line nobody maintains any more");
        assert_eq!(pick("unknown"), None);
        assert_eq!(pick("7"), None);
    }

    /// Without it, "is it running?" has no answer for these and the check
    /// that protects an open program is skipped.
    #[test]
    fn every_windows_installer_entry_names_its_program() {
        for app in Catalog::embedded().apps {
            if app.installer == InstallerKind::Msi {
                assert!(!app.processes.is_empty(), "{} names no program", app.id);
            }
            for p in &app.processes {
                // LibreOffice itself runs as a `.bin`; its `.exe` only starts it.
                let program = p.to_ascii_lowercase();
                assert!(
                    program.ends_with(".exe") || program == "program\\soffice.bin",
                    "{p}"
                );
                assert!(!p.starts_with('\\'), "{p}");
            }
        }
    }

    #[test]
    fn the_embedded_catalog_parses_and_every_entry_is_complete() {
        let catalog = Catalog::embedded();
        assert_eq!(catalog.schema, 1);
        assert!(catalog.apps.len() >= 10);

        let mut ids: Vec<&str> = catalog.apps.iter().map(|a| a.id.as_str()).collect();
        let total = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), total, "two catalog entries share an id");

        for entry in &catalog.apps {
            assert!(
                entry
                    .id
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'),
                "{}: ids are lowercase-kebab",
                entry.id
            );
            assert!(!entry.signer.trim().is_empty(), "{}: no signer", entry.id);
            assert!(
                entry.homepage.starts_with("https://"),
                "{}: homepage",
                entry.id
            );
            Regex::new(&entry.matcher.display_name)
                .unwrap_or_else(|e| panic!("{}: bad name regex: {e}", entry.id));
            if let Some(p) = &entry.matcher.publisher {
                Regex::new(p).unwrap_or_else(|e| panic!("{}: bad publisher regex: {e}", entry.id));
            }
            for (scope, args) in &entry.scope_args {
                assert!(
                    ["user", "machine"].contains(&scope.as_str()) && !args.is_empty(),
                    "{}: scope_args {scope}",
                    entry.id
                );
            }
            match &entry.source {
                Source::Github {
                    repo,
                    tag,
                    assets,
                    user_assets,
                    ..
                } => {
                    assert_eq!(repo.split('/').count(), 2, "{}: repo", entry.id);
                    let re = Regex::new(tag).expect("tag regex");
                    assert!(
                        re.capture_names().any(|n| n == Some("v")),
                        "{}: the tag pattern has no `v` group",
                        entry.id
                    );
                    assert!(!assets.is_empty(), "{}: no assets", entry.id);
                    for pattern in assets.values().chain(user_assets.values()) {
                        Regex::new(pattern).expect("asset regex");
                    }
                    for arch in assets.keys().chain(user_assets.keys()) {
                        assert!(
                            ["x64", "x86", "arm64"].contains(&arch.as_str()),
                            "{}: unknown arch {arch}",
                            entry.id
                        );
                    }
                }
                Source::Json {
                    endpoints,
                    download_prefix,
                    ..
                } => {
                    assert!(download_prefix.starts_with("https://"));
                    for (key, url) in endpoints {
                        assert!(url.starts_with("https://"), "{}: {key}", entry.id);
                        let (scope, arch) = key.split_once('-').expect("scope-arch");
                        assert!(["user", "machine"].contains(&scope));
                        assert!(["x64", "x86", "arm64"].contains(&arch));
                    }
                }
                _ => complete(entry),
            }
        }
        for entry in with_drafts().apps {
            complete(&entry);
        }
    }

    /// What the entries with rules of their own have to name.
    fn complete(entry: &CatalogApp) {
        let known = |arch: &String| ["x64", "x86", "arm64"].contains(&arch.as_str());
        let groups: Vec<_> = Regex::new(&entry.matcher.display_name)
            .unwrap()
            .capture_names()
            .flatten()
            .map(str::to_string)
            .collect();
        let has = |group: &str| groups.iter().any(|g| g == group);
        match &entry.source {
            Source::Mozilla {
                product,
                channel,
                arches,
            } => {
                assert!(["firefox", "thunderbird"].contains(&product.as_str()));
                assert!(["release", "esr"].contains(&channel.as_str()));
                assert!(!arches.is_empty() && arches.iter().all(known));
                assert!(has("lang") && has("arch"), "{}", entry.id);
            }
            Source::DotnetDesktop => assert!(entry.side_by_side && has("line") && has("arch")),
            Source::Text(text) => {
                assert!(!text.files.is_empty() && text.files.keys().all(known));
                let version = Regex::new(&text.version).unwrap();
                let names: Vec<&str> = version.capture_names().flatten().collect();
                assert!(names.contains(&"v"), "{}", entry.id);
                let mut addresses = vec![&text.page];
                addresses.extend(text.files.values());
                if let Some(checksum) = &text.checksum {
                    addresses.push(&checksum.page);
                    let pattern = checksum.pattern.replace("{file}", "x").replace("{v}", "x");
                    let pattern = Regex::new(&pattern).unwrap();
                    assert!(
                        pattern
                            .capture_names()
                            .flatten()
                            .any(|n| ["sha256", "sha512"].contains(&n)),
                        "{}",
                        entry.id
                    );
                }
                for address in addresses {
                    let host = address.strip_prefix("https://").expect("https");
                    let (host, _) = host.split_once('/').expect("a path");
                    assert!(!host.contains(['{', '@']), "{}: {address}", entry.id);
                }
            }
            Source::Latest {
                urls,
                download_prefix,
            } => {
                assert!(!urls.is_empty() && urls.keys().all(known));
                assert!(urls.values().all(|u| u.starts_with("https://")));
                assert!(download_prefix.starts_with("https://") && download_prefix.ends_with('/'));
            }
            _ => {}
        }
        assert!(!entry.side_by_side || has("arch"), "{}", entry.id);
        // Without a switch such a setup would open its window.
        assert!(entry.installer != InstallerKind::Exe || !entry.extra_args.is_empty());
        for part in &entry.updaters {
            assert!(part.starts_with('\\') && part.ends_with('\\'), "{part}");
        }
    }

    /// As Windows lists them, with what each is taken for.
    #[test]
    fn the_large_programs_are_told_apart() {
        let entries = with_drafts().apps;
        let cases = [
            (
                "Mozilla Firefox (x64 de)",
                Technology::Other,
                "firefox",
                "x64",
            ),
            (
                "Mozilla Firefox (AArch64 en-US)",
                Technology::Other,
                "firefox",
                "arm64",
            ),
            (
                "Mozilla Firefox ESR (x86 pt-BR)",
                Technology::Other,
                "firefox-esr",
                "x86",
            ),
            (
                "Mozilla Thunderbird (x64 de)",
                Technology::Other,
                "thunderbird",
                "x64",
            ),
            (
                "Mozilla Thunderbird ESR (x64 de)",
                Technology::Other,
                "thunderbird-esr",
                "x64",
            ),
            ("Google Chrome", Technology::Other, "chrome", "x64"),
            (
                "Microsoft Visual C++ v14 Redistributable (x86) - 14.52.37025",
                Technology::Burn,
                "vc-redist:x86",
                "x86",
            ),
            (
                "Microsoft Visual C++ 2015-2022 Redistributable (x64) - 14.44.35211",
                Technology::Burn,
                "vc-redist:x64",
                "x64",
            ),
            (
                "Microsoft Windows Desktop Runtime - 8.0.29 (x64)",
                Technology::Burn,
                "dotnet-desktop:8.0-x64",
                "x64",
            ),
            (
                "Microsoft Windows Desktop Runtime - 10.0.16 (x86)",
                Technology::Burn,
                "dotnet-desktop:10.0-x86",
                "x86",
            ),
            (
                "Firefox Developer Edition (x64 de)",
                Technology::Other,
                "",
                "",
            ),
            ("Firefox Nightly (x64 de)", Technology::Other, "", ""),
            ("Mozilla Maintenance Service", Technology::Other, "", ""),
            ("Google Chrome Beta", Technology::Other, "", ""),
            // Chrome from the package for companies stays with that package.
            ("Google Chrome", Technology::Msi, "", ""),
            (
                "Microsoft Visual C++ 2013 Redistributable (x64) - 12.0.30501",
                Technology::Burn,
                "",
                "",
            ),
            (
                "Microsoft Windows Desktop Runtime - 11.0.0 Preview 3 (x64)",
                Technology::Burn,
                "",
                "",
            ),
        ];
        for (name, technology, expected, arch) in cases {
            let publisher = if name.contains("Microsoft") {
                "Microsoft Corporation"
            } else if name.contains("Google") {
                "Google LLC"
            } else {
                "Mozilla"
            };
            let installed = app(name, Some(publisher), technology);
            let hits: Vec<(String, &str)> = entries
                .iter()
                .filter_map(|e| {
                    let app = e.recognise(installed.clone())?;
                    let instance = e.instance(&app).map(|i| format!(":{i}"));
                    Some((
                        format!("{}{}", e.id, instance.unwrap_or_default()),
                        app.arch,
                    ))
                })
                .collect();
            let wanted: Vec<_> = [(expected.to_string(), arch)]
                .into_iter()
                .filter(|(id, _)| !id.is_empty())
                .collect();
            assert_eq!(hits, wanted, "{name}");
        }
    }

    #[test]
    fn every_entry_recognises_its_own_example() {
        for entry in with_drafts().apps {
            if matches!(entry.source, Source::Json { .. } | Source::Github { .. }) {
                continue;
            }
            let mut example = entry.example(Scope::Machine, "x64");
            example.publisher = entry
                .matcher
                .publisher
                .as_ref()
                .map(|p| p.trim_matches(['^', '$']).replace('\\', ""));
            assert!(entry.recognise(example).is_some(), "{}", entry.id);
        }
    }

    #[test]
    fn the_large_programs_start_exactly_these_commands() {
        const MOZILLA: &str = "file.bin /S /PreventRebootRequired=true /DesktopShortcut=false \
             /StartMenuShortcut=false /TaskbarShortcut=false /PrivateBrowsingShortcut=false \
             /InstallDirectoryPath={install_dir}";
        const BURN: &str = "file.bin /install /quiet /norestart";
        const CHROME: &str = "file.bin --do-not-launch-chrome --channel=stable";
        for entry in with_drafts().apps {
            let expected = match entry.id.as_str() {
                "firefox" | "firefox-esr" | "thunderbird" | "thunderbird-esr" => MOZILLA,
                "vc-redist" | "dotnet-desktop" => BURN,
                "chrome" => CHROME,
                _ => continue,
            };
            let everybody = match entry.id.as_str() {
                "chrome" => " --system-level",
                _ => "",
            };
            assert_eq!(command(&entry, Scope::User), expected, "{}", entry.id);
            assert_eq!(
                command(&entry, Scope::Machine),
                format!("{expected}{everybody}"),
                "{}",
                entry.id
            );
        }
    }

    #[test]
    fn only_firefox_may_go_on_with_a_newer_background_profile() {
        for entry in with_drafts().apps {
            let expected: &[_] = match entry.id.as_str() {
                "firefox" | "firefox-esr" => &[("MOZ_ALLOW_DOWNGRADE", "1")],
                _ => &[],
            };
            assert_eq!(entry.installer_variables(), expected, "{}", entry.id);
        }
    }

    /// The whole command, as one line, for `file.bin`.
    fn command(entry: &CatalogApp, scope: Scope) -> String {
        let (program, args) = entry.install_command(scope, "file.bin".into());
        format!("{program} {}", args.join(" "))
    }

    fn with_scope_args(id: &str) -> CatalogApp {
        let mut entry = Catalog::embedded().find(id).unwrap().clone();
        entry.scope_args = BTreeMap::from([
            ("user".into(), vec!["/CURRENTUSER".into()]),
            ("machine".into(), vec!["/ALLUSERS".into()]),
        ]);
        entry
    }

    #[test]
    fn a_program_for_one_user_is_updated_for_that_user_only() {
        assert_eq!(
            command(&with_scope_args("vscode"), Scope::User),
            "file.bin /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP- /MERGETASKS=!runcode /CURRENTUSER"
        );
    }

    #[test]
    fn a_program_for_everybody_is_updated_for_everybody() {
        assert_eq!(
            command(&with_scope_args("vscode"), Scope::Machine),
            "file.bin /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP- /MERGETASKS=!runcode /ALLUSERS"
        );
    }

    /// An entry may need a switch for one case only.
    #[test]
    fn a_scope_without_switches_gets_none() {
        let mut entry = with_scope_args("vscode");
        entry.scope_args.remove("machine");
        assert!(!command(&entry, Scope::Machine).contains("USER"));
        assert!(command(&entry, Scope::User).ends_with(" /CURRENTUSER"));
    }

    /// The commands of the entries that ship, word for word: whoever changes
    /// how arguments are put together sees here what it does to them.
    #[test]
    fn the_shipped_entries_start_exactly_these_commands() {
        const INNO: &str = "file.bin /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP-";
        const NSIS: &str = "file.bin /S";
        const MSI: &str = "msiexec.exe /i file.bin /qn /norestart";
        let expected: BTreeMap<&str, String> = BTreeMap::from([
            ("notepad-plus-plus", NSIS.to_string()),
            ("git", format!("{INNO} /NOCANCEL")),
            ("github-cli", MSI.to_string()),
            ("telegram-desktop", INNO.to_string()),
            ("keepassxc", MSI.to_string()),
            ("obs-studio", NSIS.to_string()),
            ("audacity", MSI.to_string()),
            ("handbrake", NSIS.to_string()),
            ("winmerge", INNO.to_string()),
            ("localsend", INNO.to_string()),
            ("rustdesk", MSI.to_string()),
            ("vscode", format!("{INNO} /MERGETASKS=!runcode")),
            ("nodejs", MSI.to_string()),
            ("powershell", MSI.to_string()),
            ("shotcut", INNO.to_string()),
            ("ollama", INNO.to_string()),
            ("nextcloud", MSI.to_string()),
            ("windirstat", MSI.to_string()),
            ("cmake", MSI.to_string()),
            ("greenshot", INNO.to_string()),
            ("obsidian", NSIS.to_string()),
            ("dbeaver", NSIS.to_string()),
            ("slack", "file.bin --silent".to_string()),
            (
                "powertoys",
                "file.bin /install /quiet /norestart".to_string(),
            ),
            ("calibre", MSI.to_string()),
            ("proton-vpn", INNO.to_string()),
            ("drawio", NSIS.to_string()),
            ("onlyoffice", INNO.to_string()),
            ("joplin", NSIS.to_string()),
            ("musescore", MSI.to_string()),
            ("cryptomator", MSI.to_string()),
            ("pdfsam", format!("{MSI} SKIPTHANKSPAGE=Yes")),
            ("vlc", NSIS.to_string()),
            ("wiztree", INNO.to_string()),
            ("cpu-z", INNO.to_string()),
            ("hwmonitor", INNO.to_string()),
            ("xnview-mp", INNO.to_string()),
            ("mp3tag", NSIS.to_string()),
            ("mediainfo", NSIS.to_string()),
            ("kdenlive", NSIS.to_string()),
            ("todoist", NSIS.to_string()),
            ("canva", NSIS.to_string()),
            ("streamlabs-desktop", NSIS.to_string()),
            ("tuta", NSIS.to_string()),
            ("simplenote", NSIS.to_string()),
            ("logseq", NSIS.to_string()),
            ("prusaslicer", INNO.to_string()),
            ("teamspeak3", NSIS.to_string()),
            ("plex", NSIS.to_string()),
            ("faststone-viewer", NSIS.to_string()),
            ("modrinth", NSIS.to_string()),
            ("xnconvert", INNO.to_string()),
            ("faststone-resizer", NSIS.to_string()),
            ("musicbrainz-picard", NSIS.to_string()),
            ("ausweisapp", MSI.to_string()),
            ("vortex", NSIS.to_string()),
            ("naps2", INNO.to_string()),
            ("anytype", NSIS.to_string()),
            ("appflowy", INNO.to_string()),
            ("elegoo-slicer", NSIS.to_string()),
            ("jan", NSIS.to_string()),
            ("kopia-ui", NSIS.to_string()),
            ("standard-notes", NSIS.to_string()),
            ("yaak", NSIS.to_string()),
            ("revo-uninstaller", INNO.to_string()),
            (
                "cyberduck",
                "file.bin /install /quiet /norestart".to_string(),
            ),
            ("notion-calendar", NSIS.to_string()),
            ("beeper", NSIS.to_string()),
            ("ente-photos", NSIS.to_string()),
            ("thorium-reader", NSIS.to_string()),
            ("pdf-xchange-editor", MSI.to_string()),
            ("pdfgear", INNO.to_string()),
            (
                "pale-moon",
                "file.bin /S /PreventRebootRequired=true".to_string(),
            ),
            ("picpick", NSIS.to_string()),
            ("xmedia-recode", INNO.to_string()),
            ("portfolio-performance", NSIS.to_string()),
            ("session", NSIS.to_string()),
            ("bruno", NSIS.to_string()),
            (
                "moonlight",
                "file.bin /install /quiet /norestart".to_string(),
            ),
            ("openshot", INNO.to_string()),
            ("libreoffice", MSI.to_string()),
            ("gimp", INNO.to_string()),
            ("putty", MSI.to_string()),
            ("signal", NSIS.to_string()),
            ("notion", NSIS.to_string()),
            ("wireshark", NSIS.to_string()),
            ("krita", NSIS.to_string()),
            ("go", MSI.to_string()),
            ("zoom", MSI.to_string()),
            ("mattermost", MSI.to_string()),
            ("beekeeper-studio", NSIS.to_string()),
            ("mongodb-compass", MSI.to_string()),
            ("bambu-studio", NSIS.to_string()),
            ("orcaslicer", NSIS.to_string()),
            ("yubico-authenticator", MSI.to_string()),
            ("trezor-suite", NSIS.to_string()),
            ("podman-desktop", NSIS.to_string()),
            ("zed", INNO.to_string()),
            ("rocket-chat", NSIS.to_string()),
            ("git-lfs", INNO.to_string()),
            ("azure-cli", MSI.to_string()),
            ("azure-storage-explorer", INNO.to_string()),
            ("heidisql", INNO.to_string()),
            ("anki", MSI.to_string()),
            (
                "zotero",
                "file.bin /S /InstallDirectoryPath={install_dir}".to_string(),
            ),
            (
                "vivaldi",
                "file.bin --vivaldi-silent --do-not-launch-chrome".to_string(),
            ),
        ]);
        // These ask who the program is for unless they are told.
        let for_whom = |id: &str, scope: Scope| match (id, scope) {
            (
                "greenshot" | "gimp" | "azure-storage-explorer" | "heidisql" | "teamspeak3",
                Scope::User,
            ) => " /CURRENTUSER",
            (
                "greenshot" | "gimp" | "azure-storage-explorer" | "heidisql" | "teamspeak3",
                Scope::Machine,
            ) => " /ALLUSERS",
            ("kdenlive", Scope::User) => " /CurrentUser",
            ("kdenlive", Scope::Machine) => " /AllUsers",
            (
                "obsidian" | "dbeaver" | "drawio" | "joplin" | "bruno" | "kopia-ui"
                | "beekeeper-studio" | "trezor-suite" | "podman-desktop" | "rocket-chat" | "tuta"
                | "logseq" | "thorium-reader",
                Scope::User,
            ) => " /currentuser",
            (
                "obsidian" | "dbeaver" | "drawio" | "joplin" | "bruno" | "kopia-ui"
                | "beekeeper-studio" | "trezor-suite" | "podman-desktop" | "rocket-chat" | "tuta"
                | "logseq" | "thorium-reader",
                Scope::Machine,
            ) => " /allusers",
            ("vivaldi", Scope::Machine) => " --system-level",
            _ => "",
        };
        let catalog = Catalog::embedded();
        for entry in &catalog.apps {
            if !matches!(
                entry.source,
                Source::Github { .. } | Source::Json { .. } | Source::Nodejs | Source::Text(_)
            ) {
                continue; // see `the_large_programs_start_exactly_these_commands`
            }
            for scope in [Scope::User, Scope::Machine] {
                assert_eq!(
                    command(entry, scope),
                    format!(
                        "{}{}",
                        expected[entry.id.as_str()],
                        for_whom(&entry.id, scope)
                    ),
                    "{} for {}",
                    entry.id,
                    scope.as_str()
                );
            }
        }
    }

    /// A program matching two entries would make the result depend on file
    /// order. Checked against a sample of real display names.
    #[test]
    fn real_display_names_match_exactly_one_entry_or_none() {
        let catalog = Catalog::embedded();
        let cases: &[(&str, Option<&str>, Technology, Option<&str>)] = &[
            (
                "Notepad++ (64-bit x64)",
                Some("Notepad++ Team"),
                Technology::Other,
                Some("notepad-plus-plus"),
            ),
            (
                "Git",
                Some("The Git Development Community"),
                Technology::Inno,
                Some("git"),
            ),
            (
                "GitHub CLI",
                Some("GitHub, Inc."),
                Technology::Msi,
                Some("github-cli"),
            ),
            (
                "GitHub Desktop",
                Some("GitHub, Inc."),
                Technology::Other,
                None,
            ),
            ("Git LFS", None, Technology::Inno, Some("git-lfs")),
            (
                "Telegram Desktop",
                Some("Telegram FZ-LLC"),
                Technology::Inno,
                Some("telegram-desktop"),
            ),
            (
                "Microsoft Visual Studio Code (User)",
                Some("Microsoft Corporation"),
                Technology::Inno,
                Some("vscode"),
            ),
            (
                "Microsoft Visual Studio Code",
                Some("Microsoft Corporation"),
                Technology::Inno,
                Some("vscode"),
            ),
            (
                "Node.js",
                Some("Node.js Foundation"),
                Technology::Msi,
                Some("nodejs"),
            ),
            (
                "Ollama version 0.40.25",
                Some("Ollama"),
                Technology::Inno,
                Some("ollama"),
            ),
            (
                "Nextcloud",
                Some("Nextcloud GmbH"),
                Technology::Msi,
                Some("nextcloud"),
            ),
            ("Nextcloud Talk", None, Technology::Msi, None),
            (
                "WinDirStat 2.9.3",
                None,
                Technology::Msi,
                Some("windirstat"),
            ),
            // The old one came with an NSIS installer.
            ("WinDirStat 1.1.2", None, Technology::Other, None),
            ("CMake", Some("Kitware"), Technology::Msi, Some("cmake")),
            (
                "Greenshot 1.3.328",
                Some("Greenshot"),
                Technology::Inno,
                Some("greenshot"),
            ),
            (
                "Obsidian",
                Some("Obsidian"),
                Technology::Other,
                Some("obsidian"),
            ),
            (
                "DBeaver 26.3.1",
                Some("DBeaver Corp"),
                Technology::Other,
                Some("dbeaver"),
            ),
            (
                "Microsoft Visual Studio Installer",
                None,
                Technology::Other,
                None,
            ),
        ];

        for (name, publisher, tech, expected) in cases {
            let installed = app(name, *publisher, *tech);
            let hits: Vec<&str> = catalog
                .apps
                .iter()
                .filter(|e| e.matches(&installed))
                .map(|e| e.id.as_str())
                .collect();
            assert!(hits.len() <= 1, "{name} matched {hits:?}");
            assert_eq!(hits.first().copied(), *expected, "{name}");
        }
    }

    #[test]
    fn an_installer_only_runs_over_an_install_of_its_own_kind() {
        assert!(InstallerKind::Msi.compatible_with(Technology::Msi));
        assert!(InstallerKind::Inno.compatible_with(Technology::Inno));
        assert!(InstallerKind::Nsis.compatible_with(Technology::Other));

        assert!(!InstallerKind::Msi.compatible_with(Technology::Inno));
        assert!(!InstallerKind::Msi.compatible_with(Technology::Other));
        assert!(!InstallerKind::Inno.compatible_with(Technology::Msi));
        assert!(!InstallerKind::Nsis.compatible_with(Technology::Msi));
        assert!(!InstallerKind::Nsis.compatible_with(Technology::Inno));

        assert!(InstallerKind::Burn.compatible_with(Technology::Burn));
        assert!(!InstallerKind::Burn.compatible_with(Technology::Msi));
        assert!(!InstallerKind::Nsis.compatible_with(Technology::Burn));
        assert!(InstallerKind::Exe.compatible_with(Technology::Other));
        assert!(!InstallerKind::Exe.compatible_with(Technology::Msi));
    }

    /// Audacity 3 shipped an Inno installer, Audacity 4 an MSI. Running the
    /// MSI over the old install would leave two Audacities behind.
    #[test]
    fn an_app_that_changed_installer_technology_is_not_matched() {
        let catalog = Catalog::embedded();
        let old = app("Audacity 3.7.3", Some("Audacity Team"), Technology::Inno);
        assert!(catalog.match_installed(&old).is_none());
        let new = app("Audacity 4.0.1", Some("Muse Group"), Technology::Msi);
        assert_eq!(
            catalog.match_installed(&new).map(|e| e.id.as_str()),
            Some("audacity")
        );
    }

    #[test]
    fn a_required_publisher_that_is_missing_does_not_match() {
        let catalog = Catalog::embedded();
        let anonymous = app("Git", None, Technology::Inno);
        assert!(catalog.match_installed(&anonymous).is_none());
    }

    #[test]
    fn tags_become_versions_the_way_the_installer_records_them() {
        let git = r"^v(?P<v>\d+\.\d+\.\d+)\.windows\.(?P<rev>\d+)$";
        assert_eq!(
            version_from_tag(git, "v2.56.0.windows.1").as_deref(),
            Some("2.56.0")
        );
        assert_eq!(
            version_from_tag(git, "v2.56.0.windows.2").as_deref(),
            Some("2.56.0.2")
        );
        assert_eq!(version_from_tag(git, "v2.56.0-rc1.windows.1"), None);

        let plain = r"^v(?P<v>\d+(?:\.\d+)+)$";
        assert_eq!(
            version_from_tag(plain, "v8.9.8.1").as_deref(),
            Some("8.9.8.1")
        );
        assert_eq!(version_from_tag(plain, "nightly"), None);
        assert_eq!(
            version_from_tag(r"^Audacity-(?P<v>\d+\.\d+\.\d+)$", "Audacity-4.0.1").as_deref(),
            Some("4.0.1")
        );
    }

    #[test]
    fn per_user_installs_prefer_the_per_user_asset() {
        let mut assets = BTreeMap::new();
        assets.insert("x64".to_string(), "machine".to_string());
        let mut user = BTreeMap::new();
        user.insert("x64".to_string(), "user".to_string());

        assert_eq!(
            asset_pattern(&assets, &user, Scope::User, "x64").map(String::as_str),
            Some("user")
        );
        assert_eq!(
            asset_pattern(&assets, &user, Scope::Machine, "x64").map(String::as_str),
            Some("machine")
        );
        // No per-user installer published: the ordinary one is used.
        assert_eq!(
            asset_pattern(&assets, &BTreeMap::new(), Scope::User, "x64").map(String::as_str),
            Some("machine")
        );
        // No asset for this architecture: nothing is offered, rather than a
        // different architecture's installer.
        assert_eq!(asset_pattern(&assets, &user, Scope::Machine, "arm64"), None);
    }

    #[test]
    fn only_well_formed_sha256_digests_are_kept() {
        let hex = "a".repeat(64);
        assert_eq!(
            sha256_from_digest(Some(&format!("sha256:{hex}"))),
            Some(hex.clone())
        );
        assert_eq!(
            sha256_from_digest(Some(&format!("sha256:{}", hex.to_uppercase()))),
            Some(hex.clone())
        );
        assert_eq!(sha256_from_digest(Some(&format!("sha512:{hex}"))), None);
        assert_eq!(sha256_from_digest(Some("sha256:abc")), None);
        assert_eq!(sha256_from_digest(None), None);
    }

    #[test]
    fn a_download_url_must_belong_to_the_repository_named_in_the_catalog() {
        let repo = "notepad-plus-plus/notepad-plus-plus";
        assert!(is_release_asset_of(
            repo,
            "https://github.com/notepad-plus-plus/notepad-plus-plus/releases/download/v8.9.8.1/npp.exe"
        ));
        assert!(!is_release_asset_of(
            repo,
            "https://github.com/someone-else/notepad-plus-plus/releases/download/v1/npp.exe"
        ));
        assert!(!is_release_asset_of(
            repo,
            "http://github.com/notepad-plus-plus/notepad-plus-plus/releases/download/v1/npp.exe"
        ));
        assert!(!is_release_asset_of(
            repo,
            "https://github.com.evil.example/notepad-plus-plus/notepad-plus-plus/releases/download/v1/x"
        ));
    }

    #[test]
    fn nodejs_stays_on_the_installed_major_line() {
        let index = serde_json::json!([
            { "version": "v25.1.0" },
            { "version": "v24.22.0" },
            { "version": "v24.21.0" },
            { "version": "v22.20.0" }
        ]);
        assert_eq!(
            pick_nodejs_release(&index, "24.18.0").as_deref(),
            Some("24.22.0")
        );
        assert_eq!(
            pick_nodejs_release(&index, "22.1.0").as_deref(),
            Some("22.20.0")
        );
        assert_eq!(pick_nodejs_release(&index, "20.0.0"), None);
        assert_eq!(pick_nodejs_release(&index, "garbage"), None);
    }

    #[test]
    fn shasums_lookup_matches_the_whole_file_name() {
        let body = format!(
            "{a}  node-v24.22.0-x64.msi\n{b}  node-v24.22.0-x64.msi.sig\n",
            a = "1".repeat(64),
            b = "2".repeat(64)
        );
        assert_eq!(
            sha256_from_shasums(&body, "node-v24.22.0-x64.msi"),
            Some("1".repeat(64))
        );
        assert_eq!(sha256_from_shasums(&body, "node-v24.22.0-arm64.msi"), None);
    }
}
