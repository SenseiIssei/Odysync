//! What was read from an entry's real installers, and whether it proves it.
//!
//! One small JSON file per entry in `crates/odysync-backends/catalog/evidence`.
//! The tool writes them in CI, a test in `direct` reads them, and nothing here
//! is part of the shipped program.

use std::collections::BTreeSet;

use regex::Regex;
use serde::{Deserialize, Serialize};

use super::catalog::{self, CatalogApp, InstallerKind, Source};
use super::sources;

pub const SCHEMA: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    pub schema: u32,
    pub id: String,
    pub version: String,
    /// When the installers were read, RFC 3339.
    pub checked_at: String,
    /// The CI run that read them.
    pub run: String,
    pub files: Vec<FileEvidence>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileEvidence {
    /// `machine` or `user`: the install this file is offered to.
    pub scope: String,
    pub arch: String,
    pub url: String,
    pub size_bytes: u64,
    /// Of the bytes that were downloaded.
    pub sha256: String,
    /// Who else names this hash: `publisher`, `winget`. Empty when nobody
    /// does, which leaves the signature as the only proof.
    pub hash_confirmed_by: Vec<String>,
    /// The whole subject, not just the name that is pinned.
    pub signer_subject: String,
    /// `nsis`, `inno`, `msi`, `burn` or `other`, read from the file itself.
    pub kind: String,
    pub file_version: Option<String>,
    pub product_name: Option<String>,
}

pub fn kind_name(kind: InstallerKind) -> &'static str {
    match kind {
        InstallerKind::Nsis => "nsis",
        InstallerKind::Inno => "inno",
        InstallerKind::Msi => "msi",
        InstallerKind::Burn => "burn",
        // Mozilla packs its setup, Google wrote its own: no mark to be found.
        InstallerKind::Exe => "other",
    }
}

/// Every install an entry can offer a file to, as `(scope, arch)`.
///
/// A per-user file counts only where the publisher ships a separate one;
/// otherwise both scopes get the same file and it is read once.
pub fn targets(entry: &CatalogApp) -> BTreeSet<(String, String)> {
    let pair = |scope: &str, arch: &str| (scope.to_string(), arch.to_string());
    match &entry.source {
        Source::Github {
            assets,
            user_assets,
            ..
        } => assets
            .keys()
            .map(|a| pair("machine", a))
            .chain(user_assets.keys().map(|a| pair("user", a)))
            .collect(),
        Source::Json { endpoints, .. } => endpoints
            .keys()
            .filter_map(|k| k.split_once('-'))
            .map(|(scope, arch)| pair(scope, arch))
            .collect(),
        Source::Nodejs => [pair("machine", "x64"), pair("machine", "arm64")].into(),
        Source::Mozilla { arches, .. } => arches.iter().map(|a| pair("machine", a)).collect(),
        Source::Chrome | Source::DotnetDesktop => {
            ["x64", "x86", "arm64"].map(|a| pair("machine", a)).into()
        }
        Source::Latest { urls, .. } => urls.keys().map(|a| pair("machine", a)).collect(),
        Source::Text(text) => text.files.keys().map(|a| pair("machine", a)).collect(),
    }
}

/// Why `evidence` does not prove `entry`; empty when it does.
pub fn problems(entry: &CatalogApp, evidence: &Evidence) -> Vec<String> {
    let mut out = Vec::new();
    if evidence.schema != SCHEMA {
        out.push(format!("unknown schema {}", evidence.schema));
    }
    if evidence.id != entry.id {
        out.push(format!("belongs to {}", evidence.id));
    }
    if evidence.checked_at.parse::<jiff::Timestamp>().is_err() {
        out.push("checked_at is not a time".into());
    }
    if !evidence.run.starts_with("https://github.com/") {
        out.push("does not name the CI run that read the files".into());
    }

    let mut read = BTreeSet::new();
    for file in &evidence.files {
        let label = format!("{} {}", file.scope, file.arch);
        if !read.insert((file.scope.clone(), file.arch.clone())) {
            out.push(format!("{label}: listed twice"));
        }
        if !entry.signer().matches(&file.signer_subject) {
            out.push(format!(
                "{label}: signed by {:?}, the entry pins {}",
                file.signer_subject,
                entry.signer()
            ));
        }
        if file.kind != kind_name(entry.installer) {
            out.push(format!(
                "{label}: the file is {}, the entry says {}",
                file.kind,
                kind_name(entry.installer)
            ));
        }
        if !catalog::is_sha256_hex(&file.sha256) || file.size_bytes == 0 {
            out.push(format!("{label}: no usable hash or size"));
        }
        let from_publisher = match &entry.source {
            Source::Github { repo, .. } => catalog::is_release_asset_of(repo, &file.url),
            Source::Json {
                download_prefix, ..
            } => file.url.starts_with(download_prefix.as_str()),
            Source::Nodejs => file.url.starts_with("https://nodejs.org/dist/"),
            Source::Mozilla { product, .. } => {
                file.url.starts_with(&sources::mozilla_prefix(product))
            }
            Source::Chrome => file.url.starts_with(sources::CHROME_FILES),
            Source::DotnetDesktop => file.url.starts_with(sources::DOTNET_FILES),
            Source::Text(text) => text.files.get(&file.arch).is_some_and(|address| {
                let fixed = address.split('{').next().unwrap_or(address);
                file.url.starts_with(fixed)
            }),
            Source::Latest {
                download_prefix, ..
            } => file.url.starts_with(download_prefix.as_str()),
        };
        if !from_publisher {
            out.push(format!("{label}: {} is not the publisher's", file.url));
        }
        // A Windows Installer package names itself the way the uninstall entry
        // will. Other installers carry a name of their own choosing.
        if entry.installer == InstallerKind::Msi {
            let recognised = file.product_name.as_deref().is_some_and(|name| {
                Regex::new(&entry.matcher.display_name).is_ok_and(|re| re.is_match(name))
            });
            if !recognised {
                out.push(format!(
                    "{label}: the package calls itself {:?}, which the entry does not recognise",
                    file.product_name
                ));
            }
        }
    }
    for (scope, arch) in targets(entry) {
        if !read.contains(&(scope.clone(), arch.clone())) {
            out.push(format!("{scope} {arch}: never read"));
        }
    }
    out
}
