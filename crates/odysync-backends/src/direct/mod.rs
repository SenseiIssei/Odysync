//! Updates fetched straight from the publisher — no package manager required.
//!
//! This is what lets Odysync update software on a machine where winget is
//! missing, broken or simply not wanted. It reads the OS's own list of
//! installed programs, recognises the ones in a curated [`catalog`], asks each
//! publisher's own release feed for the latest version, and — only when asked
//! to apply — downloads the installer and runs it silently.
//!
//! ## The checks between a download and running it
//!
//! In order, every one of them fatal:
//!
//! 1. **Same version as the scan.** The release is re-read at apply time and
//!    must be exactly the version the user approved. If the publisher shipped
//!    another release in between, the update stops and asks for a rescan
//!    rather than installing something nobody looked at.
//! 2. **HTTPS, from the publisher.** A GitHub asset URL must belong to the
//!    repository the catalog names; a vendor URL must start with the prefix
//!    the catalog pins. Redirects to plain HTTP are refused.
//! 3. **The file is locked**, then re-hashed from disk: nothing else can write
//!    to or replace it until the installer has finished. This closes the gap
//!    in which an unprivileged process could swap a verified installer for
//!    another one just before Odysync runs it elevated.
//!
//!    Everything is downloaded before the first installer starts, so a file can
//!    wait for a long time. It stays locked for all of it, and 4 and 5 are done
//!    twice: after the download, so that a bad one is out early, and right
//!    before the start.
//! 4. **The checksum**, whenever the source publishes one (GitHub does for
//!    every release asset; Mozilla, Google and Microsoft do too).
//! 5. **The publisher's signature.** Valid, *and* issued to the signer the
//!    catalog pins for that app — see [`signer`].
//!
//! And around it: neither the program nor its own updater may be running, an
//! install on another line (beta, extended support) stays on it, and an
//! installer only runs
//! over an install of its own kind (see [`catalog::InstallerKind::compatible_with`]).

pub mod catalog;
pub mod fresh;
pub mod http;
pub mod inventory;
pub mod macos;
#[cfg(windows)]
pub mod private_dir;
#[cfg(any(windows, target_os = "macos", test))]
mod refusal;
pub mod signer;
pub mod sources;
pub mod sparkle;

/// Checks the catalog against what `examples/catalog_tool` read from the real
/// installers. Tests only; nothing of it ships.
#[cfg(test)]
mod catalog_evidence;

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use async_trait::async_trait;

use odysync_core::backend::{Backend, OnBytes, Prepared};
use odysync_core::error::{Error, Result};
use odysync_core::model::{
    BackendKind, DIRECT_MACHINE_SCOPE, DIRECT_USER_SCOPE, InstalledPackage, PackageId,
    UpdateCandidate,
};
use odysync_core::release_age::ReleaseFacts;
use odysync_core::version::Version;

use crate::exploited;
use catalog::{Catalog, CatalogApp, InstalledApp, Release, Scope, Source};
use http::Purpose;

/// How long one installer may run before it is presumed hung.
#[cfg(windows)]
const INSTALL_TIMEOUT: Duration = Duration::from_secs(30 * 60);

#[derive(Default)]
pub struct DirectBackend {
    proxy_url: Option<String>,
    /// Of the updates the last scan found, by native id and with the version.
    facts: Mutex<HashMap<String, (String, ReleaseFacts)>>,
}

impl DirectBackend {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_proxy(proxy_url: Option<String>) -> Self {
        Self {
            proxy_url,
            ..Self::default()
        }
    }

    fn client(&self, timeout: Duration) -> Result<reqwest::Client> {
        http::client(self.proxy_url.as_deref(), timeout)
    }
}

/// The native id for an install: its scope, its catalog id, and which one it
/// is where several live side by side (`machine:dotnet-desktop:8.0-x64`).
pub fn native_id(entry: &CatalogApp, app: &InstalledApp) -> String {
    let prefix = match app.scope {
        Scope::Machine => DIRECT_MACHINE_SCOPE,
        Scope::User => DIRECT_USER_SCOPE,
    };
    match entry.instance(app) {
        Some(instance) => format!("{prefix}{}:{instance}", entry.id),
        None => format!("{prefix}{}", entry.id),
    }
}

/// Split a native id back into its scope, catalog id and instance.
pub fn parse_native_id(native: &str) -> Option<(Scope, &str, Option<&str>)> {
    let (scope, rest) = if let Some(rest) = native.strip_prefix(DIRECT_MACHINE_SCOPE) {
        (Scope::Machine, rest)
    } else {
        (Scope::User, native.strip_prefix(DIRECT_USER_SCOPE)?)
    };
    Some(match rest.split_once(':') {
        Some((id, instance)) => (scope, id, Some(instance)),
        None => (scope, rest, None),
    })
}

/// The installed programs the catalog knows, each with its entry.
///
/// One per native id. A second uninstall entry for the same app is a
/// leftover of an older version, not a second install; the newest one is what
/// is on disk. Taking the first instead offered the same update for ever.
///
/// Entry by entry, each gone before the next: their compiled patterns would
/// take megabytes, and only the entries of installed programs are needed.
fn recognised(catalog: Catalog, installed: Vec<InstalledApp>) -> Vec<(InstalledApp, CatalogApp)> {
    let mut installed: Vec<Option<InstalledApp>> = installed.into_iter().map(Some).collect();
    // With the place in `installed`, whose order stays.
    let mut found: Vec<(usize, InstalledApp, CatalogApp)> = Vec::new();
    for entry in catalog.apps {
        let mine = found.len();
        for (place, slot) in installed.iter_mut().enumerate() {
            let Some(app) = slot.take_if(|app| entry.matches(app)) else {
                continue;
            };
            let Some(app) = entry.recognise(app) else {
                continue;
            };
            let id = native_id(&entry, &app);
            let known = found[mine..]
                .iter_mut()
                .find(|(_, a, e)| native_id(e, a) == id);
            match known {
                Some((_, known, _)) if is_newer_entry(known, &app) => *known = app,
                Some(_) => {}
                None => found.push((place, app, entry.clone())),
            }
        }
    }
    found.sort_by_key(|(place, ..)| *place);
    found
        .into_iter()
        .map(|(_, app, entry)| (app, entry))
        .collect()
}

/// The installed programs the catalog knows, each with the id it has in the
/// list of packages. Blocks while it reads.
#[cfg(windows)]
pub(crate) fn installed_packages() -> Vec<(InstalledApp, String)> {
    recognised(Catalog::embedded(), inventory::installed_apps())
        .into_iter()
        .map(|(app, entry)| {
            let id = PackageId::new(BackendKind::Direct, native_id(&entry, &app)).to_string();
            (app, id)
        })
        .collect()
}

/// Whether `other` records a newer version of the program than `known`.
fn is_newer_entry(known: &InstalledApp, other: &InstalledApp) -> bool {
    let version = |a: &InstalledApp| Version::parse(a.display_version.as_deref().unwrap_or(""));
    let (known, other) = (version(known), version(other));
    known.is_upgrade_to(&other) || (!known.is_known() && other.is_known())
}

/// The install of `entry` in `scope`, chosen the way a scan chooses it.
fn find_install(
    installed: &[InstalledApp],
    entry: &CatalogApp,
    scope: Scope,
    instance: Option<&str>,
) -> Option<InstalledApp> {
    installed
        .iter()
        .filter(|a| a.scope == scope && entry.matches(a))
        .filter_map(|a| entry.recognise(a.clone()))
        .filter(|a| entry.instance(a).as_deref() == instance)
        .reduce(|known, app| {
            if is_newer_entry(&known, &app) {
                app
            } else {
                known
            }
        })
}

/// [`resolve`] for a program that is really installed: one that is on another
/// line, a beta for instance, is left alone.
async fn resolve_installed(
    client: &reqwest::Client,
    entry: &CatalogApp,
    app: &InstalledApp,
    purpose: Purpose,
) -> Result<Option<Release>> {
    if !sources::on_the_line(entry, app)? {
        tracing::debug!(app = %entry.id, "installed from another release channel");
        return Ok(None);
    }
    resolve(client, entry, app, purpose).await
}

/// Ask the entry's source for its latest release, for this install.
pub async fn resolve(
    client: &reqwest::Client,
    entry: &CatalogApp,
    app: &InstalledApp,
    purpose: Purpose,
) -> Result<Option<Release>> {
    match &entry.source {
        Source::Github {
            repo,
            tag,
            assets,
            user_assets,
            same_line,
        } => {
            let Some(pattern) = catalog::asset_pattern(assets, user_assets, app.scope, app.arch)
            else {
                return Ok(None);
            };
            let api = format!("https://api.github.com/repos/{repo}/releases");
            let release = match same_line {
                None => http::get_json_for(client, &format!("{api}/latest"), purpose).await?,
                Some(parts) => {
                    let list =
                        http::get_json_for(client, &format!("{api}?per_page=50"), purpose).await?;
                    let installed = app.display_version.as_deref().unwrap_or_default();
                    match catalog::pick_github_release(&list, tag, installed, *parts) {
                        Some(release) => release.clone(),
                        None => return Ok(None),
                    }
                }
            };
            if release.get("draft").and_then(|v| v.as_bool()) == Some(true)
                || release.get("prerelease").and_then(|v| v.as_bool()) == Some(true)
            {
                return Ok(None);
            }
            let tag_name = release
                .get("tag_name")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            let Some(version) = catalog::version_from_tag(tag, tag_name) else {
                tracing::debug!(app = %entry.id, tag = tag_name, "tag does not match the catalog pattern");
                return Ok(None);
            };
            let asset_re = regex::Regex::new(pattern)
                .map_err(|e| Error::parse("catalog asset pattern", e.to_string()))?;
            let Some(asset) = release
                .get("assets")
                .and_then(|a| a.as_array())
                .into_iter()
                .flatten()
                .find(|a| {
                    a.get("name")
                        .and_then(|n| n.as_str())
                        .is_some_and(|n| asset_re.is_match(n))
                })
            else {
                if catalog::files_may_follow(&release, jiff::Timestamp::now()) {
                    tracing::info!(app = %entry.id, version, "released, but without its installer so far");
                    return Ok(None);
                }
                // The publisher renamed or dropped the file. Saying nothing
                // would make the app look up to date from then on.
                return Err(Error::parse(
                    format!("{} release", entry.id),
                    format!("{version} has no installer matching {pattern}"),
                ));
            };
            let url = asset
                .get("browser_download_url")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            if !catalog::is_release_asset_of(repo, &url) {
                return Err(Error::security(
                    "direct",
                    format!("{}: asset URL is not a release of {repo}: {url}", entry.id),
                ));
            }
            Ok(Some(Release {
                version,
                url,
                sha256: catalog::sha256_from_digest(asset.get("digest").and_then(|v| v.as_str())),
                size_bytes: asset.get("size").and_then(|v| v.as_u64()),
                published: release
                    .get("published_at")
                    .and_then(|v| v.as_str())
                    .and_then(|v| v.parse().ok()),
                ..Release::default()
            }))
        }

        Source::Json {
            endpoints,
            version_field,
            url_field,
            sha256_field,
            download_prefix,
        } => {
            let key = format!("{}-{}", app.scope.as_str(), app.arch);
            let Some(endpoint) = endpoints.get(&key) else {
                return Ok(None);
            };
            let body = http::get_json_for(client, endpoint, purpose).await?;
            let field = |name: &str| body.get(name).and_then(|v| v.as_str()).map(str::trim);
            let (Some(version), Some(url)) = (field(version_field), field(url_field)) else {
                return Err(Error::parse(
                    format!("{} update feed", entry.id),
                    "missing version or url",
                ));
            };
            if !url.starts_with(download_prefix.as_str()) {
                return Err(Error::security(
                    "direct",
                    format!("{}: download URL is outside {download_prefix}", entry.id),
                ));
            }
            let sha256 = sha256_field
                .as_deref()
                .and_then(field)
                .filter(|h| catalog::is_sha256_hex(h))
                .map(str::to_ascii_lowercase);
            Ok(Some(Release {
                version: version.to_string(),
                url: url.to_string(),
                sha256,
                ..Release::default()
            }))
        }

        Source::Nodejs => {
            let Some(installed) = app.display_version.as_deref() else {
                return Ok(None);
            };
            let index =
                http::get_json_for(client, "https://nodejs.org/dist/index.json", purpose).await?;
            let Some(version) = catalog::pick_nodejs_release(&index, installed) else {
                return Ok(None);
            };
            let file = format!("node-v{version}-{}.msi", app.arch);
            let base = format!("https://nodejs.org/dist/v{version}/");
            let shasums =
                http::get_text_for(client, &format!("{base}SHASUMS256.txt"), purpose).await?;
            let Some(sha256) = catalog::sha256_from_shasums(&shasums, &file) else {
                // No published hash means no installer for this arch in this
                // release; not offering one is the honest answer.
                return Ok(None);
            };
            Ok(Some(Release {
                version,
                url: format!("{base}{file}"),
                sha256: Some(sha256),
                ..Release::default()
            }))
        }

        Source::Mozilla { .. } => sources::mozilla(client, entry, app, purpose).await,
        Source::Chrome => sources::chrome(client, app, purpose).await,
        Source::DotnetDesktop => sources::dotnet_desktop(client, entry, app, purpose).await,
        Source::Latest { .. } => sources::latest(client, entry, app, purpose).await,
        Source::Text(text) => sources::text(client, entry, text, app, purpose).await,
    }
}

fn candidate_for(app: &InstalledApp, entry: &CatalogApp, release: &Release) -> UpdateCandidate {
    UpdateCandidate {
        id: PackageId::new(BackendKind::Direct, native_id(entry, app)).with_alias(&entry.id),
        name: entry.name_of(app),
        installed: Version::parse(app.display_version.as_deref().unwrap_or("")),
        available: Version::parse(&release.version),
        size_bytes: release.size_bytes,
        expected_sha256: release.sha256.clone(),
    }
}

#[async_trait]
impl Backend for DirectBackend {
    fn kind(&self) -> BackendKind {
        BackendKind::Direct
    }

    fn display_name(&self) -> &str {
        "Direct from publisher"
    }

    async fn is_available(&self) -> bool {
        // Needs nothing installed: the OS's own program list on Windows, the
        // apps' own Sparkle feeds on macOS. Linux distributions already
        // update everything through their package managers.
        cfg!(any(windows, target_os = "macos"))
    }

    async fn scan(&self) -> Result<Vec<UpdateCandidate>> {
        let client = self.client(Duration::from_secs(60))?;
        // Beside the scan; nothing waits for it.
        tokio::task::spawn_blocking(http::remove_abandoned);

        #[cfg(target_os = "macos")]
        let mac = macos::imp::scan(&client).await;
        #[cfg(not(target_os = "macos"))]
        let mac: Vec<UpdateCandidate> = Vec::new();

        let found = recognised(Catalog::embedded(), installed_apps().await);
        if found.is_empty() {
            return Ok(mac);
        }

        let lookups = found.iter().map(|(app, entry)| {
            let client = &client;
            async move {
                (
                    app,
                    entry,
                    resolve_installed(client, entry, app, Purpose::Scan).await,
                )
            }
        });

        let results = futures::future::join_all(lookups).await;
        let asked = results.len();
        let mut out = Vec::new();
        let mut failures = Vec::new();
        let mut facts = HashMap::new();
        for (app, entry, result) in results {
            match result {
                Ok(Some(release)) => {
                    let candidate = candidate_for(app, entry, &release);
                    let closes =
                        exploited::closed_by(entry, &candidate.installed, &candidate.available);
                    let known = ReleaseFacts {
                        published: release.published,
                        security: release.security || !closes.is_empty(),
                    };
                    facts.insert(candidate.id.native.clone(), (release.version, known));
                    out.push(candidate);
                }
                Ok(None) => {}
                // One publisher being unreachable must not hide the others,
                // and must not make its app look up to date either: it is
                // listed as one whose version could not be determined.
                Err(e) => {
                    tracing::warn!(app = %entry.id, error = %e, "could not read the latest release");
                    out.push(candidate_for(app, entry, &Release::default()));
                    failures.push(e);
                }
            }
        }
        *self.facts.lock().unwrap_or_else(|e| e.into_inner()) = facts;
        // No publisher answered: that is being offline, not being up to date.
        if failures.len() == asked
            && mac.is_empty()
            && let Some(first) = failures.into_iter().next()
        {
            return Err(first);
        }
        out.extend(mac);
        Ok(out)
    }

    fn release_facts(&self, candidate: &UpdateCandidate) -> ReleaseFacts {
        let facts = self.facts.lock().unwrap_or_else(|e| e.into_inner());
        facts
            .get(&candidate.id.native)
            .filter(|(version, _)| version == candidate.available.raw())
            .map(|(_, facts)| *facts)
            .unwrap_or_default()
    }

    async fn list_installed(&self) -> Result<Vec<InstalledPackage>> {
        Ok(recognised(Catalog::embedded(), installed_apps().await)
            .into_iter()
            .map(|(app, entry)| InstalledPackage {
                id: PackageId::new(BackendKind::Direct, native_id(&entry, &app))
                    .with_alias(&entry.id),
                name: entry.name_of(&app),
                version: app.display_version.unwrap_or_default(),
            })
            .collect())
    }

    fn prepares(&self) -> bool {
        cfg!(any(windows, target_os = "macos"))
    }

    async fn prepare(
        &self,
        candidate: &UpdateCandidate,
        on_bytes: OnBytes<'_>,
    ) -> Result<Box<dyn Prepared>> {
        #[cfg(windows)]
        {
            let loaded = windows_apply::load(self, candidate, on_bytes).await?;
            Ok(Box::new(loaded))
        }
        #[cfg(target_os = "macos")]
        {
            candidate.id.validate()?;
            let client = self.client(Duration::from_secs(60 * 60))?;
            let loaded = macos::imp::load(candidate, &client, on_bytes).await?;
            Ok(Box::new(loaded))
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            let _ = on_bytes;
            Err(Error::unavailable(
                "direct",
                format!("{} cannot be installed on this platform", candidate.name),
            ))
        }
    }

    async fn apply(&self, candidate: &UpdateCandidate) -> Result<()> {
        self.prepare(candidate, &|_, _| {}).await?.install().await
    }

    async fn installed_version(&self, candidate: &UpdateCandidate) -> Result<Option<String>> {
        #[cfg(target_os = "macos")]
        if candidate.id.native.starts_with(macos::imp::NATIVE_PREFIX) {
            return Ok(macos::imp::installed_version(candidate).await);
        }
        let Some((scope, id, instance)) = parse_native_id(&candidate.id.native) else {
            return Ok(None);
        };
        let catalog = Catalog::embedded();
        let Some(entry) = catalog.find(id).cloned() else {
            return Ok(None);
        };
        let app = find_install(&installed_apps().await, &entry, scope, instance);
        Ok(app.and_then(|a| a.display_version))
    }
}

/// What is installed for every user, for a caller that only knows native ids
/// without their scope and the versions it wants: the helper with
/// administrator rights. In the order asked for.
#[cfg(windows)]
pub async fn machine_candidates(asked: &[(String, String)]) -> Vec<Result<UpdateCandidate>> {
    let catalog = Catalog::embedded();
    let installed = installed_apps().await;
    asked
        .iter()
        .map(|(id, version)| machine_candidate(&catalog, &installed, id, version))
        .collect()
}

#[cfg(any(windows, test))]
fn machine_candidate(
    catalog: &Catalog,
    installed: &[InstalledApp],
    id: &str,
    version: &str,
) -> Result<UpdateCandidate> {
    let (entry, instance) = catalog
        .find_install_id(id)
        .ok_or_else(|| Error::invalid_package_id(id, "not in the catalog"))?;
    let app = find_install(installed, entry, Scope::Machine, instance)
        .ok_or_else(|| refusal::not_installed(&entry.name))?;
    let wanted = Release {
        version: version.into(),
        ..Release::default()
    };
    Ok(candidate_for(&app, entry, &wanted))
}

/// The OS's list of installed programs, read off the async runtime.
async fn installed_apps() -> Vec<InstalledApp> {
    tokio::task::spawn_blocking(inventory::installed_apps)
        .await
        .unwrap_or_default()
}

#[cfg(windows)]
pub mod windows_apply {
    use odysync_core::{Receipt, Said};
    use std::os::windows::fs::OpenOptionsExt;
    use std::path::{Path, PathBuf};

    use sha2::{Digest, Sha256};

    use super::signer::Signer;
    use super::*;
    use crate::guard;

    /// A digest the publisher published for a download.
    #[derive(Debug, Clone, Copy)]
    pub enum ExpectedDigest<'a> {
        Sha256(&'a str),
        /// Microsoft publishes SHA-512 for .NET downloads.
        Sha512(&'a str),
    }

    /// `FILE_SHARE_READ`: others may read the file while it is held open, but
    /// not write to it, rename it or delete it.
    const FILE_SHARE_READ: u32 = 0x0000_0001;

    /// Run an installer that lies in a [`http::DownloadDir`] of its own.
    ///
    /// With administrator rights it gets an environment no other program of
    /// the user can influence, and unpacks into that directory, which is
    /// removed afterwards. Without them there is nothing to gain by either.
    /// `variables` reach it both ways.
    pub async fn run_installer<S: AsRef<std::ffi::OsStr>>(
        program: &str,
        args: &[S],
        variables: &[(&str, &str)],
        download_dir: &Path,
        timeout: Duration,
    ) -> Result<odysync_core::proc::Output> {
        use odysync_core::proc;
        if !odysync_core::platform::is_elevated() {
            return proc::run_installer(program, args, variables, timeout).await;
        }
        let temp = download_dir.join("temp");
        // Not `create_dir_all`: one that is already there is not ours.
        std::fs::create_dir(&temp)?;
        proc::run_installer_isolated(program, args, variables, timeout, &temp).await
    }

    /// Lock `file`, then check it is what the publisher shipped.
    ///
    /// The returned handle denies other processes write, rename and delete
    /// access; keep it alive until the installer has exited, so the file that
    /// runs is the file that was checked. Hashing happens *under* the lock,
    /// from disk, rather than trusting the digest computed while downloading.
    ///
    /// Shared by everything that runs an installer Odysync downloaded itself.
    pub async fn lock_and_verify(
        file: &Path,
        expected_digest: Option<ExpectedDigest<'_>>,
        expected_signer: impl Into<Signer<'_>>,
        name: &str,
    ) -> Result<std::fs::File> {
        let lock = lock(file)?;
        verify(&lock, file, expected_digest, expected_signer.into(), name).await?;
        Ok(lock)
    }

    fn lock(file: &Path) -> std::io::Result<std::fs::File> {
        std::fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(file)
    }

    /// Check `file`, which `lock` holds. Returns who signed it.
    async fn verify(
        lock: &std::fs::File,
        file: &Path,
        expected_digest: Option<ExpectedDigest<'_>>,
        expected_signer: Signer<'_>,
        name: &str,
    ) -> Result<String> {
        let reader = lock.try_clone()?;
        let (sha256, sha512) =
            tokio::task::spawn_blocking(move || -> std::io::Result<(String, String)> {
                use std::io::{Read, Seek};
                let mut reader = reader;
                // The position is shared with the lock, and moved by whoever
                // read it last.
                reader.rewind()?;
                let mut h256 = Sha256::new();
                let mut h512 = sha2::Sha512::new();
                let mut buf = vec![0u8; 1 << 20];
                loop {
                    let n = reader.read(&mut buf)?;
                    if n == 0 {
                        break;
                    }
                    h256.update(&buf[..n]);
                    h512.update(&buf[..n]);
                }
                Ok((hex::encode(h256.finalize()), hex::encode(h512.finalize())))
            })
            .await
            .map_err(|e| Error::Io(std::io::Error::other(e)))??;

        // The id names the reason, the values are what a translation needs.
        let refuse = |why: Said| {
            let en = format!("verification failed for {name}: {why}");
            Error::Said(Said {
                en,
                ..why.with("name", name)
            })
        };

        let (algorithm, expected, actual) = match expected_digest {
            None => ("", "", ""),
            Some(ExpectedDigest::Sha256(e)) => ("SHA-256", e, sha256.as_str()),
            Some(ExpectedDigest::Sha512(e)) => ("SHA-512", e, sha512.as_str()),
        };
        if !algorithm.is_empty() && !actual.eq_ignore_ascii_case(expected.trim()) {
            let en = "{algorithm} mismatch: expected {expected}, got {actual}";
            return Err(refuse(
                Said::new("signature.checksum", en)
                    .with("algorithm", algorithm)
                    .with("expected", expected)
                    .with("actual", actual),
            ));
        }

        match odysync_verify::verify_signature(file).await {
            odysync_verify::SignatureStatus::Valid { subject } => {
                if !expected_signer.matches(&subject) {
                    let en = "signed by {subject}, but {expected} was expected";
                    return Err(refuse(
                        Said::new("signature.otherSigner", en)
                            .with("subject", subject)
                            .with("expected", expected_signer.to_string()),
                    ));
                }
                tracing::info!(name, %subject, "installer signature verified");
                Ok(subject)
            }
            odysync_verify::SignatureStatus::Unsigned => {
                let en = "the installer is not signed";
                Err(refuse(Said::new("signature.missing", en)))
            }
            odysync_verify::SignatureStatus::Invalid { detail } => {
                let en = format!("the installer's signature does not validate: {detail}");
                Err(refuse(Said { en, ..detail }))
            }
            odysync_verify::SignatureStatus::Unsupported => {
                let en = "signatures cannot be checked on this platform";
                Err(refuse(Said::new("signature.platform", en)))
            }
        }
    }

    /// An installer that is downloaded, checked and locked.
    pub(super) struct Loaded {
        // Before the directory: a locked file cannot be deleted.
        lock: std::fs::File,
        dir: http::DownloadDir,
        file: PathBuf,
        /// Of the bytes as they came from the publisher.
        pub(super) sha256: String,
        url: String,
        /// The certificate, as it was when the file was checked.
        subject: String,
        candidate: UpdateCandidate,
        entry: CatalogApp,
        scope: Scope,
        instance: Option<String>,
        /// It was not there when it was downloaded, and must not be now.
        fresh: bool,
    }

    impl Loaded {
        #[cfg(test)]
        pub(super) fn for_test(dir: http::DownloadDir, file: &Path, signer: &str) -> Self {
            let mut entry = Catalog::embedded().find("git").unwrap().clone();
            entry.signer = signer.into();
            Self {
                lock: lock(file).unwrap(),
                dir,
                file: file.to_path_buf(),
                sha256: hex::encode(Sha256::digest(std::fs::read(file).unwrap())),
                url: "https://example.org/installer.exe".into(),
                subject: signer.into(),
                candidate: UpdateCandidate {
                    id: PackageId::new(BackendKind::Direct, "user:git"),
                    name: "Git".into(),
                    installed: Version::parse("1.0"),
                    available: Version::parse("1.1"),
                    size_bytes: None,
                    expected_sha256: None,
                },
                entry,
                scope: Scope::User,
                instance: None,
                fresh: false,
            }
        }

        pub(super) async fn check(&self) -> Result<()> {
            verify(
                &self.lock,
                &self.file,
                Some(ExpectedDigest::Sha256(&self.sha256)),
                self.entry.signer(),
                &self.entry.name,
            )
            .await
            .map(drop)
        }
    }

    #[async_trait]
    impl Prepared for Loaded {
        async fn install(self: Box<Self>) -> Result<()> {
            // Other updates were installed since, and somebody may have used
            // the computer: what was asked before the download is asked again.
            let installed = installed_apps().await;
            if self.fresh {
                fresh::still_missing(&Catalog::embedded(), &installed, &self.entry)?;
                self.check().await?;
                return run(&self, None).await;
            }
            let instance = self.instance.as_deref();
            let app = find_install(&installed, &self.entry, self.scope, instance)
                .ok_or_else(|| refusal::not_installed(&self.entry.name))?;
            if !sources::on_the_line(&self.entry, &app)? {
                return Err(refusal::no_installer(&self.entry.name));
            }
            guard::still_older(&self.candidate, app.display_version.as_deref())?;
            self.check().await?;
            refuse_if_running(&self.entry, &app).await?;
            run(&self, Some(&app)).await
        }

        fn receipt(&self) -> Option<Receipt> {
            Some(Receipt {
                url: self.url.clone(),
                sha256: self.sha256.clone(),
                signer: self.subject.clone(),
            })
        }
    }

    /// Download the installer of an update and check it.
    pub(super) async fn load(
        backend: &DirectBackend,
        candidate: &UpdateCandidate,
        on_bytes: OnBytes<'_>,
    ) -> Result<Loaded> {
        load_for(backend, candidate, on_bytes, false).await
    }

    /// The same for a program that is not installed.
    pub(super) async fn load_fresh(
        backend: &DirectBackend,
        candidate: &UpdateCandidate,
        on_bytes: OnBytes<'_>,
    ) -> Result<Loaded> {
        load_for(backend, candidate, on_bytes, true).await
    }

    async fn load_for(
        backend: &DirectBackend,
        candidate: &UpdateCandidate,
        on_bytes: OnBytes<'_>,
        fresh: bool,
    ) -> Result<Loaded> {
        candidate.id.validate()?;
        let (scope, id, instance) = parse_native_id(&candidate.id.native).ok_or_else(|| {
            Error::invalid_package_id(&candidate.id.native, "not a direct package id")
        })?;
        let catalog = Catalog::embedded();
        let mut entry = catalog
            .find(id)
            .cloned()
            .ok_or_else(|| Error::invalid_package_id(id, "not in the catalog"))?;

        // The install as it is right now, not as the scan saw it.
        let installed = installed_apps().await;
        let app = if fresh {
            if fresh::still_missing(&catalog, &installed, &entry)? != scope {
                return Err(refusal::no_installer(&entry.name));
            }
            None
        } else {
            let app = find_install(&installed, &entry, scope, instance)
                .ok_or_else(|| refusal::not_installed(&entry.name))?;
            // Messages name the one of several that is meant.
            entry.name = entry.name_of(&app);
            Some(app)
        };

        // 1. Exactly the version that was approved.
        let client = backend.client(Duration::from_secs(60))?;
        let release = match &app {
            Some(app) => resolve_installed(&client, &entry, app, Purpose::Install)
                .await?
                .ok_or_else(|| refusal::no_installer(&entry.name))?,
            None => fresh::release_of(&client, &entry, scope).await?,
        };
        if release.version.trim() != candidate.available.raw().trim() {
            return Err(Error::Verification {
                package: entry.name.clone(),
                detail: format!(
                    "the publisher now offers {} instead of the approved {}; scan again",
                    release.version,
                    candidate.available.raw()
                ),
            });
        }

        if let Some(app) = &app {
            // The scan may be hours old, and many programs update themselves.
            guard::still_older(candidate, app.display_version.as_deref())?;

            // Never replace files under a running program.
            refuse_if_running(&entry, app).await?;
        }

        // A fresh directory per update, so nothing left from an earlier
        // attempt can be picked up by mistake.
        let dir = http::DownloadDir::new(&format!("{}-{}", entry.id, release.version))?;
        let file = dir
            .path()
            .join(http::file_name_for(&release.url, "installer.bin"));

        // 2. HTTPS from the publisher: enforced by the resolver (URL shape)
        //    and the client (no redirect to plain HTTP).
        tracing::info!(app = %entry.id, url = %release.url, "downloading installer");
        let client = backend.client(Duration::from_secs(60 * 60))?;
        let sha256 = http::download(&client, &release.url, &file, on_bytes).await?;

        // 3-5. Lock, re-hash, check the hash and the publisher's signature.
        let expected = match (&release.sha512, &release.sha256) {
            (Some(sha512), _) => ExpectedDigest::Sha512(sha512),
            (None, named) => ExpectedDigest::Sha256(named.as_deref().unwrap_or(&sha256)),
        };
        let expected = Some(expected);
        let lock = lock(&file)?;
        let subject = verify(&lock, &file, expected, entry.signer(), &entry.name).await?;
        Ok(Loaded {
            lock,
            dir,
            file,
            sha256,
            url: release.url,
            subject,
            candidate: candidate.clone(),
            entry,
            scope,
            instance: instance.map(str::to_string),
            fresh,
        })
    }

    async fn refuse_if_running(entry: &CatalogApp, app: &InstalledApp) -> Result<()> {
        let running = inventory::running_executables().await?;
        if inventory::running_through(&entry.updaters, &running).is_some() {
            return Err(refusal::updating_itself(&entry.name));
        }
        let found = match &app.install_dir {
            Some(dir) => inventory::folders_of(dir)
                .iter()
                .find_map(|dir| inventory::running_inside(dir, &running)),
            None => None,
        }
        .or_else(|| inventory::running_named(&entry.processes, &running));
        match found {
            None => Ok(()),
            Some(exe) => Err(refusal::running(&entry.name, Some(exe))),
        }
    }

    /// `loaded` keeps the file locked until the installer has ended. `app` is
    /// what it replaces.
    async fn run(loaded: &Loaded, app: Option<&InstalledApp>) -> Result<()> {
        let entry = &loaded.entry;
        let file_arg = loaded.file.to_string_lossy().to_string();
        let (program, args) = entry.install_command(loaded.scope, file_arg);
        let args = match app {
            Some(app) => sources::with_install_dir(args, app.install_dir.as_deref())?,
            None => fresh::without_folder(args),
        };

        tracing::info!(
            app = %entry.id,
            version = %loaded.candidate.available,
            "running installer"
        );
        let variables = entry.installer_variables();
        let dir = loaded.dir.path();
        let out = run_installer(&program, &args, variables, dir, INSTALL_TIMEOUT).await?;

        // 0 is success; 3010 and 1641 are Windows Installer's "succeeded,
        // restart required/initiated". The runner asks the OS whether a
        // restart is pending afterwards, so it is reported either way.
        match out.code {
            0 | 3010 | 1641 => Ok(()),
            // Chrome's setup, when Google's own is changing the same files.
            60 if matches!(entry.source, Source::Chrome) => {
                Err(refusal::updating_itself(&entry.name))
            }
            // Windows Installer does one thing at a time.
            1618 => Err(Error::Said(
                Said::new(
                    "apply.installerBusy",
                    "another program is being installed; {name} was not started",
                )
                .with("name", entry.name.as_str()),
            )),
            code => Err(Error::CommandFailed {
                command: format!("{} installer", entry.name),
                code,
                stderr: out.stderr.chars().take(500).collect(),
            }),
        }
    }
}

#[cfg(all(test, windows))]
mod verify_tests {
    use super::signer::Signer;
    use super::windows_apply::{ExpectedDigest, Loaded, lock_and_verify};
    use std::path::PathBuf;

    /// A Microsoft-signed file every Windows machine has, copied somewhere
    /// writable so it can be tampered with.
    fn signed_copy(tag: &str) -> (tempfile::TempDir, PathBuf) {
        let windir = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let source = PathBuf::from(windir).join(r"System32\msiexec.exe");
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join(format!("{tag}.exe"));
        std::fs::copy(&source, &dest).unwrap();
        (dir, dest)
    }

    fn sha256_of(path: &std::path::Path) -> String {
        use sha2::{Digest, Sha256};
        hex::encode(Sha256::digest(std::fs::read(path).unwrap()))
    }

    fn rt() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
    }

    #[test]
    fn the_right_publisher_and_hash_pass() {
        let (_dir, file) = signed_copy("good");
        let sha = sha256_of(&file);
        let lock = rt()
            .block_on(lock_and_verify(
                &file,
                Some(ExpectedDigest::Sha256(&sha)),
                "Microsoft Windows",
                "test",
            ))
            .expect("a genuine Microsoft file verifies");
        // While the lock is held the file cannot be replaced or deleted.
        assert!(std::fs::write(&file, b"swapped").is_err());
        assert!(std::fs::remove_file(&file).is_err());
        drop(lock);
        assert!(std::fs::remove_file(&file).is_ok());
    }

    /// Between the download and its turn, however long that takes.
    #[test]
    fn a_waiting_installer_cannot_be_exchanged_and_is_checked_again() {
        let (_source, signed) = signed_copy("waiting");
        let dir = crate::direct::http::DownloadDir::new("unit-waiting").unwrap();
        let file = dir.path().join("installer.exe");
        std::fs::copy(&signed, &file).unwrap();
        let mut loaded = Loaded::for_test(dir, &file, "Microsoft Windows");

        let place = file.parent().unwrap().to_path_buf();
        assert!(std::fs::write(&file, b"swapped").is_err());
        assert!(std::fs::rename(&file, place.join("other.exe")).is_err());
        assert!(std::fs::rename(&place, place.with_extension("moved")).is_err());
        // Twice: the second time must read from the start again.
        for _ in 0..2 {
            rt().block_on(loaded.check()).expect("still the same file");
        }
        let receipt = odysync_core::Prepared::receipt(&loaded).unwrap();
        assert_eq!(receipt.sha256, loaded.sha256);
        assert!(receipt.url.starts_with("https://"));
        loaded.sha256 = "0".repeat(64);
        let err = rt().block_on(loaded.check()).expect_err("not what came");
        assert_eq!(err.said().id, "signature.checksum");

        drop(loaded);
        assert!(!place.exists(), "an update that was not installed is gone");
    }

    #[test]
    fn a_valid_signature_from_someone_else_is_refused() {
        let (_dir, file) = signed_copy("other");
        let err = rt()
            .block_on(lock_and_verify(&file, None, "Mozilla Corporation", "test"))
            .expect_err("Microsoft is not Mozilla");
        assert!(err.to_string().contains("was expected"), "{err}");
    }

    /// On the path that installs: the same name, another organisation.
    #[test]
    fn the_right_name_from_another_organisation_is_refused() {
        let (_dir, file) = signed_copy("organisation");
        let check = |organization| {
            let signer = Signer {
                name: "Microsoft Windows",
                organization: Some(organization),
            };
            rt().block_on(lock_and_verify(&file, None, signer, "test"))
        };
        check("Microsoft Corporation").expect("name and organisation are right");
        let err = check("Somebody Else").expect_err("only the name is right");
        assert_eq!(err.said().id, "signature.otherSigner");
        assert!(err.to_string().contains("(Somebody Else)"), "{err}");
    }

    #[test]
    fn a_hash_mismatch_is_refused_before_the_signature_is_consulted() {
        let (_dir, file) = signed_copy("hash");
        let err = rt()
            .block_on(lock_and_verify(
                &file,
                Some(ExpectedDigest::Sha256(&"0".repeat(64))),
                "Microsoft Windows",
                "test",
            ))
            .expect_err("wrong hash");
        assert!(err.to_string().contains("SHA-256 mismatch"), "{err}");

        let err = rt()
            .block_on(lock_and_verify(
                &file,
                Some(ExpectedDigest::Sha512(&"0".repeat(128))),
                "Microsoft Windows",
                "test",
            ))
            .expect_err("wrong SHA-512");
        assert!(err.to_string().contains("SHA-512 mismatch"), "{err}");
    }

    #[test]
    fn a_tampered_file_is_refused() {
        let (_dir, file) = signed_copy("tampered");
        let mut bytes = std::fs::read(&file).unwrap();
        let mid = bytes.len() / 2;
        bytes[mid] ^= 0xFF;
        std::fs::write(&file, &bytes).unwrap();
        let err = rt()
            .block_on(lock_and_verify(&file, None, "Microsoft Windows", "test"))
            .expect_err("a changed byte must not verify");
        let text = err.to_string();
        assert!(
            text.contains("not signed") || text.contains("does not validate"),
            "{text}"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use catalog::Technology;

    /// Every entry still resolves against its publisher to a stable version,
    /// an installer of that publisher and, where the entry names a field for
    /// it, a published SHA-256. Run it
    /// after editing the catalog: `cargo test -p odysync-backends -- --ignored
    /// catalog_entries_resolve`.
    #[tokio::test]
    #[ignore = "asks the publishers; the weekly CI run includes it"]
    async fn catalog_entries_resolve_against_their_publishers() {
        let client = http::client(None, std::time::Duration::from_secs(30)).expect("http client");
        let catalog = Catalog::embedded();
        let mut problems = Vec::new();
        for entry in &catalog.apps {
            // Slack hands out one installer, for one user, without a checksum.
            let (scope, unhashed) = match &entry.source {
                Source::Json {
                    endpoints,
                    sha256_field,
                    ..
                } => (
                    if endpoints.contains_key("machine-x64") {
                        Scope::Machine
                    } else {
                        Scope::User
                    },
                    sha256_field.is_none(),
                ),
                Source::Text(text) => (Scope::Machine, text.checksum.is_none()),
                _ => (Scope::Machine, false),
            };
            let app = entry.example(scope, "x64");
            match resolve(&client, entry, &app, Purpose::Install).await {
                Ok(Some(r)) if unhashed || r.sha256.is_some() || r.sha512.is_some() => {
                    println!("{:<20} {:<14} {}", entry.id, r.version, r.url);
                }
                Ok(Some(r)) => problems.push(format!("{}: {} has no checksum", entry.id, r.url)),
                Ok(None) if files_are_on_their_way(&client, entry).await => {
                    println!("{:<20} released, its installer is not there yet", entry.id);
                }
                Ok(None) => problems.push(format!("{}: no release or no x64 asset", entry.id)),
                Err(e) => problems.push(format!("{}: {e}", entry.id)),
            }
        }
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }

    /// A stable release of the last days whose tag the entry can read.
    async fn files_are_on_their_way(client: &reqwest::Client, entry: &CatalogApp) -> bool {
        let Source::Github { repo, tag, .. } = &entry.source else {
            return false;
        };
        let latest = format!("https://api.github.com/repos/{repo}/releases/latest");
        let Ok(release) = http::get_json_for(client, &latest, Purpose::Install).await else {
            return false;
        };
        let name = release["tag_name"].as_str().unwrap_or_default();
        catalog::version_from_tag(tag, name).is_some()
            && catalog::files_may_follow(&release, jiff::Timestamp::now())
    }

    #[test]
    fn a_missing_installer_is_waited_for_a_week_and_then_reported() {
        let release = serde_json::json!({ "published_at": "2026-12-11T09:15:49Z" });
        let at = |time: &str| catalog::files_may_follow(&release, time.parse().unwrap());
        assert!(at("2026-12-14T06:20:00Z"));
        assert!(!at("2026-12-18T09:15:49Z"));
        let undated = serde_json::json!({});
        assert!(!catalog::files_may_follow(&undated, jiff::Timestamp::now()));
    }

    #[test]
    fn native_ids_round_trip_with_their_scope() {
        let catalog = Catalog::embedded();
        let entry = catalog.find("git").expect("git is in the catalog");
        let of = |scope| native_id(entry, &entry.example(scope, "x64"));
        assert_eq!(of(Scope::Machine), "machine:git");
        assert_eq!(of(Scope::User), "user:git");
        assert_eq!(
            parse_native_id("machine:git"),
            Some((Scope::Machine, "git", None))
        );
        assert_eq!(
            parse_native_id("user:vscode"),
            Some((Scope::User, "vscode", None))
        );
        assert_eq!(parse_native_id("git"), None);
    }

    /// Four runtimes side by side are four updates, and each finds its own
    /// install again.
    #[test]
    fn runtimes_side_by_side_are_updated_one_by_one() {
        let catalog = catalog::with_drafts();
        let runtime = |version: &str, arch: &str| InstalledApp {
            display_name: format!("Microsoft Windows Desktop Runtime - {version} ({arch})"),
            display_version: Some(format!("{version}.36225")),
            publisher: Some("Microsoft Corporation".into()),
            // Bundles are listed in the 32-bit view, whatever they install.
            ..catalog
                .find("dotnet-desktop")
                .unwrap()
                .example(Scope::Machine, "x86")
        };
        let installed = vec![
            runtime("8.0.29", "x64"),
            runtime("8.0.11", "x64"),
            runtime("8.0.29", "x86"),
            runtime("10.0.10", "x64"),
        ];
        let found = recognised(catalog.clone(), installed.clone());
        let ids: Vec<String> = found.iter().map(|(a, e)| native_id(e, a)).collect();
        assert_eq!(
            ids,
            [
                "machine:dotnet-desktop:8.0-x64",
                "machine:dotnet-desktop:8.0-x86",
                "machine:dotnet-desktop:10.0-x64",
            ]
        );
        for ((app, entry), id) in found.iter().zip(&ids) {
            let release = Release {
                version: "8.0.34".into(),
                ..Release::default()
            };
            let candidate = candidate_for(app, entry, &release);
            assert!(candidate.id.is_valid(), "{id}");
            assert_eq!(candidate.id.alias.as_deref(), Some("dotnet-desktop"));
            let (scope, _, instance) = parse_native_id(id).unwrap();
            let again = find_install(&installed, entry, scope, instance).unwrap();
            assert_eq!(again.display_name, app.display_name);
            assert_eq!(again.arch, app.arch);
            // The helper with administrator rights finds the same one.
            let asked = id.strip_prefix(DIRECT_MACHINE_SCOPE).unwrap();
            let there = machine_candidate(&catalog, &installed, asked, "8.0.34").unwrap();
            assert_eq!((&there.id, &there.name), (&candidate.id, &candidate.name));
            assert_eq!(there.installed.raw(), candidate.installed.raw());
        }
        let ask = |id: &str| machine_candidate(&catalog, &installed, id, "8.0.34");
        for wrong in [
            "dotnet-desktop",
            "dotnet-desktop:",
            "dotnet-desktop:9.0-x64",
            "dotnet-desktop:8.0-x64:1",
            "dotnet-desktop:../../evil",
            "dotnet-desktop:8.0 x64",
            "git:8.0-x64",
            "machine:dotnet-desktop:8.0-x64",
        ] {
            assert!(ask(wrong).is_err(), "{wrong}");
        }
        assert!(catalog.find_install_id("dotnet-desktop:9.0-x64").is_some());
        assert!(catalog.find_install_id("git").is_some());
        for wrong in ["git:x", "git:", "dotnet-desktop:", "dotnet-desktop:a/b"] {
            assert!(catalog.find_install_id(wrong).is_none(), "{wrong}");
        }
        assert_eq!(
            found[1].1.name_of(&found[1].0),
            ".NET Desktop Runtime 8.0 (x86)"
        );
        // The build number Windows shows does not make it newer than itself.
        let newest = Version::parse("8.0.29");
        assert!(!Version::parse("8.0.29.36225").is_upgrade_to(&newest));
    }

    /// What a scan would say here with the proposed entries. Installs nothing.
    #[cfg(windows)]
    #[tokio::test]
    #[ignore = "depends on what is installed on this machine"]
    async fn the_proposed_entries_on_this_machine() {
        let client = http::client(None, Duration::from_secs(30)).unwrap();
        let installed = installed_apps().await;
        let count = installed.len();
        let start = std::time::Instant::now();
        let found = recognised(catalog::with_drafts(), installed);
        println!("{count} programs recognised in {:?}", start.elapsed());
        for (app, entry) in found {
            if matches!(entry.source, Source::Github { .. }) {
                continue;
            }
            let id = native_id(&entry, &app);
            let release = resolve_installed(&client, &entry, &app, Purpose::Scan).await;
            let offered = release.unwrap_or_else(|e| panic!("{id}: {e}"));
            println!(
                "{id} {:?} -> {:?}",
                app.display_version,
                offered.map(|r| r.version)
            );
        }
    }

    /// The policy engine decides elevation from the candidate, so a per-user
    /// install must never be blocked for want of administrator rights.
    #[test]
    fn only_machine_wide_installs_need_elevation() {
        let catalog = Catalog::embedded();
        let entry = catalog.find("vscode").unwrap();
        let app = |scope| InstalledApp {
            display_name: "Microsoft Visual Studio Code (User)".into(),
            display_version: Some("1.140.0".into()),
            publisher: Some("Microsoft Corporation".into()),
            scope,
            arch: "x64",
            technology: Technology::Inno,
            install_dir: None,
            uninstall: None,
        };
        let release = Release {
            version: "1.142.0".into(),
            url: "https://vscode.download.prss.microsoft.com/x.exe".into(),
            ..Release::default()
        };
        assert!(!candidate_for(&app(Scope::User), entry, &release).requires_elevation());
        assert!(candidate_for(&app(Scope::Machine), entry, &release).requires_elevation());

        let c = candidate_for(&app(Scope::User), entry, &release);
        assert!(c.id.is_valid());
        // Holds can name the app by its catalog id.
        assert_eq!(c.id.alias.as_deref(), Some("vscode"));
    }

    #[test]
    fn programs_stay_in_the_order_of_the_computer_and_not_of_the_catalog() {
        let catalog = Catalog::embedded();
        let app = |id: &str, name: &str, publisher: &str| InstalledApp {
            display_name: name.into(),
            publisher: Some(publisher.into()),
            ..catalog.find(id).unwrap().example(Scope::Machine, "x64")
        };
        let mut installed = vec![
            app("vlc", "VLC media player", "VideoLAN"),
            app("git", "Not in the catalog", "Nobody"),
            app("git", "Git", "The Git Development Community"),
            app(
                "vscode",
                "Microsoft Visual Studio Code",
                "Microsoft Corporation",
            ),
        ];
        let mut expected = ["vlc", "git", "vscode"];
        for _ in 0..2 {
            let found = recognised(catalog.clone(), installed.clone());
            let ids: Vec<_> = found.iter().map(|(_, entry)| entry.id.as_str()).collect();
            assert_eq!(ids, expected);
            installed.reverse();
            expected.reverse();
        }
    }

    #[test]
    fn a_leftover_second_entry_does_not_produce_a_second_candidate() {
        let catalog = Catalog::embedded();
        let git = |dir: &str| InstalledApp {
            display_name: "Git".into(),
            display_version: Some("2.56.0".into()),
            publisher: Some("The Git Development Community".into()),
            scope: Scope::Machine,
            arch: "x64",
            technology: Technology::Inno,
            install_dir: Some(dir.into()),
            uninstall: None,
        };
        let found = recognised(catalog.clone(), vec![git("C:/a"), git("C:/b")]);
        assert_eq!(found.len(), 1);

        // The newest entry is the real one, whatever order the OS lists them.
        let mut newer = git("C:/b");
        newer.display_version = Some("2.56.1".into());
        let mut unreadable = git("C:/c");
        unreadable.display_version = None;
        for list in [
            vec![git("C:/a"), newer.clone(), unreadable.clone()],
            vec![unreadable, newer.clone(), git("C:/a")],
        ] {
            let found = recognised(catalog.clone(), list.clone());
            assert_eq!(found.len(), 1);
            assert_eq!(found[0].0.display_version.as_deref(), Some("2.56.1"));
            let entry = catalog.find("git").unwrap();
            let picked = find_install(&list, entry, Scope::Machine, None).unwrap();
            assert_eq!(picked.install_dir, newer.install_dir);
        }
    }

    /// An app whose publisher could not be reached must not look up to date.
    #[test]
    fn an_unreachable_publisher_is_listed_and_held_back() {
        let catalog = Catalog::embedded();
        let entry = catalog.find("git").unwrap();
        let app = InstalledApp {
            display_name: "Git".into(),
            display_version: Some("2.56.0".into()),
            publisher: Some("The Git Development Community".into()),
            scope: Scope::Machine,
            arch: "x64",
            technology: Technology::Inno,
            install_dir: None,
            uninstall: None,
        };
        let c = candidate_for(&app, entry, &Release::default());
        let policy = odysync_core::Policy {
            elevated: true,
            ..Default::default()
        };
        assert_eq!(
            policy.evaluate(&c),
            Some(odysync_core::SkipReason::UnknownAvailableVersion)
        );
    }
}
