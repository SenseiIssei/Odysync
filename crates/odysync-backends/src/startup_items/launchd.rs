//! Startup entries on macOS: LaunchAgents, switched through `launchctl` in the
//! user's own domain. That lasts across restarts and needs no root.

use std::path::PathBuf;
use std::time::Duration;

use odysync_core::changes::Step;

use super::{Place, StartupItem, StartupSource, parse_launch_agent, parse_print_disabled};

pub(super) struct Machine {
    domain: String,
    dirs: Vec<PathBuf>,
}

/// Called on a blocking thread, so waiting here holds up nobody.
fn run(program: &str, args: &[&str]) -> anyhow::Result<String> {
    let out = tokio::runtime::Handle::current().block_on(odysync_core::proc::run(
        program,
        args,
        Duration::from_secs(20),
    ))?;
    anyhow::ensure!(
        out.success(),
        "{program} {} failed: {}",
        args.join(" "),
        out.stderr.trim()
    );
    Ok(out.stdout)
}

pub(super) fn here() -> anyhow::Result<Machine> {
    let uid = run("id", &["-u"])?.trim().to_string();
    anyhow::ensure!(
        !uid.is_empty() && uid.bytes().all(|b| b.is_ascii_digit()),
        "could not read the user id"
    );
    let mut dirs = Vec::new();
    if let Some(home) = std::env::var_os("HOME") {
        dirs.push(PathBuf::from(home).join("Library").join("LaunchAgents"));
    }
    dirs.push(PathBuf::from("/Library/LaunchAgents"));
    Ok(Machine {
        domain: format!("gui/{uid}"),
        dirs,
    })
}

/// A launchd label is reverse-DNS; anything else is not one of ours.
fn is_label(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

impl Machine {
    fn switched_off(&self) -> anyhow::Result<Vec<String>> {
        Ok(parse_print_disabled(&run(
            "launchctl",
            &["print-disabled", &self.domain],
        )?))
    }

    fn switch(&self, label: &str, enable: bool) -> anyhow::Result<()> {
        anyhow::ensure!(is_label(label), "not a launchd label: {label}");
        let verb = if enable { "enable" } else { "disable" };
        run("launchctl", &[verb, &format!("{}/{label}", self.domain)])?;
        Ok(())
    }

    pub(super) fn list(&self) -> anyhow::Result<Vec<StartupItem>> {
        let switched_off = self.switched_off().unwrap_or_default();
        let mut items = Vec::new();
        for dir in &self.dirs {
            for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("plist") {
                    continue;
                }
                let Some((label, command, off_in_plist)) = std::fs::read(&path)
                    .ok()
                    .and_then(|bytes| parse_launch_agent(&bytes))
                else {
                    continue;
                };
                items.push(StartupItem {
                    enabled: !off_in_plist && !switched_off.contains(&label),
                    name: label,
                    label: None,
                    command,
                    location: dir.display().to_string(),
                    source: StartupSource::Launchd,
                    needs_admin: false,
                    publisher: None,
                    measured: None,
                });
            }
        }
        Ok(items)
    }

    pub(super) fn steps_for(
        &self,
        name: &str,
        _location: &str,
        enable: bool,
    ) -> anyhow::Result<(String, Vec<Step>)> {
        anyhow::ensure!(is_label(name), "not a launchd label: {name}");
        let item = self
            .list()?
            .into_iter()
            .find(|item| item.name == name)
            .ok_or_else(|| anyhow::anyhow!("There is no startup entry named {name}."))?;
        let steps = if item.enabled == enable {
            Vec::new()
        } else {
            vec![Step::LaunchAgent {
                label: name.to_string(),
                enabled: enable,
            }]
        };
        Ok((name.to_string(), steps))
    }
}

fn not_here() -> anyhow::Error {
    anyhow::anyhow!("This change was not made on macOS.")
}

impl Place for Machine {
    fn is_as_left(&self, step: &Step) -> anyhow::Result<bool> {
        match step {
            Step::LaunchAgent { label, enabled } => {
                Ok(self.switched_off()?.contains(label) != *enabled)
            }
            _ => Err(not_here()),
        }
    }

    fn make(&self, step: &Step) -> anyhow::Result<()> {
        match step {
            Step::LaunchAgent { label, enabled } => self.switch(label, *enabled),
            _ => Err(not_here()),
        }
    }

    fn unmake(&self, step: &Step) -> anyhow::Result<()> {
        match step {
            Step::LaunchAgent { label, enabled } => self.switch(label, !enabled),
            _ => Err(not_here()),
        }
    }

    fn allows(&self, step: &Step) -> bool {
        matches!(step, Step::LaunchAgent { .. })
    }
}
