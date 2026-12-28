//! What Windows Update says about a driver, and whether Odysync may install it.
//!
//! Firmware comes from Windows Update in the form of a driver. A flash that
//! goes wrong costs the device, so Odysync shows firmware and leaves it at
//! that. Nothing Windows Update says marks firmware for certain: its
//! `DriverClass` is not documented and uses names of its own (a driver for a
//! serial port came as `OtherHardware`). So everything that can give firmware
//! away counts, and what stays unclear is treated like firmware.

use odysync_core::Said;
use odysync_core::error::{Error, Result};

use super::session::WuaUpdate;

/// The setup class of firmware, as `c_firmware.inf` of Windows has it.
pub const FIRMWARE_CLASS: &str = "{f2e7dd72-6468-4e36-b6f1-6488f42c1b52}";

/// The part of an update that only drivers have.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Offer {
    /// `DriverClass`, of every entry if the update has several.
    pub classes: Vec<String>,
    /// `2021-03-04`
    pub date: Option<String>,
    pub provider: Option<String>,
    pub model: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Nature {
    Driver,
    Firmware,
    /// Nothing says which of the two.
    Unclear,
}

/// Class and version from a title such as `Example Inc. - Ports - 1.2.3.0`.
fn title_parts(title: &str) -> Option<(&str, &str)> {
    let (rest, version) = title.rsplit_once(" - ")?;
    let (_, class) = rest.rsplit_once(" - ")?;
    let (class, version) = (class.trim(), version.trim());
    let numbers = version.contains('.')
        && version
            .split('.')
            .all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    (numbers && !class.is_empty()).then_some((class, version))
}

fn names_firmware(text: &str) -> bool {
    let text = text.to_lowercase();
    let mut words = text.split(|c: char| !c.is_alphanumeric());
    text.contains("firmware") || words.any(|w| matches!(w, "bios" | "uefi" | "fw"))
}

impl WuaUpdate {
    pub fn nature(&self) -> Nature {
        let offer = self.driver.clone().unwrap_or_default();
        let texts = offer.classes.iter().chain(&offer.model);
        let of_uefi = |id: &String| id.to_ascii_lowercase().starts_with(r"uefi\");
        if names_firmware(&self.title)
            || texts.into_iter().any(|t| names_firmware(t))
            || self.hardware_ids.iter().any(of_uefi)
        {
            return Nature::Firmware;
        }
        let says_nothing = |c: &String| c.is_empty() || c.eq_ignore_ascii_case("OtherHardware");
        let by_class = !offer.classes.is_empty() && !offer.classes.iter().any(says_nothing);
        let named = by_class || title_parts(&self.title).is_some();
        match named && !self.hardware_ids.is_empty() {
            true => Nature::Driver,
            false => Nature::Unclear,
        }
    }

    /// Whether Windows waits until somebody picks this driver.
    ///
    /// Two flags say so, and one is not enough: a driver that Windows lists
    /// under its optional updates came without `BrowseOnly`.
    pub fn is_optional(&self) -> bool {
        self.browse_only || !self.auto_select
    }

    /// The version, where the title has it. Windows has no field for it.
    pub fn driver_version(&self) -> Option<&str> {
        title_parts(&self.title).map(|(_, version)| version)
    }
}

/// Refuse what is firmware or could be.
pub fn may_install(update: &WuaUpdate) -> Result<()> {
    match update.nature() {
        Nature::Driver => Ok(()),
        Nature::Firmware => Err(Error::Said(is_firmware())),
        Nature::Unclear => Err(Error::Said(is_unclear())),
    }
}

pub fn is_firmware() -> Said {
    Said::new(
        "optionalDrivers.firmware",
        "This is firmware. Odysync shows it but does not install it. You find it in the \
         settings of Windows Update.",
    )
}

pub fn is_unclear() -> Said {
    Said::new(
        "optionalDrivers.unclear",
        "Windows does not say whether this is firmware, so Odysync does not install it. You \
         find it in the settings of Windows Update.",
    )
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use odysync_core::windows_update::UpdateClass;

    pub fn offered(title: &str, class: &str, hardware_id: &str) -> WuaUpdate {
        WuaUpdate {
            id: "22cb1a63-4de1-4b7f-9c1e-000000000001".into(),
            revision: 3,
            title: title.into(),
            category_ids: Vec::new(),
            kb_ids: Vec::new(),
            is_downloaded: false,
            eula_accepted: false,
            size_bytes: None,
            reboot_pending: false,
            browse_only: false,
            auto_select: false,
            is_driver: true,
            hardware_ids: vec![hardware_id.into()],
            driver: Some(Offer {
                classes: vec![class.into()],
                ..Offer::default()
            }),
            class: UpdateClass::Driver,
        }
    }

    const PORT: &str = r"usb\vid_1234&pid_0003";

    #[test]
    fn a_driver_is_told_from_firmware() {
        let nature = |title, class, id| offered(title, class, id).nature();
        let port = "Example Inc. - Ports - 1.2.3.0";
        assert_eq!(nature(port, "OtherHardware", PORT), Nature::Driver);
        let new_title = "Example Corp. Driver Update (6.0.1.1)";
        assert_eq!(nature(new_title, "Sound", PORT), Nature::Driver);

        for (title, class, id) in [
            ("Example - Firmware - 1.67.0.0", "OtherHardware", PORT),
            ("Example Driver Update (1.67)", "Firmware", PORT),
            ("Example - System - 1.67.0.0", "Video", r"UEFI\RES_{a0b1}"),
            ("Example BIOS Update", "Video", PORT),
            ("Example UEFI Update", "Video", PORT),
        ] {
            assert_eq!(nature(title, class, id), Nature::Firmware, "{title}");
        }
        let mut model = offered(port, "OtherHardware", PORT);
        model.driver.as_mut().unwrap().model = Some("System Firmware".into());
        assert_eq!(model.nature(), Nature::Firmware);
    }

    #[test]
    fn what_is_unclear_is_not_installed() {
        let mut updates = vec![
            offered("Example Driver Update (1.2)", "OtherHardware", PORT),
            offered("Example Driver Update (1.2)", "", PORT),
            offered("Example Driver Update (1.2)", "Video", PORT),
            offered("Example Driver Update (1.2)", "Video", PORT),
        ];
        updates[2].hardware_ids.clear();
        updates[3].driver = None;
        for update in updates {
            assert_eq!(update.nature(), Nature::Unclear, "{update:?}");
            assert_eq!(
                may_install(&update).unwrap_err().said().id,
                "optionalDrivers.unclear"
            );
        }
        let firmware = offered("Example - Firmware - 1.0", "Firmware", PORT);
        let refused = may_install(&firmware).unwrap_err();
        assert_eq!(refused.said().id, "optionalDrivers.firmware");
    }

    #[test]
    fn either_flag_makes_a_driver_optional() {
        let mut update = offered("a", "Video", PORT);
        assert!(update.is_optional());
        update.auto_select = true;
        assert!(!update.is_optional());
        update.browse_only = true;
        assert!(update.is_optional());
    }

    #[test]
    fn the_version_comes_from_the_title() {
        let version = |title| title_parts(title).map(|(_, v)| v);
        assert_eq!(version("A - B Corp. - Net - 3.5.0.1"), Some("3.5.0.1"));
        assert_eq!(version("Intel - 1.2"), None);
        assert_eq!(version("Intel - Net - new"), None);
    }
}
