//! Global packages of pnpm. npm does not see them, and the other way round.
//!
//! Commands used:
//!   - `pnpm outdated -g --format json`
//!   - `pnpm list -g --depth=0 --json`
//!   - `pnpm add -g <name>@<version>`

use std::collections::BTreeMap;
use std::time::Duration;

use async_trait::async_trait;
use odysync_core::backend::Backend;
use odysync_core::error::{Error, Result};
use odysync_core::model::{BackendKind, InstalledPackage, PackageId, UpdateCandidate};
use odysync_core::proc;
use odysync_core::version::Version;
use serde::Deserialize;

use crate::guard;

const QUERY_TIMEOUT: Duration = Duration::from_secs(60);
const SCAN_TIMEOUT: Duration = Duration::from_secs(180);
const INSTALL_TIMEOUT: Duration = Duration::from_secs(10 * 60);

pub struct PnpmBackend;

impl PnpmBackend {
    pub fn new() -> Self {
        Self
    }
}

impl Default for PnpmBackend {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Backend for PnpmBackend {
    fn kind(&self) -> BackendKind {
        BackendKind::Pnpm
    }

    fn display_name(&self) -> &str {
        "pnpm (global)"
    }

    async fn is_available(&self) -> bool {
        proc::exists("pnpm", &["--version"]).await
    }

    async fn scan(&self) -> Result<Vec<UpdateCandidate>> {
        let args = ["outdated", "-g", "--format", "json"];
        let out = proc::run("pnpm", &args, SCAN_TIMEOUT).await?;
        // Exit 1 means updates as well as failure; only the output tells them
        // apart.
        match parse_outdated(&out.stdout) {
            Err(_) if !out.success() => Err(guard::failed("pnpm outdated -g", out)),
            found => found,
        }
    }

    async fn apply(&self, candidate: &UpdateCandidate) -> Result<()> {
        guard::precheck(candidate)?;
        guard::still_older(
            candidate,
            self.installed_version(candidate).await?.as_deref(),
        )?;
        let package = format!("{}@{}", candidate.id.native, candidate.available.raw());
        let out = proc::run("pnpm", &["add", "-g", &package], INSTALL_TIMEOUT).await?;
        if out.success() {
            Ok(())
        } else {
            Err(guard::failed(format!("pnpm add -g {package}"), out))
        }
    }

    async fn list_installed(&self) -> Result<Vec<InstalledPackage>> {
        let args = ["list", "-g", "--depth=0", "--json"];
        let out = proc::run("pnpm", &args, QUERY_TIMEOUT).await?;
        if !out.success() {
            return Err(guard::failed("pnpm list -g", out));
        }
        parse_list(&out.stdout)
    }

    async fn installed_version(&self, candidate: &UpdateCandidate) -> Result<Option<String>> {
        Ok(self
            .list_installed()
            .await?
            .into_iter()
            .find(|p| p.id.native == candidate.id.native)
            .map(|p| p.version))
    }
}

fn parse_outdated(stdout: &str) -> Result<Vec<UpdateCandidate>> {
    #[derive(Deserialize)]
    struct Entry {
        current: Option<String>,
        latest: Option<String>,
    }
    let parsed: BTreeMap<String, Entry> = serde_json::from_str(stdout.trim())
        .map_err(|e| Error::parse("pnpm outdated", e.to_string()))?;
    Ok(parsed
        .into_iter()
        .filter_map(|(name, entry)| {
            // A linked folder has no number.
            let current = entry.current.filter(|v| is_number(v))?;
            let latest = entry.latest.filter(|v| is_number(v))?;
            Some(UpdateCandidate {
                id: PackageId::new(BackendKind::Pnpm, name.as_str()),
                name,
                installed: Version::parse(&current),
                available: Version::parse(&latest),
                size_bytes: None,
                expected_sha256: None,
            })
        })
        .collect())
}

fn is_number(version: &str) -> bool {
    version.starts_with(|c: char| c.is_ascii_digit())
}

/// One entry for each global folder, with the packages in it.
fn parse_list(stdout: &str) -> Result<Vec<InstalledPackage>> {
    #[derive(Deserialize)]
    struct Folder {
        #[serde(default)]
        dependencies: BTreeMap<String, Package>,
    }
    #[derive(Deserialize)]
    struct Package {
        version: String,
    }
    let folders: Vec<Folder> = serde_json::from_str(stdout.trim())
        .map_err(|e| Error::parse("pnpm list", e.to_string()))?;
    Ok(folders
        .into_iter()
        .flat_map(|f| f.dependencies)
        .filter(|(_, package)| is_number(&package.version))
        .map(|(name, package)| InstalledPackage {
            id: PackageId::new(BackendKind::Pnpm, name.as_str()),
            name,
            version: package.version,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang_backends::assert_refuses_bad_input;

    #[test]
    fn reads_what_is_outdated() {
        // Captured from pnpm 12.31.0; the last two are made up after it.
        let text = r#"{
  "is-odd": {"current": "3.0.0", "latest": "3.0.1", "wanted": "3.0.0",
             "isDeprecated": false, "dependencyType": "dependencies"},
  "@scope/tool": {"current": "1.0.0", "latest": "2.0.0", "wanted": "1.0.0"},
  "mine": {"current": "link:../mine", "latest": "2.0.0", "wanted": "link:../mine"}
}"#;
        let found = parse_outdated(text).unwrap();
        let names: Vec<_> = found.iter().map(|c| c.id.native.as_str()).collect();
        assert_eq!(names, ["@scope/tool", "is-odd"]);
        assert!(found[1].installed.is_upgrade_to(&found[1].available));
        assert!(parse_outdated("{}").unwrap().is_empty());
        assert!(parse_outdated("ERR_PNPM_NO_GLOBAL_BIN_DIR").is_err());
    }

    #[test]
    fn reads_what_is_installed() {
        let text = r#"[{"path": "C:/pn/global/v11", "private": true, "dependencies": {
  "is-odd": {"from": "is-odd", "version": "3.0.1", "path": "x"},
  "mine": {"from": "mine", "version": "link:../mine", "path": "y"}}}]"#;
        let found = parse_list(text).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].version, "3.0.1");
        assert!(
            parse_list(r#"[{"path": "x", "private": true}]"#)
                .unwrap()
                .is_empty()
        );
    }

    #[tokio::test]
    async fn apply_refuses_options_and_unknown_targets() {
        assert_refuses_bad_input(&PnpmBackend::new(), "is-odd", None).await;
    }
}
