//! From the devices Windows knows to the ones people know.
//!
//! Windows has some two hundred devices on an ordinary computer, most of them
//! its own inventions. A headset alone is five. What is listed is what has a
//! maker: on a real bus, and for the inner workings of the computer only with a
//! driver that is not part of Windows.

use std::collections::BTreeMap;

use super::makers::{self, Maker};
use super::{HardwareItem, HardwareKind, HardwareUpdate, VersionOf, honest_date, plain_name, slug};

/// One device as Windows has it. The third part of its id, which can be a
/// serial number, is cut off where it is read.
#[derive(Debug, Clone, Default)]
#[cfg_attr(test, derive(serde::Deserialize), serde(default))]
pub struct Raw {
    /// `PCI\VEN_10DE&DEV_0001&SUBSYS_00000000&REV_00`
    pub id: String,
    /// The GUID in lower case, without braces.
    pub class: String,
    pub name: String,
    /// What the device calls itself.
    pub own_name: String,
    pub maker: String,
    pub service: String,
    pub provider: String,
    pub version: String,
    pub date: Option<String>,
}

const DISPLAY: &str = "4d36e968-e325-11ce-bfc1-08002be10318";
const NET: &str = "4d36e972-e325-11ce-bfc1-08002be10318";
const MEDIA: &str = "4d36e96c-e325-11ce-bfc1-08002be10318";
const SYSTEM: &str = "4d36e97d-e325-11ce-bfc1-08002be10318";
const SCSI: &str = "4d36e97b-e325-11ce-bfc1-08002be10318";
const HDC: &str = "4d36e96a-e325-11ce-bfc1-08002be10318";
const BLUETOOTH: &str = "e0cbf06c-cd8b-4647-bb8a-263b43f0f974";
const USB: &str = "36fc9e60-c465-11cf-8056-444553540000";
const SECURITY: &str = "d94ee5d8-d189-4994-83d2-f68d7d41b0e6";

impl Raw {
    fn by_microsoft(&self) -> bool {
        self.provider.is_empty() || self.provider.to_lowercase().starts_with("microsoft")
    }

    fn bus(&self) -> &str {
        self.id.split('\\').next().unwrap_or_default()
    }

    /// The four digits behind `VEN_` and the like.
    fn number(&self, field: &str) -> Option<u16> {
        let id = self.id.to_ascii_uppercase();
        let digits = id.split_once(field)?.1.get(..4)?;
        u16::from_str_radix(digits, 16).ok()
    }

    fn maker(&self) -> Option<&'static Maker> {
        let by_id = match self.bus().to_ascii_uppercase().as_str() {
            "USB" => self.number("VID_").and_then(makers::by_usb),
            // Sound over HD Audio numbers its makers like PCI does.
            _ => self.number("VEN_").and_then(makers::by_pci),
        };
        // Of a driver that is part of Windows, the maker named is Microsoft,
        // whoever made the device.
        if by_id.is_some() || self.by_microsoft() {
            return by_id;
        }
        makers::by_name(&self.maker).or_else(|| makers::by_name(&self.provider))
    }

    fn item(&self, kind: HardwareKind, id: String, name: String) -> HardwareItem {
        let maker = self.maker();
        let nvidia = !self.by_microsoft()
            && kind == HardwareKind::Graphics
            && self.number("VEN_") == Some(0x10DE);
        let version = match nvidia {
            true => nvidia_version(&self.version),
            false => None,
        };
        let none = self.version.is_empty();
        HardwareItem {
            id,
            kind,
            name,
            // Windows calls the maker of its own drivers "(Standard …)", in the
            // language of the system. That is no maker.
            manufacturer: maker.map(|m| m.name.to_string()).or_else(|| {
                (!self.by_microsoft() && !self.maker.is_empty()).then(|| self.maker.clone())
            }),
            count: 1,
            version: version.or_else(|| (!none).then(|| self.version.clone())),
            version_of: Some(VersionOf::Driver),
            driver_by: (!self.provider.is_empty()).then(|| self.provider.clone()),
            date: honest_date(self.date.clone()),
            update: if none {
                HardwareUpdate::none_on_windows(maker)
            } else if nvidia {
                HardwareUpdate::odysync("nvidia-gpu", maker)
            } else if self.by_microsoft() && kind != HardwareKind::Graphics {
                let update = HardwareUpdate::windows(maker);
                // A mouse works with the driver of Windows and still has
                // firmware of its own.
                match kind {
                    HardwareKind::Usb => update.or_by_the_maker(maker),
                    _ => update,
                }
            } else {
                HardwareUpdate::windows_update(maker)
            },
        }
    }
}

#[cfg(windows)]
fn nvidia_version(version: &str) -> Option<String> {
    crate::gpu::nvidia_gpu::nvidia_version_from_windows(version)
}

#[cfg(not(windows))]
fn nvidia_version(_: &str) -> Option<String> {
    None
}

/// What of `devices` belongs in the list.
pub fn items(devices: Vec<Raw>) -> Vec<HardwareItem> {
    let mut items = Vec::new();
    let mut plugged_in = BTreeMap::<String, Vec<Raw>>::new();
    for device in devices {
        match device.bus().to_ascii_uppercase().as_str() {
            "USB" => {
                if let Some(id) = usb_id(&device) {
                    plugged_in.entry(id).or_default().push(device);
                }
            }
            "PCI" | "ACPI" | "HDAUDIO" | "INTELAUDIO" | "SOUNDWIRE" => {
                items.extend(built_in(&device));
            }
            _ => {}
        }
    }
    for (id, mut parts) in plugged_in {
        parts.sort_by_key(|p| p.id.to_ascii_uppercase());
        items.extend(usb(id, &parts));
    }
    items
}

fn built_in(device: &Raw) -> Option<HardwareItem> {
    let kind = match device.class.as_str() {
        DISPLAY => HardwareKind::Graphics,
        NET | BLUETOOTH => HardwareKind::Network,
        MEDIA => HardwareKind::Sound,
        SYSTEM | SCSI | HDC | USB | SECURITY if !device.by_microsoft() => HardwareKind::Chipset,
        _ => return None,
    };
    let bus = device.bus().to_ascii_lowercase();
    let id = match (device.number("VEN_"), device.number("DEV_")) {
        (Some(maker), Some(model)) => format!("{bus}:{maker:04x}:{model:04x}"),
        _ => format!("{bus}:{}", slug(device.id.split('\\').nth(1)?)),
    };
    Some(device.item(kind, id, plain_name(&device.name)))
}

/// `usb:1234:0003`. `None` for what is plugged into the computer only in the
/// eyes of Windows: its hubs, and what did not say who it is.
fn usb_id(device: &Raw) -> Option<String> {
    let (maker, model) = (device.number("VID_")?, device.number("PID_")?);
    let hub = device.service.to_ascii_lowercase().starts_with("usbhub");
    (maker != 0 && !hub).then(|| format!("usb:{maker:04x}:{model:04x}"))
}

/// One thing with a cable, which Windows takes apart into the device and its
/// functions (`&MI_00`).
fn usb(id: String, parts: &[Raw]) -> Option<HardwareItem> {
    let runs = |names: &[&str]| {
        let service = |p: &Raw| p.service.to_ascii_lowercase();
        parts.iter().any(|p| names.contains(&service(p).as_str()))
    };
    // Those are listed as the drive and the printer they are.
    if runs(&["usbstor", "uaspstor", "usbprint"]) {
        return None;
    }
    let is_function = |p: &Raw| p.id.to_ascii_uppercase().contains("&MI_");
    let whole: Vec<&Raw> = parts.iter().filter(|p| !is_function(p)).collect();
    let own = parts.iter().find(|p| !p.by_microsoft());
    let bluetooth = parts
        .iter()
        .find(|p| p.class == BLUETOOTH || p.class == NET);
    let kind = match own.or(bluetooth).map(|p| p.class.as_str()) {
        Some(DISPLAY) => HardwareKind::Graphics,
        Some(NET | BLUETOOTH) => HardwareKind::Network,
        Some(MEDIA) => HardwareKind::Sound,
        _ => HardwareKind::Usb,
    };
    let device = own
        .or(bluetooth)
        .or(whole.first().copied())
        .or(parts.first())?;
    // The driver's name for a radio says more than "Wireless_Device"; of all
    // others the device itself knows best.
    // The device itself comes first, then its functions in their order.
    let own_name = parts.iter().map(|p| p.own_name.trim());
    let own_name = own_name
        .filter(|n| !n.is_empty() && kind == HardwareKind::Usb)
        .map(str::to_string)
        .next();
    let name = plain_name(&own_name.unwrap_or_else(|| device.name.clone()));
    let mut item = device.item(kind, id, name);
    item.count = u32::try_from(whole.len()).unwrap_or(1).max(1);
    Some(item)
}

/// A printer as the print system has it.
#[derive(Debug, Default)]
pub struct Printer {
    /// The name in the list of printers, which people can change.
    pub name: String,
    pub port: String,
    pub driver: String,
    pub maker: String,
    pub provider: String,
    pub version: String,
    /// `06/21/2006`
    pub date: String,
    /// `PrinterDriverAttributes`
    pub attributes: u32,
}

pub fn printer(printer: &Printer) -> Option<HardwareItem> {
    // A fax, a file, or a program that takes what is printed.
    const NOT_ON_PAPER: u32 = 0x40 | 0x80 | 0x100;
    let port = printer.port.to_ascii_lowercase();
    let nowhere = ["nul:", "file:", "portprompt:", "xpsport:", "shrfax:"];
    if printer.attributes & NOT_ON_PAPER != 0 || nowhere.contains(&port.as_str()) {
        return None;
    }
    let raw = Raw {
        maker: printer.maker.clone(),
        provider: printer.provider.clone(),
        version: printer.version.clone(),
        date: super::american_date(&printer.date),
        ..Raw::default()
    };
    // A driver of the maker is named after the model. The one of Windows is
    // for all of them.
    let name = match raw.by_microsoft() {
        true => &printer.name,
        false => &printer.driver,
    };
    let name = plain_name(name);
    let maker = makers::by_name(&name).or_else(|| match raw.by_microsoft() {
        true => None,
        false => raw.maker(),
    });
    let mut item = raw.item(
        HardwareKind::Printer,
        format!("printer:{}", slug(&name)),
        name,
    );
    item.manufacturer = maker
        .map(|m| m.name.to_string())
        .or(item.manufacturer.filter(|_| !raw.by_microsoft()));
    // Windows Update no longer takes new printer drivers of makers.
    item.update = match raw.by_microsoft() && !raw.version.is_empty() {
        true => HardwareUpdate::windows(maker),
        false => HardwareUpdate::none_on_windows(maker),
    };
    Some(item)
}
