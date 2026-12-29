//! Taking an update back.
//!
//! Only for programs somebody installed for themselves, whose whole folder and
//! entry in the list of programs can be put back as they were, and only for
//! those where that was tried with a real update, see [`TRIED`]. For all
//! others Odysync says so before the update.
//!
//! What goes back is the program and not its data. No administrator rights are
//! needed, and with them it is refused: the user's folders can be changed by
//! every program of the user.

use std::path::{Path, PathBuf};

use async_trait::async_trait;
use odysync_backends::direct::catalog::{Catalog, InstalledApp, Scope, Technology};
use odysync_backends::direct::{inventory, parse_native_id};
use odysync_core::kept_versions::{
    KeepsVersions, KeptVersion, KeptVersions, LIMIT_BYTES, NotPutBack, is_program_folder, measure,
};
use odysync_core::model::{ApplyOutcome, BackendKind, PackageId, UpdateCandidate};
use odysync_core::{Error, Result, Said, Version};

use crate::open_programs::Program;

#[cfg(windows)]
mod registry;

/// The programs `.github/scripts/undo-test.ps1` updated and took back. They
/// keep the user's data outside of their own folder; Telegram, for one, does
/// not. And the version before has to read what the newer one has written.
/// Joplin, Signal, Trezor Suite and Modrinth change their data with some
/// updates; their older versions then do not start or delete them.
///
/// HeidiSQL keeps single settings in the registry, read by name, and Podman
/// Desktop one `settings.json` in which unknown keys stay.
pub const TRIED: &[&str] = &["dbeaver", "greenshot", "heidisql", "podman-desktop"];

/// Programs the same script tries, and nobody is offered yet. One moves up to
/// [`TRIED`] once that was seen to work. What speaks for them:
///
/// - `gimp`: an unknown setting is kept and a damaged file is replaced by the
///   defaults after a backup; every new series has a settings folder of its own.
/// - `vscode`: Microsoft keeps its data readable for the version before and
///   tests going back.
pub const CANDIDATES: &[&str] = &["gimp", "vscode"];

fn said(id: &str, en: &str, name: &str) -> Said {
    Said::new(id, en).with("name", name)
}

fn changed(name: &str) -> Error {
    let en = "{name} has changed since the update, so it cannot be taken back.";
    Error::Said(said("undo.changed", en, name))
}

fn failed(name: &str, detail: impl ToString) -> Error {
    let en = "{name} could not be taken back: {detail}";
    Error::Said(said("undo.failed", en, name).with("detail", detail.to_string()))
}

fn too_big(name: &str) -> Said {
    let en = "{name} is too big to keep its old version.";
    said("undo.tooBig", en, name)
}

fn with_rights() -> Said {
    let en = "With administrator rights Odysync does not take updates back. Start it normally.";
    Said::new("undo.withRights", en)
}

/// The old versions of this user.
#[derive(Debug, Clone)]
pub struct Undo {
    kept: KeptVersions,
    local: PathBuf,
    candidates: bool,
}

impl Undo {
    /// `None` where there is no home directory.
    pub fn here() -> Option<Self> {
        Some(Self {
            kept: KeptVersions::at(KeptVersions::default_place()?),
            local: odysync_core::kept_versions::local_data()?,
            candidates: false,
        })
    }

    /// With the [`CANDIDATES`] as well. Only for their test.
    #[must_use]
    pub fn with_candidates(mut self) -> Self {
        self.candidates = true;
        self
    }

    pub fn kept(&self) -> &KeptVersions {
        &self.kept
    }

    /// Why an update of each of these could not be taken back afterwards.
    pub async fn outlook(
        &self,
        candidates: Vec<UpdateCandidate>,
    ) -> Vec<(PackageId, Option<Said>)> {
        let this = self.clone();
        let look = move || {
            let catalog = Catalog::embedded();
            let mut installed = None;
            let why = |c: &UpdateCandidate| {
                if let Some(why) = this.never(c) {
                    return Some(why);
                }
                // Read once, and only if somebody needs it.
                let installed = installed.get_or_insert_with(inventory::installed_apps);
                let program = Program::find(&catalog, installed.clone(), &c.id.native);
                match program {
                    Some(program) => this.obstacle(&c.name, &program.app),
                    None => Some(not_tried(&c.name)),
                }
            };
            let mut why = why;
            candidates
                .iter()
                .map(|c| (c.id.clone(), why(c)))
                .collect::<Vec<_>>()
        };
        tokio::task::spawn_blocking(look).await.unwrap_or_default()
    }

    /// What about this install stands in the way.
    fn obstacle(&self, name: &str, app: &InstalledApp) -> Option<Said> {
        if !matches!(app.technology, Technology::Inno | Technology::Other) {
            return Some(not_tried(name));
        }
        let place = app
            .install_dir
            .as_deref()
            .filter(|dir| is_program_folder(dir, &self.local));
        let en = "{name} is not in a folder Odysync can put back safely.";
        let wrong_place = || said("undo.place", en, name);
        let Some(place) = place else {
            return Some(wrong_place());
        };
        match measure(place, LIMIT_BYTES) {
            Ok((_, bytes)) if self.kept.has_room_for(bytes) => None,
            Ok(_) => {
                let en = "Less than 10 GB are free, so no old version is kept.";
                Some(Said::new("undo.noSpace", en))
            }
            Err(e) if e.kind() == std::io::ErrorKind::FileTooLarge => Some(too_big(name)),
            Err(_) => Some(wrong_place()),
        }
    }

    /// Keep what is installed of `candidate`, if it can be put back.
    fn keep(&self, candidate: &UpdateCandidate) -> Result<bool> {
        if self.never(candidate).is_some() {
            return Ok(false);
        }
        let native = &candidate.id.native;
        let found = Program::find(&Catalog::embedded(), inventory::installed_apps(), native);
        let Some(program) = found else {
            return Ok(false);
        };
        // It will not be updated then.
        #[cfg(windows)]
        if program.is_running()? {
            return Ok(false);
        }
        let app = &program.app;
        if let Some(why) = self.obstacle(&candidate.name, app) {
            tracing::info!(package = %candidate.id, %why, "the old version is not kept");
            return Ok(false);
        }
        let Some(place) = app.install_dir.clone() else {
            return Ok(false);
        };
        let version = KeptVersion::new(
            &candidate.id,
            &candidate.name,
            app.display_version.as_deref().unwrap_or_default(),
            place,
            read_entry(app)?,
        );
        let version = self.kept.keep(version)?;
        tracing::info!(package = %candidate.id, bytes = version.bytes, "the old version is kept");
        Ok(true)
    }

    /// Why `version` cannot be put back right now. Changes nothing.
    pub fn check(&self, version: &KeptVersion) -> Result<()> {
        self.ready(version, &inventory::installed_apps()).map(drop)
    }

    /// The same for all that are kept.
    pub fn list(&self) -> Vec<(KeptVersion, Option<Said>)> {
        let kept = self.kept.list();
        if kept.is_empty() {
            return Vec::new();
        }
        let installed = inventory::installed_apps();
        kept.into_iter()
            .map(|v| {
                let why = self.ready(&v, &installed).err().map(|e| e.said());
                (v, why)
            })
            .collect()
    }

    fn ready(&self, version: &KeptVersion, installed: &[InstalledApp]) -> Result<Program> {
        if odysync_core::platform::has_rights_the_user_lacks() {
            return Err(Error::Said(with_rights()));
        }
        let name = &version.name;
        let native = version.id.strip_prefix("direct:");
        // It may have been kept before this was known.
        let entry = native.and_then(parse_native_id).map(|(_, entry, _)| entry);
        if let Some(why) = entry.and_then(|entry| self.not_offered(entry, name)) {
            return Err(Error::Said(why));
        }
        let program = native
            .and_then(|n| Program::find(&Catalog::embedded(), installed.to_vec(), n))
            .ok_or_else(|| changed(name))?;
        let same_place = program.app.install_dir.as_deref().is_some_and(|dir| {
            same_folder(dir, &version.place) && is_program_folder(dir, &self.local)
        });
        let now = Version::parse(program.app.display_version.as_deref().unwrap_or_default());
        let same_version =
            Version::parse(&version.to).compare(&now) == Some(std::cmp::Ordering::Equal);
        if same_place && same_version {
            Ok(program)
        } else {
            Err(changed(name))
        }
    }

    /// Take the update of `id` back. The caller holds the
    /// [`ApplyLock`](odysync_core::ApplyLock).
    pub fn take_back(&self, id: &str) -> Result<KeptVersion> {
        let en = "The old version is no longer kept.";
        let gone = || Error::Said(Said::new("undo.nothingKept", en));
        let version = self.kept.find(id).ok_or_else(gone)?;
        let name = &version.name;
        let program = self.ready(&version, &inventory::installed_apps())?;
        let en = "{name} is in use. Close it and try again.";
        let in_use = || Error::Said(said("undo.inUse", en, name));
        #[cfg(windows)]
        if program.is_running()? {
            return Err(in_use());
        }
        if !version.is_whole() {
            let en = "The kept version of {name} is damaged. Nothing was changed.";
            return Err(Error::Said(said("undo.damaged", en, name)));
        }

        // The entry first: if it all ends here, the worst is that the update
        // is offered again.
        let now = read_entry(&program.app)?;
        if now.key != version.entry.key {
            return Err(changed(name));
        }
        let written = write_entry(&version.entry).map_err(|e| failed(name, e));
        let put_back = written.and_then(|()| {
            let entry = id.strip_prefix("direct:").and_then(parse_native_id);
            let own = entry.map_or(&[][..], |(_, entry, _)| own_folders(entry));
            self.kept.put_back(&version, own).map_err(|e| match e {
                NotPutBack::InUse(_) => in_use(),
                NotPutBack::Failed(e) => failed(name, e),
            })
        });
        if let Err(e) = put_back {
            if let Err(e) = write_entry(&now) {
                tracing::error!(error = %e, id, "the entry of a program is not as it was");
            }
            return Err(e);
        }
        tracing::info!(id, version = %version.from, "an update was taken back");
        Ok(version)
    }

    /// What can be said without looking at the computer.
    fn never(&self, candidate: &UpdateCandidate) -> Option<Said> {
        let name = &candidate.name;
        if candidate.id.backend != BackendKind::Direct {
            return Some(not_tried(name));
        }
        let Some((scope, entry, _)) = parse_native_id(&candidate.id.native) else {
            return Some(not_tried(name));
        };
        if scope == Scope::Machine {
            let en = "{name} is installed for all users. Such updates cannot be taken back yet.";
            return Some(said("undo.everyUser", en, name));
        }
        self.not_offered(entry, name)
            .or_else(|| odysync_core::platform::has_rights_the_user_lacks().then(with_rights))
    }

    /// Why this program is none of those that can be taken back.
    fn not_offered(&self, entry: &str, name: &str) -> Option<Said> {
        let known = TRIED.contains(&entry) || (self.candidates && CANDIDATES.contains(&entry));
        (!cfg!(windows) || !known).then(|| not_tried(name))
    }
}

/// Folders in which the program writes for the version that runs. DBeaver keeps
/// the state of its plugins in there, numbered, and the highest number counts:
/// that of the newer version would name plugins the older one does not have.
fn own_folders(entry: &str) -> &'static [&'static str] {
    match entry {
        "dbeaver" => &["configuration"],
        _ => &[],
    }
}

fn not_tried(name: &str) -> Said {
    let en = "Taking updates of {name} back has not been tried, so Odysync does not offer it.";
    said("undo.notTried", en, name)
}

fn same_folder(a: &Path, b: &Path) -> bool {
    let lower = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    // Components, so that a separator at the end does not matter.
    lower(a).components().eq(lower(b).components())
}

#[cfg(windows)]
use registry::{read_entry, write_entry};

#[cfg(not(windows))]
use odysync_core::kept_versions::Entry;

#[cfg(not(windows))]
fn read_entry(_: &InstalledApp) -> Result<Entry> {
    Ok(Entry::default())
}

#[cfg(not(windows))]
fn write_entry(_: &Entry) -> std::io::Result<()> {
    Ok(())
}

#[async_trait]
impl KeepsVersions for Undo {
    async fn before(&self, candidate: &UpdateCandidate) {
        let (this, candidate) = (self.clone(), candidate.clone());
        let kept = tokio::task::spawn_blocking(move || this.keep(&candidate)).await;
        if let Ok(Err(e)) = kept {
            tracing::warn!(error = %e, "the old version could not be kept");
        }
    }

    async fn after(&self, candidate: &UpdateCandidate, outcome: &ApplyOutcome) {
        if self.never(candidate).is_some() {
            return;
        }
        let (this, id) = (self.clone(), candidate.id.to_string());
        let to = match outcome {
            ApplyOutcome::Updated { to, .. } => Some(to.clone()),
            _ => None,
        };
        let settled = tokio::task::spawn_blocking(move || match to {
            Some(to) => this.kept.finish(&id, &to),
            None => {
                this.kept.abandon(&id);
                Ok(())
            }
        });
        if let Ok(Err(e)) = settled.await {
            tracing::warn!(error = %e, "the old version could not be kept");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(backend: BackendKind, native: &str) -> UpdateCandidate {
        UpdateCandidate {
            id: PackageId::new(backend, native),
            name: "App".into(),
            installed: Version::parse("1"),
            available: Version::parse("2"),
            size_bytes: None,
            expected_sha256: None,
        }
    }

    fn undo_in(dir: &Path) -> Undo {
        Undo {
            kept: KeptVersions::at(dir.join("kept")),
            local: dir.join("Local"),
            candidates: false,
        }
    }

    #[test]
    fn what_was_not_tried_is_said_before_the_update() {
        let undo = undo_in(Path::new("nowhere"));
        let why = |backend, native: &str| undo.never(&candidate(backend, native)).map(|w| w.id);
        let direct = |native: &str| why(BackendKind::Direct, native);
        assert_eq!(direct("machine:dbeaver").as_deref(), Some("undo.everyUser"));
        assert_eq!(direct("user:joplin").as_deref(), Some("undo.notTried"));
        assert_eq!(
            direct("user:telegram-desktop").as_deref(),
            Some("undo.notTried")
        );
        assert_eq!(direct("dbeaver").as_deref(), Some("undo.notTried"));
        let winget = why(BackendKind::Winget, "Joplin.Joplin");
        assert_eq!(winget.as_deref(), Some("undo.notTried"));
        if cfg!(windows) && !odysync_core::platform::has_rights_the_user_lacks() {
            assert_eq!(direct("user:dbeaver"), None);
        }
    }

    #[test]
    fn a_candidate_is_offered_to_nobody_but_its_test() {
        let undo = undo_in(Path::new("nowhere"));
        for id in CANDIDATES {
            assert!(!TRIED.contains(id), "{id}");
            let candidate = candidate(BackendKind::Direct, &format!("user:{id}"));
            let why = |undo: &Undo| undo.never(&candidate).map(|w| w.id);
            assert_eq!(why(&undo).as_deref(), Some("undo.notTried"), "{id}");
            if cfg!(windows) && !odysync_core::platform::has_rights_the_user_lacks() {
                assert_eq!(why(&undo.clone().with_candidates()), None, "{id}");
            }
        }
    }

    /// Kept by a version of Odysync that still offered it.
    #[test]
    fn what_is_kept_of_a_program_no_longer_offered_is_not_put_back() {
        if odysync_core::platform::has_rights_the_user_lacks() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let id = PackageId::new(BackendKind::Direct, "user:joplin");
        let entry = odysync_core::kept_versions::Entry::default();
        let kept = KeptVersion::new(&id, "Joplin", "1", dir.path().join("Joplin"), entry);
        let why = undo_in(dir.path()).ready(&kept, &[]).unwrap_err();
        assert_eq!(why.said().id, "undo.notTried");
    }

    /// The kind of installer decides whether its folder is all there is.
    #[test]
    fn every_program_that_was_tried_is_one_that_can_be() {
        let catalog = Catalog::embedded();
        for id in TRIED.iter().chain(CANDIDATES) {
            let app = catalog.find(id).expect(id).example(Scope::User, "x64");
            assert!(
                matches!(app.technology, Technology::Inno | Technology::Other),
                "{id}"
            );
        }
    }

    #[test]
    fn an_install_in_an_unusual_place_is_not_touched() {
        let dir = tempfile::tempdir().unwrap();
        let local = dir.path().join("Local");
        let undo = undo_in(dir.path());
        let mut app = Catalog::embedded()
            .find("dbeaver")
            .unwrap()
            .example(Scope::User, "x64");
        let mut why = |place: Option<PathBuf>, technology| {
            app.install_dir = place;
            app.technology = technology;
            undo.obstacle("App", &app).map(|w| w.id)
        };
        let fine = local.join("Programs").join("App");
        std::fs::create_dir_all(&fine).unwrap();
        std::fs::write(fine.join("App.exe"), "x").unwrap();
        let place = Some("undo.place");
        assert_eq!(why(None, Technology::Other).as_deref(), place);
        assert_eq!(why(Some(local), Technology::Other).as_deref(), place);
        let msi = why(Some(fine.clone()), Technology::Msi);
        assert_eq!(msi.as_deref(), Some("undo.notTried"));
        // Nothing or a full drive, depending on the computer.
        assert_ne!(why(Some(fine), Technology::Other).as_deref(), place);
    }

    #[test]
    fn a_separator_at_the_end_is_no_other_folder() {
        assert!(same_folder(Path::new("/a/B/"), Path::new("/a/b")));
        assert!(!same_folder(Path::new("/a/b"), Path::new("/a/b/c")));
    }
}
