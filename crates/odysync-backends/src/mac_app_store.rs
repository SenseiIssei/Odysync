//! Apps from the Mac App Store. It reports, but does not install.
//!
//! Apple offers no command line for its store. `mas`
//! (<https://github.com/mas-cli/mas>) reads what is installed and asks Apple
//! for the newest version. Installing with it needs root and the user's Apple
//! account at the same time, and it cannot be told which version to take. So
//! the user presses Update in the App Store.
//!
//! Commands used:
//!   - `mas outdated --json`: list available updates, one JSON object each
//!   - `mas outdated`: the same as text, for versions without `--json`

use std::time::Duration;

use async_trait::async_trait;
use odysync_core::backend::Backend;
use odysync_core::error::{Error, Result};
use odysync_core::model::{BackendKind, PackageId, UpdateCandidate};
use odysync_core::proc;
use odysync_core::version::Version;
use serde_json::Value;

use crate::guard;

const SCAN_TIMEOUT: Duration = Duration::from_secs(180);

pub struct MacAppStoreBackend;

impl MacAppStoreBackend {
    pub fn new() -> Self {
        Self
    }
}

impl Default for MacAppStoreBackend {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Backend for MacAppStoreBackend {
    fn kind(&self) -> BackendKind {
        BackendKind::MacAppStore
    }

    fn display_name(&self) -> &str {
        "Mac App Store"
    }

    async fn is_available(&self) -> bool {
        cfg!(target_os = "macos") && proc::exists("mas", &["version"]).await
    }

    async fn scan(&self) -> Result<Vec<UpdateCandidate>> {
        let out = proc::run("mas", &["outdated", "--json"], SCAN_TIMEOUT).await?;
        if out.success() {
            return parse_json(&out.stdout);
        }
        let out = proc::run("mas", &["outdated"], SCAN_TIMEOUT).await?;
        if !out.success() {
            return Err(guard::failed("mas outdated", out));
        }
        Ok(parse_text(&out.stdout))
    }

    async fn apply(&self, candidate: &UpdateCandidate) -> Result<()> {
        guard::precheck(candidate)?;
        Err(Error::unavailable(
            "Mac App Store",
            format!(
                "only the App Store itself can update {}; open it and choose Updates",
                candidate.name
            ),
        ))
    }

    async fn installed_version(&self, candidate: &UpdateCandidate) -> Result<Option<String>> {
        let out = proc::run("mas", &["list"], SCAN_TIMEOUT).await?;
        if !out.success() {
            return Ok(None);
        }
        Ok(out.stdout.lines().find_map(|line| {
            let (id, _, version) = split_line(line)?;
            (id == candidate.id.native).then(|| version.to_string())
        }))
    }
}

fn candidate(id: &str, name: &str, old: &str, new: &str) -> Option<UpdateCandidate> {
    let number = !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit());
    (number && !old.is_empty() && !new.is_empty()).then(|| UpdateCandidate {
        id: PackageId::new(BackendKind::MacAppStore, id),
        name: if name.is_empty() { id } else { name }.to_string(),
        installed: Version::parse(old),
        available: Version::parse(new),
        size_bytes: None,
        expected_sha256: None,
    })
}

/// One JSON object after the other, without an array around them.
fn parse_json(stdout: &str) -> Result<Vec<UpdateCandidate>> {
    let mut found = Vec::new();
    for app in serde_json::Deserializer::from_str(stdout).into_iter::<Value>() {
        let app = app.map_err(|e| Error::parse("mas outdated --json", e.to_string()))?;
        let text = |key: &str| match &app[key] {
            Value::String(s) => s.trim().to_string(),
            Value::Number(n) => n.to_string(),
            _ => String::new(),
        };
        found.extend(candidate(
            &text("adamID"),
            &text("name"),
            &text("version"),
            &text("newVersion"),
        ));
    }
    Ok(found)
}

/// `497799835  Xcode  (15.4 -> 16.0)`
fn parse_text(stdout: &str) -> Vec<UpdateCandidate> {
    stdout
        .lines()
        .filter_map(|line| {
            let (id, name, versions) = split_line(line)?;
            let (old, new) = versions.split_once("->")?;
            candidate(id, name, old.trim(), new.trim())
        })
        .collect()
}

/// The number, the name and what stands in the last brackets.
fn split_line(line: &str) -> Option<(&str, &str, &str)> {
    let (id, rest) = line.trim().split_once(char::is_whitespace)?;
    let (name, version) = rest.strip_suffix(')')?.rsplit_once('(')?;
    Some((id, name.trim(), version.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang_backends::assert_refuses_bad_input;

    #[test]
    fn reads_a_stream_of_objects() {
        // Keys from Sources/mas/Models of mas-cli.
        let text = r#"{"adamID":497799835,"name":"Xcode","newVersion":"16.0","version":"15.4"}
{"adamID":"1","name":"Two (2)","newVersion":"2.1","version":"2.0"}
{"name":"No number","newVersion":"2","version":"1"}"#;
        let found = parse_json(text).unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].id.native, "497799835");
        assert_eq!(found[1].name, "Two (2)");
        assert!(found[0].installed.is_upgrade_to(&found[0].available));
        assert!(parse_json("").unwrap().is_empty());
        assert!(parse_json("{").is_err());
    }

    #[test]
    fn reads_the_text_of_older_versions() {
        let found =
            parse_text(" 497799835  Xcode           (15.4 -> 16.0)\n1 A (b) (1.0 -> 1.1)\nx\n");
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].available.raw(), "16.0");
        assert_eq!(found[1].name, "A (b)");
    }

    #[tokio::test]
    async fn apply_sends_the_user_to_the_app_store() {
        let found = parse_text("497799835 Xcode (15.4 -> 16.0)\n");
        let err = MacAppStoreBackend::new()
            .apply(&found[0])
            .await
            .unwrap_err();
        assert!(matches!(err, Error::BackendUnavailable { .. }));
        assert!(err.to_string().contains("App Store"));
    }

    #[tokio::test]
    async fn apply_refuses_options_and_unknown_targets() {
        assert_refuses_bad_input(&MacAppStoreBackend::new(), "497799835", None).await;
    }
}
