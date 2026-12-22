//! Startup entries on Linux: `.desktop` files in the XDG autostart folders.
//!
//! The user's own file is edited in place. An entry of the system gets a file
//! of the same name in the user's folder, which overrides it: that is how the
//! specification says to switch one off.

use std::path::{Path, PathBuf};

use odysync_core::changes::Step;

use super::{Place, StartupItem, StartupSource, parse_desktop_entry, with_autostart};

pub(super) struct Machine {
    user: PathBuf,
    system: Vec<PathBuf>,
}

pub(super) fn here() -> anyhow::Result<Machine> {
    let user = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .ok_or_else(|| anyhow::anyhow!("no home directory"))?
        .join("autostart");
    let dirs = std::env::var("XDG_CONFIG_DIRS").unwrap_or_else(|_| "/etc/xdg".into());
    let system = dirs
        .split(':')
        .filter(|d| d.starts_with('/'))
        .map(|d| PathBuf::from(d).join("autostart"))
        .collect();
    Ok(Machine { user, system })
}

fn is_desktop_file(name: &str) -> bool {
    !name.contains('/') && !name.starts_with('.') && name.ends_with(".desktop")
}

fn read(path: &Path) -> std::io::Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

impl Machine {
    fn user_file(&self, file: &str) -> anyhow::Result<PathBuf> {
        anyhow::ensure!(is_desktop_file(file), "not a startup entry: {file}");
        Ok(self.user.join(file))
    }

    fn write(&self, file: &str, content: Option<&str>) -> anyhow::Result<()> {
        let path = self.user_file(file)?;
        match content {
            Some(content) => {
                std::fs::create_dir_all(&self.user)?;
                std::fs::write(path, content)?;
            }
            None => match std::fs::remove_file(path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            },
        }
        Ok(())
    }

    pub(super) fn list(&self) -> anyhow::Result<Vec<StartupItem>> {
        let mut items: Vec<StartupItem> = Vec::new();
        for dir in std::iter::once(&self.user).chain(&self.system) {
            let files = std::fs::read_dir(dir).into_iter().flatten().flatten();
            for file in files {
                let file_name = file.file_name().to_string_lossy().into_owned();
                let name = file_name.trim_end_matches(".desktop");
                // The user's file and the earlier folder win.
                if !is_desktop_file(&file_name) || items.iter().any(|i| i.name == name) {
                    continue;
                }
                let entry =
                    parse_desktop_entry(&read(&file.path()).ok().flatten().unwrap_or_default());
                items.push(StartupItem {
                    enabled: entry.enabled(),
                    name: name.to_string(),
                    label: entry.name,
                    command: entry.exec.unwrap_or_default(),
                    location: dir.display().to_string(),
                    source: StartupSource::Xdg,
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
        let file = format!("{name}.desktop");
        let before = read(&self.user_file(&file)?)?;
        let source = match &before {
            Some(own) => own.clone(),
            None => {
                let mut found = None;
                for dir in &self.system {
                    found = read(&dir.join(&file))?;
                    if found.is_some() {
                        break;
                    }
                }
                found.ok_or_else(|| anyhow::anyhow!("There is no startup entry named {name}."))?
            }
        };
        let entry = parse_desktop_entry(&source);
        let steps = if entry.enabled() == enable {
            Vec::new()
        } else {
            vec![Step::AutostartFile {
                file,
                before,
                after: with_autostart(&source, enable),
            }]
        };
        Ok((entry.name.unwrap_or_else(|| name.to_string()), steps))
    }
}

fn not_here() -> anyhow::Error {
    anyhow::anyhow!("This change was not made on Linux.")
}

impl Place for Machine {
    fn is_as_left(&self, step: &Step) -> anyhow::Result<bool> {
        match step {
            Step::AutostartFile { file, after, .. } => {
                Ok(read(&self.user_file(file)?)?.as_ref() == Some(after))
            }
            _ => Err(not_here()),
        }
    }

    fn make(&self, step: &Step) -> anyhow::Result<()> {
        match step {
            Step::AutostartFile { file, after, .. } => self.write(file, Some(after)),
            _ => Err(not_here()),
        }
    }

    fn unmake(&self, step: &Step) -> anyhow::Result<()> {
        match step {
            Step::AutostartFile { file, before, .. } => self.write(file, before.as_deref()),
            _ => Err(not_here()),
        }
    }

    fn allows(&self, step: &Step) -> bool {
        matches!(step, Step::AutostartFile { .. })
    }
}

#[cfg(test)]
mod tests {
    use odysync_core::changes::ChangeLog;

    use super::super::{carry_out, put_back, switched};
    use super::*;

    const ENTRY: &str = "[Desktop Entry]\nName=Cloud\nExec=/usr/bin/cloud\n";

    #[test]
    fn a_system_entry_is_overridden_and_the_override_goes_again() {
        let dir = tempfile::tempdir().unwrap();
        let machine = Machine {
            user: dir.path().join("user"),
            system: vec![dir.path().join("system")],
        };
        std::fs::create_dir(&machine.system[0]).unwrap();
        let system = machine.system[0].join("cloud.desktop");
        std::fs::write(&system, ENTRY).unwrap();
        let log = ChangeLog::at(dir.path().join("changes.json"));

        let (label, steps) = machine.steps_for("cloud", "", false).unwrap();
        assert_eq!(label, "Cloud");
        carry_out(&log, &machine, switched(&label, false), steps).unwrap();
        assert!(!machine.list().unwrap()[0].enabled);
        assert_eq!(std::fs::read_to_string(&system).unwrap(), ENTRY);

        let id = log.entries().unwrap()[0].id.clone();
        put_back(&log, &machine, &id, false).unwrap();
        assert!(!machine.user.join("cloud.desktop").exists());
        assert!(machine.list().unwrap()[0].enabled);
    }

    #[test]
    fn a_name_stays_inside_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        let machine = Machine {
            user: dir.path().to_path_buf(),
            system: Vec::new(),
        };
        for name in ["../x", "a/b", ""] {
            assert!(machine.steps_for(name, "", false).is_err(), "{name}");
        }
    }
}
