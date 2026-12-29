//! Apps in the package format of Windows, mostly from the Microsoft Store,
//! which the list of installed programs does not have.
//!
//! Only those of the signed-in user are listed and removed. What is a part of
//! Windows, or only serves other apps, is not in the list, and what is not in
//! the list cannot be removed.

use odysync_core::said::Said;
use serde::Serialize;

use crate::programs::Uninstalled;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WindowsApp {
    /// What to pick it by.
    pub key: String,
    pub name: String,
    pub publisher: Option<String>,
    pub version: String,
    /// Year, month, day.
    pub installed_on: Option<String>,
    /// The store has it, should it be missed.
    pub from_store: bool,
}

/// The apps, by name. Only reads, but blocks while it does.
pub fn list() -> Result<Vec<WindowsApp>, Said> {
    #[cfg(windows)]
    {
        windows_only::list()
    }
    #[cfg(not(windows))]
    Ok(Vec::new())
}

/// Remove one for the signed-in user. Windows does not ask, so the caller has
/// to. Blocks until it is done.
pub fn remove(key: &str) -> Uninstalled {
    #[cfg(windows)]
    {
        windows_only::remove(key).unwrap_or_else(Uninstalled::from)
    }
    #[cfg(not(windows))]
    {
        let _ = key;
        gone().into()
    }
}

fn gone() -> Said {
    Said::new(
        "app.gone",
        "This app is no longer in the list. Load it again.",
    )
}

/// Parts of Windows that look like apps. Without the first four nothing could
/// be installed again; the others serve Windows itself or games.
#[cfg_attr(not(windows), allow(dead_code))]
fn is_needed(name: &str) -> bool {
    const NEEDED: [&str; 11] = [
        "Microsoft.WindowsStore",
        "Microsoft.StorePurchaseApp",
        "Microsoft.DesktopAppInstaller",
        "Microsoft.Winget.Source",
        "Microsoft.SecHealthUI",
        "Microsoft.GamingServices",
        "Microsoft.XboxIdentityProvider",
        "Microsoft.WidgetsPlatformRuntime",
        "MicrosoftWindows.Client.WebExperience",
        "MicrosoftWindows.CrossDevice",
        "Microsoft.MicrosoftEdge.Stable",
    ];
    NEEDED
        .iter()
        .any(|needed| name.eq_ignore_ascii_case(needed))
}

#[cfg(windows)]
mod windows_only {
    use jiff::Timestamp;
    use odysync_core::said::Said;
    use windows::ApplicationModel::{Package, PackageSignatureKind};
    use windows::Management::Deployment::{PackageManager, PackageTypes};
    use windows::Win32::System::Com::CoIncrementMTAUsage;
    use windows::core::HSTRING;

    use super::{WindowsApp, gone, is_needed};
    use crate::programs::{Outcome, Uninstalled};

    /// The user this process runs as.
    const ME: &HSTRING = windows::core::h!("");

    /// Keep COM open from the first use until the program ends. Otherwise it
    /// closes with the last thread that had opened it for something else, and
    /// takes the objects in use here with it.
    fn manager() -> windows::core::Result<PackageManager> {
        static OPEN: std::sync::Once = std::sync::Once::new();
        OPEN.call_once(|| {
            // SAFETY: no conditions. Without it the next call says so.
            let _ = unsafe { CoIncrementMTAUsage() };
        });
        PackageManager::new()
    }

    fn failed(e: &windows::core::Error) -> Said {
        Said::new("app.unreadable", "Windows did not list the apps: {detail}")
            .with("detail", e.message())
    }

    fn may_ask() -> Result<(), Said> {
        if crate::session::is_of_signed_in_user() {
            return Ok(());
        }
        Err(Said::new(
            "session.otherUser",
            "Odysync runs as a different user than the one who is signed in, so this is not \
             changed.",
        ))
    }

    pub(super) fn list() -> Result<Vec<WindowsApp>, Said> {
        may_ask()?;
        list_for_me()
    }

    pub(super) fn list_for_me() -> Result<Vec<WindowsApp>, Said> {
        let mut apps = manager()
            .and_then(|manager| installed(&manager))
            .map_err(|e| failed(&e))?;
        apps.sort_by_cached_key(|app| app.name.to_lowercase());
        Ok(apps)
    }

    fn installed(manager: &PackageManager) -> windows::core::Result<Vec<WindowsApp>> {
        let packages =
            manager.FindPackagesByUserSecurityIdWithPackageTypes(ME, PackageTypes::Main)?;
        // One that cannot be described is not offered either.
        Ok(packages
            .into_iter()
            .filter_map(|package| describe(&package).ok().flatten())
            .collect())
    }

    /// `None` for what is not an app of the user's own.
    fn describe(package: &Package) -> windows::core::Result<Option<WindowsApp>> {
        let id = package.Id()?;
        let kind = package.SignatureKind()?;
        let is_own = [
            PackageSignatureKind::Store,
            PackageSignatureKind::Developer,
            PackageSignatureKind::Enterprise,
        ]
        .contains(&kind);
        if !is_own || package.IsFramework()? || is_needed(&id.Name()?.to_string_lossy()) {
            return Ok(None);
        }
        // Belongs to a program that is installed the usual way and is removed
        // with it. An old Windows does not know such packages.
        let is_part = |path: windows::core::Result<HSTRING>| path.is_ok_and(|p| !p.is_empty());
        if is_part(package.UserExternalPath()) || is_part(package.MachineExternalPath()) {
            return Ok(None);
        }
        // Codecs, runtimes and the parts of games have no tile to start.
        if package.GetAppListEntries()?.Size()? == 0 {
            return Ok(None);
        }
        let name = package.DisplayName()?.to_string_lossy();
        if name.trim().is_empty() {
            return Ok(None);
        }
        let version = id.Version()?;
        Ok(Some(WindowsApp {
            key: id.FullName()?.to_string_lossy(),
            name,
            publisher: package
                .PublisherDisplayName()
                .ok()
                .map(|publisher| publisher.to_string_lossy())
                .filter(|publisher| !publisher.trim().is_empty()),
            version: format!(
                "{}.{}.{}.{}",
                version.Major, version.Minor, version.Build, version.Revision
            ),
            installed_on: package
                .InstalledDate()
                .ok()
                .and_then(|at| day(at.universal_time)),
            from_store: kind == PackageSignatureKind::Store,
        }))
    }

    /// The day of a time in 100 ns since 1601.
    pub(super) fn day(since_1601: i64) -> Option<String> {
        const TO_1970: i64 = 11_644_473_600;
        let at = Timestamp::from_second(since_1601 / 10_000_000 - TO_1970).ok()?;
        let text = at.to_string();
        text.get(..10).map(str::to_string)
    }

    pub(super) fn remove(key: &str) -> Result<Uninstalled, Said> {
        may_ask()?;
        remove_for_me(key)
    }

    /// For the user this process runs as.
    pub(super) fn remove_for_me(key: &str) -> Result<Uninstalled, Said> {
        let manager = manager().map_err(|e| failed(&e))?;
        let is_there = || {
            let apps = installed(&manager).map_err(|e| failed(&e))?;
            Ok(apps.iter().any(|app| app.key == key))
        };
        // Only what the list offers.
        if !is_there()? {
            return Err(gone());
        }
        // Without further options only for this user.
        manager
            .RemovePackageAsync(&HSTRING::from(key))
            .and_then(|removal| removal.join())
            .map_err(|e| {
                Said::new("app.notRemoved", "Windows did not remove the app: {detail}")
                    .with("detail", e.message())
            })?;
        Ok(if is_there()? {
            Outcome::StillThere
        } else {
            Outcome::Gone
        }
        .into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The window reads these names.
    #[test]
    fn the_window_gets_the_fields_it_expects() {
        let app = WindowsApp {
            key: "A_1".into(),
            name: "A".into(),
            publisher: None,
            version: "1.0.0.0".into(),
            installed_on: Some("2026-12-24".into()),
            from_store: true,
        };
        assert_eq!(
            serde_json::to_value(app).unwrap(),
            serde_json::json!({
                "key": "A_1", "name": "A", "publisher": null, "version": "1.0.0.0",
                "installed_on": "2026-12-24", "from_store": true,
            })
        );
    }

    #[test]
    fn what_windows_needs_is_not_an_app() {
        assert!(is_needed("microsoft.windowsstore"));
        assert!(is_needed("Microsoft.DesktopAppInstaller"));
        assert!(!is_needed("Microsoft.WindowsCalculator"));
        assert!(!is_needed("Microsoft.WindowsStore.Something"));
    }

    /// Reads this computer, removes nothing.
    #[cfg(windows)]
    #[test]
    fn the_real_list_has_no_parts_of_windows() {
        // A service, as in CI, has nobody signed in.
        if !crate::session::is_of_signed_in_user() {
            return;
        }
        let apps = list().unwrap();
        for app in &apps {
            let name = app.key.split('_').next().unwrap_or_default();
            assert!(!is_needed(name), "{app:?}");
            assert!(!name.starts_with("MicrosoftWindows.Client."), "{app:?}");
            assert!(!app.name.starts_with("ms-resource:"), "{app:?}");
        }
        // Not on the list, so not removed.
        let why = remove("Microsoft.WindowsStore_1.0.0.0_x64__8wekyb3d8bbwe").detail;
        assert_eq!(why.unwrap().id, "app.gone");
    }

    /// `.github/scripts/windows-app-test.ps1` installs the app, and compares
    /// every other package before and after.
    #[cfg(windows)]
    #[test]
    #[ignore = "removes an app; CI only"]
    fn a_real_app_is_removed() {
        assert!(
            std::env::var_os("GITHUB_ACTIONS").is_some(),
            "this test changes the machine and only runs in CI"
        );
        let signed_in = crate::session::is_of_signed_in_user();
        println!("the user is signed in: {signed_in}");
        let apps = windows_only::list_for_me().unwrap();
        let app = apps.iter().find(|a| a.name == "Odysync Test App");
        let app = app.unwrap_or_else(|| panic!("not in the list: {apps:#?}"));
        assert_eq!(app.publisher.as_deref(), Some("Odysync Test Maker"));
        assert_eq!(app.version, "1.2.3.0");
        assert!(app.installed_on.is_some() && !app.from_store);
        // Nobody is signed in where a service does this, and then only the
        // part behind that question can be tried.
        let result = if signed_in {
            remove(&app.key)
        } else {
            assert_eq!(remove(&app.key).detail.unwrap().id, "session.otherUser");
            windows_only::remove_for_me(&app.key).unwrap()
        };
        assert_eq!(result, crate::programs::Outcome::Gone.into());
        let left = windows_only::list_for_me().unwrap();
        let others: Vec<_> = apps.iter().filter(|a| a.key != app.key).collect();
        assert_eq!(left.iter().collect::<Vec<_>>(), others);
        let again = windows_only::remove_for_me(&app.key).unwrap_err();
        assert_eq!(again.id, "app.gone");
    }

    #[cfg(windows)]
    #[test]
    fn a_time_of_windows_becomes_a_day() {
        assert_eq!(
            windows_only::day(116_444_736_000_000_000).as_deref(),
            Some("1970-01-01")
        );
    }
}
