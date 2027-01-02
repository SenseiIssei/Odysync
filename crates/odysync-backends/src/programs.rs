//! The installed programs, and removing one with its own uninstaller.
//!
//! Odysync removes nothing itself. It starts what the publisher left for that,
//! visibly and with all its questions, waits for it, and looks whether the
//! entry is gone. The window sends a key and never a command: what is started
//! is read from the registry at that moment.

pub mod leftovers;
mod updater;
#[cfg(windows)]
mod windows;

use odysync_core::said::Said;
use serde::Serialize;

pub use updater::Updater;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InstalledDetails {
    /// Names the entry, nothing more. See [`uninstall_program`].
    pub key: String,
    pub name: String,
    pub version: Option<String>,
    /// The package Odysync keeps up to date itself, by the id it has in the
    /// list of packages. `None` when the catalog does not know the program.
    pub package: Option<String>,
    /// What updates it without Odysync, as far as that can be seen.
    pub updater: Option<Updater>,
    /// The publisher's page, from the program's own entry.
    pub page: Option<String>,
    pub publisher: Option<String>,
    /// As the program itself gave it.
    pub size_bytes: Option<u64>,
    /// `YYYY-MM-DD`.
    pub installed_on: Option<String>,
    /// Its uninstaller is there and can be started from here.
    pub can_uninstall: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Gone,
    /// The uninstaller has ended, and the program is still in the list.
    StillThere,
    /// The user said no, to Windows or to the Windows Installer.
    Cancelled,
    /// The uninstaller was not started.
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Uninstalled {
    pub outcome: Outcome,
    /// Why it was not started. Only with [`Outcome::Failed`].
    pub detail: Option<Said>,
}

impl From<Outcome> for Uninstalled {
    fn from(outcome: Outcome) -> Self {
        Self {
            outcome,
            detail: None,
        }
    }
}

impl From<Said> for Uninstalled {
    fn from(why: Said) -> Self {
        Self {
            outcome: Outcome::Failed,
            detail: Some(why),
        }
    }
}

fn no_uninstaller() -> Said {
    Said::new(
        "uninstall.noUninstaller",
        "This program does not say clearly how it is removed. Use the settings of Windows.",
    )
}

/// The programs Windows lists, without its own parts and without updates.
/// Only reads, but blocks while it does.
pub fn installed_details() -> Vec<InstalledDetails> {
    #[cfg(windows)]
    {
        windows::here().list()
    }
    #[cfg(not(windows))]
    Vec::new()
}

/// The address of the publisher's page for the program with this key: http or
/// https, and nothing in it that means something in a command line.
pub fn page_of(key: &str) -> Option<String> {
    #[cfg(windows)]
    {
        windows::here().page(key)
    }
    #[cfg(not(windows))]
    {
        let _ = key;
        None
    }
}

/// Start the uninstaller of the program with this key and wait until it is
/// done, which is as long as the user takes to answer it.
pub fn uninstall_program(key: &str) -> Uninstalled {
    #[cfg(windows)]
    {
        windows::here().uninstall(key)
    }
    #[cfg(not(windows))]
    {
        let _ = key;
        no_uninstaller().into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The window reads these names.
    #[test]
    fn the_window_gets_the_fields_it_expects() {
        let program = InstalledDetails {
            key: r"user\App".into(),
            name: "App".into(),
            version: Some("1.2".into()),
            package: Some("direct:user:app".into()),
            updater: Some(Updater::BattleNet),
            page: Some("https://example.org".into()),
            publisher: None,
            size_bytes: Some(2048),
            installed_on: Some("2026-12-24".into()),
            can_uninstall: true,
        };
        assert_eq!(
            serde_json::to_value(program).unwrap(),
            serde_json::json!({
                "key": r"user\App",
                "name": "App",
                "version": "1.2",
                "package": "direct:user:app",
                "updater": "battle_net",
                "page": "https://example.org",
                "publisher": null,
                "size_bytes": 2048,
                "installed_on": "2026-12-24",
                "can_uninstall": true,
            })
        );
        for (outcome, name) in [
            (Outcome::Gone, "gone"),
            (Outcome::StillThere, "still_there"),
            (Outcome::Cancelled, "cancelled"),
        ] {
            assert_eq!(
                serde_json::to_value(Uninstalled::from(outcome)).unwrap(),
                serde_json::json!({ "outcome": name, "detail": null })
            );
        }
        let failed = serde_json::to_value(Uninstalled::from(no_uninstaller())).unwrap();
        assert_eq!(failed["outcome"], "failed");
        assert_eq!(failed["detail"]["id"], "uninstall.noUninstaller");
    }
}
