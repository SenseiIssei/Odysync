//! Drivers that Windows Update has but does not install on its own.
//!
//! They are a list of their own, apart from every scan: "update everything"
//! and automatic care never see them. One is installed only when a person
//! picks it by its id. The driver it replaces is saved first, which is part of
//! `session::install`, and afterwards the devices are asked what they run on.
//!
//! Firmware from Windows Update is in the list as well, only to be seen.
//!
//! Nothing here says that a driver is up to date: the list is what Windows
//! Update offers, no more.

use async_trait::async_trait;
use odysync_core::Said;
use odysync_core::backend::Backend;
use odysync_core::error::{Error, Result};
use odysync_core::model::{BackendKind, UpdateCandidate};
use serde::Serialize;

use crate::driver_backup::{Device, known, matching};
use crate::windows_drivers::to_candidate;
use crate::windows_update::driver::{self, Nature};
use crate::windows_update::session::{self, CRITERIA_DRIVER, SearchResult, WuaUpdate};

/// A device an optional driver is for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ForDevice {
    pub name: String,
    /// Plugged in right now.
    pub connected: bool,
    /// Of the driver it runs on.
    pub version: Option<String>,
    pub date: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OptionalDriver {
    /// Update and revision, as Windows numbers them. Not of this computer.
    pub id: String,
    pub name: String,
    pub provider: Option<String>,
    pub version: Option<String>,
    pub date: Option<String>,
    pub nature: Nature,
    pub devices: Vec<ForDevice>,
    /// Whether every device runs on a driver with a later date already.
    /// `None`: a date is missing.
    pub older: Option<bool>,
    pub installable: bool,
    /// Why not, or what happens on install.
    pub said: Said,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct OptionalDrivers {
    pub items: Vec<OptionalDriver>,
    /// What could not be found out.
    pub notes: Vec<Said>,
}

/// Ask Windows Update. Takes as long as any search for updates, but no longer
/// than [`session::ASKED_TIMEOUT`].
pub async fn list() -> Result<OptionalDrivers> {
    let found = session::search_on_request(CRITERIA_DRIVER).await?;
    if !found.updates.iter().any(is_listed) {
        return Ok(put_together(&found, Ok(&[])));
    }
    let devices = known().await.map_err(|e| e.to_string());
    let devices = devices.as_deref().map_err(String::as_str);
    Ok(put_together(&found, devices))
}

/// Everything that the usual list of drivers leaves out.
fn is_listed(update: &WuaUpdate) -> bool {
    update.is_optional() || update.nature() != Nature::Driver
}

fn put_together(
    found: &SearchResult,
    devices: std::result::Result<&[Device], &str>,
) -> OptionalDrivers {
    let mut notes = Vec::new();
    if !found.complete {
        notes.push(Said::new(
            "optionalDrivers.incomplete",
            "Windows Update did not answer completely, so something may be missing here.",
        ));
    }
    if let Err(detail) = devices {
        notes.push(
            Said::new(
                "optionalDrivers.devices",
                "Could not read the devices: {detail}",
            )
            .with("detail", detail),
        );
    }
    let mut items: Vec<OptionalDriver> = found
        .updates
        .iter()
        .filter(|u| is_listed(u))
        .map(|u| shown(u, devices.unwrap_or_default()))
        .collect();
    items.sort_by_cached_key(|i| i.name.to_lowercase());
    OptionalDrivers { items, notes }
}

fn shown(update: &WuaUpdate, all: &[Device]) -> OptionalDriver {
    let offer = update.driver.clone().unwrap_or_default();
    let devices = matching(all.to_vec(), &update.hardware_ids);
    let nature = match devices.iter().any(|d| d.firmware) {
        true => Nature::Firmware,
        false => update.nature(),
    };
    let (installable, said) = match nature {
        Nature::Firmware => (false, driver::is_firmware()),
        Nature::Unclear => (false, driver::is_unclear()),
        Nature::Driver if update.reboot_pending => (
            false,
            Said::new(
                "optionalDrivers.restart",
                "Installed. Restart the computer to finish.",
            ),
        ),
        Nature::Driver if devices.is_empty() => (
            false,
            Said::new(
                "optionalDrivers.noDevice",
                "The device for this driver was not found. Its current driver could not be \
                 saved, so Odysync does not install this one.",
            ),
        ),
        Nature::Driver => (
            true,
            Said::new(
                "optionalDrivers.ready",
                "Windows installs this driver only if you choose it. Odysync saves the current \
                 driver first.",
            ),
        ),
    };
    // Dates as `2021-03-04` sort like the days they stand for.
    let older = offer.date.as_ref().and_then(|new| {
        let own: Option<Vec<&String>> = devices.iter().map(|d| d.date.as_ref()).collect();
        let own = own.filter(|dates| !dates.is_empty())?;
        Some(own.into_iter().all(|date| date > new))
    });
    let mut for_devices: Vec<ForDevice> = Vec::new();
    for d in devices {
        let device = ForDevice {
            name: d.name,
            connected: d.connected,
            version: d.version,
            date: d.date,
        };
        if !for_devices.contains(&device) {
            for_devices.push(device);
        }
    }
    OptionalDriver {
        id: update.key(),
        name: update.title.clone(),
        provider: offer.provider,
        version: update.driver_version().map(str::to_string),
        date: offer.date,
        nature,
        devices: for_devices,
        older,
        installable,
        said,
    }
}

/// The source of exactly one optional driver. It is in no list of sources, so
/// only who has picked the driver can install it.
pub struct PickedDriver {
    update: WuaUpdate,
}

/// The driver `id` from [`list`], ready for the usual way to install.
pub async fn pick(id: &str) -> Result<(PickedDriver, UpdateCandidate)> {
    let found = session::search_on_request(CRITERIA_DRIVER).await?;
    picked(found, id)
}

fn picked(found: SearchResult, id: &str) -> Result<(PickedDriver, UpdateCandidate)> {
    let update = found
        .updates
        .into_iter()
        .find(|u| u.key() == id && is_listed(u) && !u.reboot_pending)
        .ok_or_else(|| {
            Error::Said(Said::new(
                "optionalDrivers.gone",
                "Windows Update no longer offers this driver. Look for optional drivers again.",
            ))
        })?;
    driver::may_install(&update)?;
    let candidate = to_candidate(&update);
    Ok((PickedDriver { update }, candidate))
}

#[async_trait]
impl Backend for PickedDriver {
    fn kind(&self) -> BackendKind {
        BackendKind::WindowsDrivers
    }

    fn display_name(&self) -> &str {
        "Windows Update (optional driver)"
    }

    async fn is_available(&self) -> bool {
        true
    }

    async fn scan(&self) -> Result<Vec<UpdateCandidate>> {
        Ok(vec![to_candidate(&self.update)])
    }

    async fn apply(&self, candidate: &UpdateCandidate) -> Result<()> {
        if candidate.id.native != self.update.key() {
            return Err(Error::Verification {
                package: candidate.id.to_string(),
                detail: "this is not the driver that was picked".into(),
            });
        }
        session::install_and_forget(CRITERIA_DRIVER, self.update.key()).await?;
        Ok(())
    }

    /// Windows no longer offering it is not enough: it can keep a driver it
    /// ranks higher. So the devices are asked as well.
    async fn installed_version(&self, candidate: &UpdateCandidate) -> Result<Option<String>> {
        let key = self.update.key();
        let after = session::search(CRITERIA_DRIVER).await?;
        if !session::landed(&after, &key)? {
            return Ok(None);
        }
        let waits_for_restart = after.updates.iter().any(|u| u.key() == key);
        if !waits_for_restart {
            let unread = |e: anyhow::Error| Error::parse("devices", e.to_string());
            let devices = matching(known().await.map_err(unread)?, &self.update.hardware_ids);
            if !in_use(&self.update, &devices) {
                return Err(Error::Said(Said::new(
                    "optionalDrivers.notUsed",
                    "Windows took the driver, but the device still runs on another one.",
                )));
            }
        }
        Ok(Some(candidate.available.raw().to_string()))
    }
}

/// Whether a device runs on what `update` brought. One that is not plugged in
/// gets its driver when it is, and cannot say anything before that.
fn in_use(update: &WuaUpdate, devices: &[Device]) -> bool {
    let date = update.driver.as_ref().and_then(|o| o.date.as_ref());
    let version = update.driver_version();
    if date.is_none() && version.is_none() {
        return true;
    }
    let runs_it = |d: &&Device| match (version, &d.version) {
        (Some(new), Some(own)) => new == own,
        _ => date.is_some() && d.date.as_ref() == date,
    };
    let mut here = devices.iter().filter(|d| d.connected).peekable();
    here.peek().is_none() || here.any(|d| runs_it(&d))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::windows_update::driver::tests::offered;

    const PORT: &str = r"usb\vid_1234&pid_0003";

    fn port() -> WuaUpdate {
        let mut update = offered("Example Inc. - Ports - 1.2.3.0", "OtherHardware", PORT);
        update.driver.as_mut().unwrap().date = Some("2021-03-04".into());
        update
    }

    fn device(version: &str, date: Option<&str>, connected: bool) -> Device {
        Device {
            instance_id: r"USB\VID_1234&PID_0003\SECRET123".into(),
            name: "Example USB Port".into(),
            connected,
            ids: vec![r"USB\VID_1234&PID_0003".into()],
            version: Some(version.into()),
            date: date.map(str::to_string),
            ..Device::default()
        }
    }

    fn found(updates: Vec<WuaUpdate>) -> SearchResult {
        SearchResult {
            updates,
            complete: true,
        }
    }

    #[test]
    fn an_optional_driver_is_shown_with_its_device() {
        let devices = [device("1.0", Some("2015-01-01"), false)];
        let list = put_together(&found(vec![port()]), Ok(&devices));
        let item = &list.items[0];
        assert!(item.installable && list.notes.is_empty());
        assert_eq!(item.version.as_deref(), Some("1.2.3.0"));
        assert_eq!((item.older, item.nature), (Some(false), Nature::Driver));
        assert_eq!(item.devices[0].name, "Example USB Port");
        let sent = serde_json::to_string(&list).unwrap();
        assert!(!sent.contains("SECRET123"), "{sent}");
    }

    #[test]
    fn an_older_driver_is_called_older_only_when_the_dates_say_so() {
        let older = |date| {
            let devices = [device("9.0", date, true)];
            put_together(&found(vec![port()]), Ok(&devices)).items[0].older
        };
        assert_eq!(older(Some("2025-01-01")), Some(true));
        assert_eq!(older(Some("2021-03-04")), Some(false));
        assert_eq!(older(None), None);
    }

    #[test]
    fn a_driver_that_windows_installs_itself_is_not_in_this_list() {
        let mut usual = port();
        usual.auto_select = true;
        assert!(
            put_together(&found(vec![usual.clone()]), Ok(&[]))
                .items
                .is_empty()
        );
        assert!(picked(found(vec![usual]), &port().key()).is_err());
    }

    /// Also when Windows would install it by itself, and when only the device
    /// gives it away.
    #[test]
    fn firmware_is_shown_and_never_installable() {
        let mut firmware = offered("Example - Firmware - 1.2.0.0", "Firmware", PORT);
        firmware.auto_select = true;
        let list = put_together(&found(vec![firmware.clone()]), Ok(&[]));
        assert_eq!(list.items[0].nature, Nature::Firmware);
        assert!(!list.items[0].installable);
        let refused = picked(found(vec![firmware.clone()]), &firmware.key());
        let refused = refused.err().unwrap();
        assert_eq!(refused.said().id, "optionalDrivers.firmware");

        let mut of_firmware = device("1.0", None, true);
        of_firmware.firmware = true;
        let list = put_together(&found(vec![port()]), Ok(&[of_firmware]));
        assert_eq!(list.items[0].nature, Nature::Firmware);
        assert!(!list.items[0].installable);
    }

    #[test]
    fn without_its_device_nothing_can_be_saved_and_nothing_is_installed() {
        let list = put_together(&found(vec![port()]), Err("pnputil"));
        assert_eq!(list.items[0].said.id, "optionalDrivers.noDevice");
        assert!(!list.items[0].installable);
        assert_eq!(list.notes[0].id, "optionalDrivers.devices");
    }

    #[test]
    fn the_device_has_the_last_word() {
        let on = |version, connected| device(version, Some("2015-01-01"), connected);
        assert!(in_use(&port(), &[on("1.2.3.0", true)]));
        assert!(!in_use(&port(), &[on("1.0", true)]));
        assert!(in_use(&port(), &[on("1.0", false)]), "not plugged in");
        assert!(!in_use(&port(), &[on("1.2.3.0", false), on("1.0", true)]));
        assert!(in_use(&port(), &[]));
    }

    /// The pair the rules see has to be an upgrade, or it could never go in.
    #[test]
    fn a_picked_driver_passes_the_rules_with_rights_only() {
        let (source, candidate) = picked(found(vec![port()]), &port().key()).unwrap();
        assert_eq!(source.kind(), candidate.id.backend);
        let mut policy = odysync_core::Policy::default();
        assert_eq!(
            policy.evaluate(&candidate),
            Some(odysync_core::SkipReason::RequiresElevation)
        );
        policy.elevated = true;
        assert_eq!(policy.evaluate(&candidate), None);
        assert!(!candidate.id.backend.in_unattended_care());
    }
}
