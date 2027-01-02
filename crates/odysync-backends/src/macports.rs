//! MacPorts, next to Homebrew the other package manager of macOS.
//!
//! `port upgrade` has no way to name a version: it takes what the local index
//! of ports says. So the offer is read again right before the upgrade, without
//! letting MacPorts renew that index in between, and a target that moved is
//! refused.
//!
//! Commands used:
//!   - `port sync`: renew the index (needs root)
//!   - `port -q outdated`: list available updates
//!   - `port -q installed <name>`: read the installed version
//!   - `port -N upgrade <name>`: upgrade without questions (needs root)

use std::time::Duration;

use async_trait::async_trait;
use odysync_core::backend::Backend;
use odysync_core::error::Result;
use odysync_core::model::{BackendKind, PackageId, UpdateCandidate};
use odysync_core::proc;
use odysync_core::version::Version;
use odysync_core::version_native::Scheme;

use crate::guard;

const SCAN_TIMEOUT: Duration = Duration::from_secs(300);
const QUERY_TIMEOUT: Duration = Duration::from_secs(60);
/// A port without a ready build is compiled.
const INSTALL_TIMEOUT: Duration = Duration::from_secs(60 * 60);

pub struct MacPortsBackend;

impl MacPortsBackend {
    pub fn new() -> Self {
        Self
    }

    async fn outdated(name: Option<&str>) -> Result<Vec<UpdateCandidate>> {
        let mut args = vec!["-q", "outdated"];
        args.extend(name);
        let out = proc::run("port", &args, SCAN_TIMEOUT).await?;
        if !out.success() {
            return Err(guard::failed("port outdated", out));
        }
        Ok(parse_outdated(&out.stdout))
    }
}

impl Default for MacPortsBackend {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Backend for MacPortsBackend {
    fn kind(&self) -> BackendKind {
        BackendKind::MacPorts
    }

    fn display_name(&self) -> &str {
        "MacPorts"
    }

    async fn is_available(&self) -> bool {
        cfg!(target_os = "macos") && proc::exists("port", &["version"]).await
    }

    async fn scan(&self) -> Result<Vec<UpdateCandidate>> {
        // Without root the index stays as old as the last `port selfupdate`.
        if odysync_core::platform::is_elevated() {
            let _ = proc::run("port", &["-q", "sync"], SCAN_TIMEOUT).await;
        }
        Self::outdated(None).await
    }

    async fn apply(&self, candidate: &UpdateCandidate) -> Result<()> {
        guard::precheck(candidate)?;
        let name = candidate.id.native.as_str();
        // `port` takes expressions such as `all` or `outdated` for a name.
        if !is_port_name(name) {
            return Err(guard::refused(candidate, "not the name of a single port"));
        }
        let offered = Self::outdated(Some(name)).await?;
        guard::same_target(
            candidate,
            offered
                .iter()
                .find(|c| c.id == candidate.id)
                .map(|c| c.available.raw()),
        )?;
        guard::still_older(
            candidate,
            self.installed_version(candidate).await?.as_deref(),
        )?;
        let out = proc::run("port", &["-N", "upgrade", name], INSTALL_TIMEOUT).await?;
        if out.success() {
            Ok(())
        } else {
            Err(guard::failed(format!("port upgrade {name}"), out))
        }
    }

    async fn installed_version(&self, candidate: &UpdateCandidate) -> Result<Option<String>> {
        let name = candidate.id.native.as_str();
        if !is_port_name(name) {
            return Ok(None);
        }
        let out = proc::run("port", &["-q", "installed", name], QUERY_TIMEOUT).await?;
        Ok(parse_installed(&out.stdout, name))
    }
}

/// Words that `port` reads as a group of ports (port(1), "Pseudo-portnames").
fn is_port_name(name: &str) -> bool {
    const GROUPS: [&str; 13] = [
        "all",
        "current",
        "active",
        "inactive",
        "actinact",
        "installed",
        "uninstalled",
        "outdated",
        "obsolete",
        "requested",
        "unrequested",
        "leaves",
        "rleaves",
    ];
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
        && !name.starts_with('-')
        && !GROUPS.contains(&name.to_ascii_lowercase().as_str())
        && !["and", "or", "not"].contains(&name.to_ascii_lowercase().as_str())
}

/// Parse `port -q outdated`: `name  1.2_0 < 1.3_0  (reason)`.
///
/// The same version on both sides is a port built for an older macOS. It needs
/// building again, which is no update.
fn parse_outdated(stdout: &str) -> Vec<UpdateCandidate> {
    stdout
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let name = fields.next()?;
            let old = fields.next()?;
            if fields.next()? != "<" {
                return None;
            }
            let new = fields.next()?;
            (old != new && is_port_name(name)).then(|| UpdateCandidate {
                id: PackageId::new(BackendKind::MacPorts, name),
                name: name.to_string(),
                installed: Version::parse_as(old, Scheme::Rpm),
                available: Version::parse_as(new, Scheme::Rpm),
                size_bytes: None,
                expected_sha256: None,
            })
        })
        .collect()
}

/// Parse `port -q installed name`: `name @1.2_0+variant (active)`, one line
/// for each version that was kept. The active one is in use.
fn parse_installed(stdout: &str, name: &str) -> Option<String> {
    stdout.lines().find_map(|line| {
        let mut fields = line.split_whitespace();
        if fields.next()? != name {
            return None;
        }
        let version = fields.next()?.strip_prefix('@')?;
        if fields.next()? != "(active)" {
            return None;
        }
        // The variants follow the revision, which is a number.
        let (number, rest) = version.rsplit_once('_')?;
        let digits = rest.find(|c: char| !c.is_ascii_digit());
        let revision = digits.map_or(rest, |end| &rest[..end]);
        (!revision.is_empty()).then(|| format!("{number}_{revision}"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang_backends::assert_refuses_bad_input;

    // Format from `action_outdated` in macports-base, src/port/port.tcl.
    const OUTDATED: &str = "\
curl                           8.16.0_0 < 8.17.0_0       \n\
openssl3                       3.5.1_0 < 3.5.1_1         \n\
zlib                           1.3.1_0 < 1.3.1_0  (platform darwin 24 != darwin 25) \n\
icu                            78.1_0 > 76.1_2           !\n";

    #[test]
    fn reads_updates_and_leaves_rebuilds_and_newer_ones_out() {
        for text in [OUTDATED.to_string(), OUTDATED.replace('\n', "\r\n")] {
            let found = parse_outdated(&text);
            let names: Vec<_> = found.iter().map(|c| c.id.native.as_str()).collect();
            assert_eq!(names, ["curl", "openssl3"]);
            assert_eq!(found[1].available.raw(), "3.5.1_1");
            assert!(
                found
                    .iter()
                    .all(|c| c.installed.is_upgrade_to(&c.available))
            );
        }
        assert!(parse_outdated("").is_empty());
    }

    #[test]
    fn the_active_version_is_the_installed_one() {
        let text = "  curl @8.16.0_0+http2+ssl\n  curl @8.17.0_0+http2+ssl (active)\n";
        assert_eq!(parse_installed(text, "curl").as_deref(), Some("8.17.0_0"));
        assert_eq!(parse_installed("  curl @8.16.0_0\n", "curl"), None);
        let epoch = "  a_b @2026_01_02_3 (active)\n";
        assert_eq!(
            parse_installed(epoch, "a_b").as_deref(),
            Some("2026_01_02_3")
        );
    }

    #[test]
    fn a_word_for_many_ports_is_no_name() {
        for name in [
            "all",
            "Installed",
            "outdated",
            "not",
            "",
            "-f",
            "py*",
            "a b",
        ] {
            assert!(!is_port_name(name), "{name}");
        }
        assert!(is_port_name("py313-numpy"));
    }

    #[tokio::test]
    async fn apply_refuses_options_and_unknown_targets() {
        assert_refuses_bad_input(&MacPortsBackend::new(), "curl", Some(Scheme::Rpm)).await;
    }
}
