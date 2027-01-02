//! Programs installed with `uv tool install`.
//!
//! `uv tool install name==version` would take the exact version, but it also
//! replaces what the user asked for when installing it, and forgets extras.
//! `uv tool upgrade` keeps both and names no version. So the offer is read
//! again right before, and a target that moved is refused.
//!
//! Commands used:
//!   - `uv tool list --outdated --show-version-specifiers`
//!   - `uv tool list`
//!   - `uv tool upgrade <name>`

use std::time::Duration;

use async_trait::async_trait;
use odysync_core::backend::Backend;
use odysync_core::error::Result;
use odysync_core::model::{BackendKind, InstalledPackage, PackageId, UpdateCandidate};
use odysync_core::proc;
use odysync_core::version::Version;

use crate::guard;

const QUERY_TIMEOUT: Duration = Duration::from_secs(60);
const SCAN_TIMEOUT: Duration = Duration::from_secs(180);
const INSTALL_TIMEOUT: Duration = Duration::from_secs(15 * 60);

pub struct UvToolBackend;

impl UvToolBackend {
    pub fn new() -> Self {
        Self
    }

    async fn outdated() -> Result<Vec<UpdateCandidate>> {
        let args = ["tool", "list", "--outdated", "--show-version-specifiers"];
        let out = proc::run("uv", &args, SCAN_TIMEOUT).await?;
        if !out.success() {
            return Err(guard::failed("uv tool list --outdated", out));
        }
        Ok(parse_outdated(&out.stdout))
    }
}

impl Default for UvToolBackend {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Backend for UvToolBackend {
    fn kind(&self) -> BackendKind {
        BackendKind::UvTool
    }

    fn display_name(&self) -> &str {
        "uv tools"
    }

    async fn is_available(&self) -> bool {
        // Older versions of uv cannot say what is outdated.
        proc::run("uv", &["tool", "list", "--help"], QUERY_TIMEOUT)
            .await
            .is_ok_and(|out| out.success() && out.stdout.contains("--outdated"))
    }

    async fn scan(&self) -> Result<Vec<UpdateCandidate>> {
        Self::outdated().await
    }

    async fn apply(&self, candidate: &UpdateCandidate) -> Result<()> {
        guard::precheck(candidate)?;
        let offered = Self::outdated().await?;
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
        let name = candidate.id.native.as_str();
        let out = proc::run("uv", &["tool", "upgrade", name], INSTALL_TIMEOUT).await?;
        if out.success() {
            Ok(())
        } else {
            Err(guard::failed(format!("uv tool upgrade {name}"), out))
        }
    }

    async fn list_installed(&self) -> Result<Vec<InstalledPackage>> {
        let out = proc::run("uv", &["tool", "list"], QUERY_TIMEOUT).await?;
        if !out.success() {
            return Err(guard::failed("uv tool list", out));
        }
        Ok(out
            .stdout
            .lines()
            .filter_map(|line| {
                let (name, version, _) = split_line(line)?;
                Some(InstalledPackage {
                    id: PackageId::new(BackendKind::UvTool, name),
                    name: name.to_string(),
                    version: version.to_string(),
                })
            })
            .collect())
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

/// `ruff v0.5.0 [required: >=0.5] [latest: 0.6.0]`, with a line `- ruff` below
/// for each command of the tool.
fn split_line(line: &str) -> Option<(&str, &str, &str)> {
    let (name, rest) = line.trim_end().split_once(" v")?;
    let (version, notes) = rest.split_once(' ').unwrap_or((rest, ""));
    let plain = !name.contains(char::is_whitespace) && !name.starts_with('-');
    (plain && version.starts_with(|c: char| c.is_ascii_digit())).then_some((name, version, notes))
}

/// Whether the user asked for a version that `uv tool upgrade` does not leave.
fn holds(required: &str) -> bool {
    ["==", "<", "~=", "@"]
        .iter()
        .any(|op| required.contains(op))
}

fn parse_outdated(stdout: &str) -> Vec<UpdateCandidate> {
    let note = |notes: &str, key: &str| {
        let (_, rest) = notes.split_once(&format!("[{key}: "))?;
        Some(rest.split_once(']')?.0.trim().to_string())
    };
    stdout
        .lines()
        .filter_map(|line| {
            let (name, version, notes) = split_line(line)?;
            let latest = note(notes, "latest")?;
            if note(notes, "required").is_some_and(|r| holds(&r)) {
                return None;
            }
            Some(UpdateCandidate {
                id: PackageId::new(BackendKind::UvTool, name),
                name: name.to_string(),
                installed: Version::parse(version),
                available: Version::parse(&latest),
                size_bytes: None,
                expected_sha256: None,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang_backends::assert_refuses_bad_input;

    // Captured from uv 0.14.0; the line of `black` is made up after them.
    const OUTDATED: &str = "\
pycowsay v0.0.0.1 [required: <0.0.0.2] [latest: 0.0.0.2]
- pycowsay
ruff v0.5.1 [required: ==0.5.1] [latest: 0.17.8]
- ruff
black v25.1.0 [required: >=25] [latest: 26.1.0]
- black
- blackd
httpie v3.2.0 [latest: 3.2.4]
- http
";

    #[test]
    fn leaves_out_what_the_user_holds() {
        for text in [OUTDATED.to_string(), OUTDATED.replace('\n', "\r\n")] {
            let found = parse_outdated(&text);
            let names: Vec<_> = found.iter().map(|c| c.id.native.as_str()).collect();
            assert_eq!(names, ["black", "httpie"]);
            assert_eq!(found[1].installed.raw(), "3.2.0");
            assert_eq!(found[1].available.raw(), "3.2.4");
        }
        assert!(parse_outdated("No tools installed\n").is_empty());
    }

    #[test]
    fn commands_of_a_tool_are_no_tools() {
        assert!(split_line("- very v1.0").is_none());
        assert_eq!(split_line("ruff v0.5.0"), Some(("ruff", "0.5.0", "")));
    }

    #[tokio::test]
    async fn apply_refuses_options_and_unknown_targets() {
        assert_refuses_bad_input(&UvToolBackend::new(), "ruff", None).await;
    }
}
