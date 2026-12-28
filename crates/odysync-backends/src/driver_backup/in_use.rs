//! Which device uses which driver package, right now.
//!
//! `pnputil /enum-devices` names the packages, among them the
//! extension packages that no other place lists; the registry adds the hardware
//! ids an update names its device by. As everywhere in this module only values
//! are read, never pnputil's translated labels.

use std::path::PathBuf;

use super::{blocks, inf_tokens, is_published_name};
#[cfg(windows)]
use crate::hardware::{american_date, honest_date};
use crate::windows_update::driver::FIRMWARE_CLASS;

/// A device and the driver packages it runs on.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Device {
    pub instance_id: String,
    pub name: String,
    /// Plugged in right now. Windows remembers the others and offers drivers
    /// for them as well.
    pub connected: bool,
    /// Hardware ids and compatible ids.
    pub ids: Vec<String>,
    /// `oem12.inf`, or a name such as `usbport.inf` for a driver that is part
    /// of Windows. `None`: the device has no driver.
    pub driver: Option<String>,
    pub version: Option<String>,
    /// Of the driver, `2021-03-04`.
    pub date: Option<String>,
    /// Not a device to speak of but a place for firmware, such as the BIOS.
    pub firmware: bool,
    /// Further packages that extend the driver, such as a vendor's settings.
    pub extensions: Vec<String>,
}

impl Device {
    /// Every package from a vendor that this device uses.
    pub fn packages(&self) -> impl Iterator<Item = &str> {
        self.driver
            .iter()
            .chain(&self.extensions)
            .map(String::as_str)
            .filter(|inf| is_published_name(inf))
    }

    fn answers_to(&self, id: &str) -> bool {
        self.ids.iter().any(|own| own.eq_ignore_ascii_case(id))
    }
}

/// `class` is the id of the setup class, empty for a device without a driver.
fn is_firmware(instance_id: &str, class: &str) -> bool {
    class.eq_ignore_ascii_case(FIRMWARE_CLASS)
        || instance_id.to_ascii_lowercase().starts_with(r"uefi\")
}

/// The devices an update for `hardware_ids` is about.
pub fn matching(devices: Vec<Device>, hardware_ids: &[String]) -> Vec<Device> {
    let wanted = |d: &Device| hardware_ids.iter().any(|id| d.answers_to(id));
    devices.into_iter().filter(wanted).collect()
}

/// Instance id and vendor packages of every device in pnputil's list.
///
/// A record starts with the instance id, and an instance id always has a
/// backslash. The banner has none.
fn parse(stdout: &str) -> Vec<(String, Vec<String>)> {
    blocks(stdout)
        .iter()
        .filter_map(|block| {
            let id = block.lines().next()?.split_once(':')?.1.trim();
            if !id.contains('\\') {
                return None;
            }
            let mut packages = inf_tokens(block);
            packages.retain(|inf| is_published_name(inf));
            Some((id.to_string(), packages))
        })
        .collect()
}

/// Every device Windows knows. An error means "cannot tell", never "none".
#[cfg(windows)]
pub async fn known() -> anyhow::Result<Vec<Device>> {
    let (all, connected) = tokio::try_join!(list(&["/enum-devices"]), connected())?;
    let here: std::collections::HashSet<&str> =
        connected.iter().map(|d| d.instance_id.as_str()).collect();
    let mut away: Vec<Device> = all
        .into_iter()
        .filter(|(id, _)| !here.contains(id.as_str()))
        .map(|(id, packages)| describe(id, packages))
        .collect();
    away.extend(connected);
    Ok(away)
}

/// The devices that are plugged in.
#[cfg(windows)]
pub async fn connected() -> anyhow::Result<Vec<Device>> {
    let listed = list(&["/enum-devices", "/connected"]).await?;
    let here = listed.into_iter().map(|(id, packages)| Device {
        connected: true,
        ..describe(id, packages)
    });
    Ok(here.collect())
}

#[cfg(windows)]
async fn list(args: &[&str]) -> anyhow::Result<Vec<(String, Vec<String>)>> {
    let out = odysync_core::proc::run("pnputil", args, super::ENUM_TIMEOUT).await?;
    if !out.success() {
        anyhow::bail!("pnputil /enum-devices ended with {}", out.code);
    }
    let listed = parse(&out.stdout);
    if listed.is_empty() {
        anyhow::bail!("pnputil listed no devices");
    }
    Ok(listed)
}

#[cfg(not(windows))]
pub async fn known() -> anyhow::Result<Vec<Device>> {
    let _ = parse;
    Ok(Vec::new())
}

#[cfg(not(windows))]
pub async fn connected() -> anyhow::Result<Vec<Device>> {
    known().await
}

#[cfg(windows)]
fn describe(instance_id: String, packages: Vec<String>) -> Device {
    use winreg::RegKey;
    use winreg::enums::HKEY_LOCAL_MACHINE;

    let system = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"SYSTEM\CurrentControlSet");
    let device = system
        .as_ref()
        .ok()
        .and_then(|s| s.open_subkey(format!(r"Enum\{instance_id}")).ok());
    let text = |key: &RegKey, name: &str| {
        key.get_value::<String, _>(name)
            .ok()
            .filter(|v| !v.is_empty())
    };

    let mut found = Device {
        name: instance_id.clone(),
        instance_id,
        ..Device::default()
    };
    if let Some(device) = &device {
        for list in ["HardwareID", "CompatibleIDs"] {
            found
                .ids
                .extend(device.get_value::<Vec<String>, _>(list).unwrap_or_default());
        }
        let class = text(device, "ClassGUID").unwrap_or_default();
        found.firmware = is_firmware(&found.instance_id, &class);
        if let Some(name) = text(device, "FriendlyName").or_else(|| text(device, "DeviceDesc")) {
            // `@oem55.inf,%key%;NVIDIA GeForce RTX 4080`: the name comes last.
            found.name = name.rsplit(';').next().unwrap_or(&name).to_string();
        }
        let class = text(device, "Driver").and_then(|driver| {
            let path = format!(r"Control\Class\{driver}");
            system.as_ref().ok()?.open_subkey(path).ok()
        });
        if let Some(class) = class {
            found.driver = text(&class, "InfPath").map(|inf| inf.to_ascii_lowercase());
            found.version = text(&class, "DriverVersion");
            let date = text(&class, "DriverDate").and_then(|d| american_date(&d));
            found.date = honest_date(date);
        }
    }
    // The registry says which one is the driver itself. Without it nothing
    // pnputil named is lost: all of them count.
    found.extensions = packages;
    found.extensions.dedup();
    let driver = found.driver.clone();
    found.extensions.retain(|inf| Some(inf) != driver.as_ref());
    found
}

/// Windows' own copy of a published package's INF. It is the same file, byte
/// for byte, as in the store and in an export, so it tells two packages apart
/// whatever number Windows gave them.
pub fn published_inf(published_name: &str) -> PathBuf {
    let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    PathBuf::from(windows).join("INF").join(published_name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn firmware_is_known_by_its_class_or_its_bus() {
        let class = "{F2E7DD72-6468-4e36-B6F1-6488F42C1B52}";
        assert!(is_firmware(r"ROOT\X\1", class));
        assert!(is_firmware(r"UEFI\RES_{a0b1}\0", ""));
        assert!(!is_firmware(r"USB\VID_1234&PID_0003\1", ""));
    }

    const GERMAN: &str = "Microsoft-PnP-Hilfsprogramm\r\n\r\n\
        Instanz-ID:                PCI\\VEN_10DE&DEV_2704&SUBSYS_51121462&REV_A1\\4&8fc2ab9&0&0009\r\n\
        Ger\u{fffd}tebeschreibung:         NVIDIA GeForce RTX 4080\r\n\
        Treibername:                oem55.inf\r\n\r\n\
        Instanz-ID:                HDAUDIO\\FUNC_01&VEN_10EC&DEV_0897\\5&e96ce2&0&0001\r\n\
        Treibername:                oem39.inf\r\n\
        Erweiterungstreibernamen:     oem38.inf\r\n\
        \x20                            oem52.inf\r\n\r\n\
        Instanz-ID:                PCI\\VEN_10DE&DEV_22BB\\4&8fc2ab9&0&0109\r\n\
        Treibername:                hdaudbus.inf\r\n";

    #[test]
    fn devices_and_their_packages_are_read_in_any_language() {
        let found = parse(GERMAN);
        assert_eq!(found.len(), 3, "the banner is no device");
        assert!(found[0].0.ends_with(r"4&8fc2ab9&0&0009"));
        assert_eq!(found[0].1, ["oem55.inf"]);
        assert_eq!(found[1].1, ["oem39.inf", "oem38.inf", "oem52.inf"]);
        assert!(found[2].1.is_empty(), "part of Windows, not a package");
    }

    #[test]
    fn a_device_is_found_by_any_of_its_ids_whatever_their_case() {
        let device = |id: &str| Device {
            ids: vec![id.into(), r"PCI\CC_0300".into()],
            ..Device::default()
        };
        let all = vec![device(r"PCI\VEN_10DE&DEV_2704"), device(r"USB\VID_1")];
        let hit = |id: &str| matching(all.clone(), &[id.to_string()]).len();
        assert_eq!(hit(r"pci\ven_10de&dev_2704"), 1);
        assert_eq!(hit(r"PCI\CC_0300"), 2);
        assert_eq!(hit(r"PCI\VEN_10DE"), 0, "a part of an id is no match");
        assert!(matching(all, &[]).is_empty());
    }

    /// Reads only.
    #[cfg(windows)]
    #[tokio::test]
    async fn this_machine_has_devices_with_ids_and_drivers() {
        let devices = connected().await.unwrap();
        assert!(devices.iter().any(|d| !d.ids.is_empty()));
        assert!(devices.iter().any(|d| d.driver.is_some()));
        for package in devices.iter().flat_map(Device::packages) {
            assert!(published_inf(package).is_file(), "{package}");
        }
    }
}
