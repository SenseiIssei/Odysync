//! Updating a program that is open: ask it to close, or wait until it is.
//!
//! Only ever because somebody pressed a button for this one program. Unattended
//! care, the command line and everything else that has no window have no way in
//! here, and must not get one.
//!
//! Nothing is forced. Windows' Restart Manager asks the program the way it asks
//! before a restart; one that says no, or shows a question, stays open.

use odysync_backends::direct::catalog::{Catalog, CatalogApp, InstalledApp};
use odysync_backends::direct::inventory;
use odysync_backends::direct::{native_id, parse_native_id};
use odysync_core::model::{BackendKind, UpdateCandidate};
use odysync_core::version::Version;
use odysync_core::{Error, Result, Said};

#[cfg(windows)]
pub(crate) mod windows;
#[cfg(windows)]
pub use windows::{Closed, Process, close, is_shutting_down, processes, wait};

/// What can be done about a program that is in the way of its update.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    pub running: bool,
    pub can_close: bool,
    pub can_wait: bool,
    /// Whether it comes back by itself once it was closed and updated.
    pub restarts: bool,
    /// Why it cannot be closed.
    pub why: Option<Said>,
}

impl Options {
    pub const NOT_RUNNING: Self = Self {
        running: false,
        can_close: false,
        can_wait: false,
        restarts: false,
        why: None,
    };
}

pub fn stays_open(name: &str) -> Error {
    said(
        "openProgram.staysOpen",
        "{name} stayed open, perhaps because of unsaved work. Nothing was installed.",
        name,
    )
}

pub fn no_window(name: &str) -> Error {
    said(
        "openProgram.noWindow",
        "{name} has no window Odysync could ask to close. Close it yourself.",
        name,
    )
}

pub fn not_yours(name: &str) -> Error {
    said(
        "openProgram.notYours",
        "{name} runs with other rights than Odysync. Close it yourself.",
        name,
    )
}

pub fn cannot_wait(name: &str) -> Error {
    said(
        "openProgram.cannotWait",
        "Odysync cannot tell when {name} is closed. Close it and update again.",
        name,
    )
}

pub fn shutting_down(name: &str) -> Error {
    said(
        "openProgram.shuttingDown",
        "Windows is shutting down, so {name} was not updated.",
        name,
    )
}

fn said(id: &'static str, en: &'static str, name: &str) -> Error {
    Error::Said(Said::new(id, en).with("name", name))
}

/// Where a program lives and what belongs to it.
#[derive(Debug, Clone)]
pub struct Program {
    pub name: String,
    entry: CatalogApp,
    pub(crate) app: InstalledApp,
}

impl Program {
    /// The installed program behind an update that comes straight from its
    /// publisher. `None` for every other source: nobody knows there which
    /// processes are the program.
    pub async fn of(candidate: &UpdateCandidate) -> Option<Self> {
        if candidate.id.backend != BackendKind::Direct {
            return None;
        }
        let native = candidate.id.native.clone();
        tokio::task::spawn_blocking(move || {
            Self::find(&Catalog::embedded(), inventory::installed_apps(), &native)
        })
        .await
        .ok()?
    }

    pub(crate) fn find(
        catalog: &Catalog,
        installed: Vec<InstalledApp>,
        native: &str,
    ) -> Option<Self> {
        let (_, id, _) = parse_native_id(native)?;
        let entry = catalog.find(id)?;
        let version = |a: &InstalledApp| Version::parse(a.display_version.as_deref().unwrap_or(""));
        let app = installed
            .into_iter()
            .filter_map(|a| entry.recognise(a))
            .filter(|a| native_id(entry, a) == native)
            // An older entry is a leftover, as for the scan.
            .reduce(|known, app| {
                if version(&known).is_upgrade_to(&version(&app)) {
                    app
                } else {
                    known
                }
            })?;
        Some(Self {
            name: entry.name_of(&app),
            entry: entry.clone(),
            app,
        })
    }

    /// Whether this file being run is what stands in the way of an update. The
    /// same question the update itself asks.
    #[cfg_attr(not(windows), allow(dead_code))]
    fn owner(&self) -> impl Fn(&std::path::PathBuf) -> bool + '_ {
        let dir = self.app.install_dir.as_deref();
        let folders = dir.map(inventory::folders_of).unwrap_or_default();
        move |exe| {
            let exe = std::slice::from_ref(exe);
            let inside = |dir: &std::path::PathBuf| inventory::running_inside(dir, exe).is_some();
            folders.iter().any(inside)
                || inventory::running_named(&self.entry.processes, exe).is_some()
        }
    }

    #[cfg(windows)]
    fn processes(&self) -> Result<Vec<Process>> {
        processes(self.owner())
    }

    #[cfg(windows)]
    pub fn options(&self) -> Result<Options> {
        windows::options(&self.name, &self.processes()?)
    }

    #[cfg(not(windows))]
    pub fn options(&self) -> Result<Options> {
        Ok(Options::NOT_RUNNING)
    }

    #[cfg(windows)]
    pub fn is_running(&self) -> Result<bool> {
        Ok(!self.processes()?.is_empty())
    }

    /// Ask it to close, and wait until it has. `None` if it was not open.
    #[cfg(windows)]
    pub async fn close(&self, cancel: &crate::helper::call::Cancel) -> Result<Option<Closed>> {
        let running = self.processes()?;
        if running.is_empty() {
            return Ok(None);
        }
        let closed = close(&self.name, running, cancel).await?;
        // Another one that was started meanwhile was asked nothing.
        if self.processes()?.is_empty() {
            Ok(Some(closed))
        } else {
            closed.restart().await;
            Err(stays_open(&self.name))
        }
    }

    /// Returns once nothing of the program runs any more. Sleeps until then.
    #[cfg(windows)]
    pub async fn closed_by_user(&self) -> Result<()> {
        loop {
            let running = self.processes()?;
            if running.is_empty() {
                return Ok(());
            }
            if !running.iter().all(Process::can_be_awaited) {
                return Err(cannot_wait(&self.name));
            }
            for process in &running {
                wait(process).await?;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use odysync_backends::direct::catalog::Scope;

    fn npp(version: &str) -> (Catalog, InstalledApp) {
        let catalog = Catalog::embedded();
        let mut app = catalog
            .find("notepad-plus-plus")
            .unwrap()
            .example(Scope::Machine, "x64");
        app.display_version = Some(version.into());
        app.publisher = Some("Notepad++ Team".into());
        app.install_dir = Some(r"C:\Program Files\Notepad++".into());
        (catalog, app)
    }

    #[test]
    fn the_program_behind_an_update_is_found() {
        let (catalog, old) = npp("8.1");
        let (_, new) = npp("8.2");
        let found = |native| Program::find(&catalog, vec![old.clone(), new.clone()], native);
        let program = found("machine:notepad-plus-plus").unwrap();
        assert_eq!(program.name, "Notepad++");
        assert_eq!(program.app.display_version.as_deref(), Some("8.2"));
        for other in [
            "user:notepad-plus-plus",
            "machine:git",
            "Notepad++.Notepad++",
        ] {
            assert!(found(other).is_none(), "{other}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn only_its_own_files_are_the_program() {
        let (catalog, app) = npp("8.1");
        let program = Program::find(&catalog, vec![app], "machine:notepad-plus-plus").unwrap();
        let owns = program.owner();
        assert!(owns(&r"C:\Program Files\Notepad++\notepad++.exe".into()));
        assert!(!owns(&r"C:\Program Files\Notepad\notepad.exe".into()));
        assert!(!owns(&r"C:\Windows\explorer.exe".into()));
    }
}
