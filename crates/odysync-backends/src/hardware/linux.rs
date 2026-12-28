//! What the kernel shows in `/sys`. Readable for everybody, except for the
//! serial numbers, which are not asked for.

use std::collections::{HashMap, HashSet};
use std::io::BufRead;
use std::path::{Path, PathBuf};

use odysync_core::said::Said;

use super::makers::{self, Maker};
use super::{Computer, HardwareItem, HardwareKind, HardwareReport, HardwareUpdate, VersionOf};
use crate::fwupd::Updatable;

pub fn read(root: &Path, firmware: &[Updatable]) -> HardwareReport {
    let mut items = computer(root).items(firmware.iter().any(Updatable::is_system));
    let mut notes = Vec::new();
    match pci(root) {
        Ok(found) => items.extend(found),
        Err(e) => notes.push(super::devices_unreadable(&e.to_string())),
    }
    items.extend(usb(root));
    items.extend(drives(root, firmware));
    notes.push(Said::new(
        "hardware.note.printers",
        "Printers are not listed on this system.",
    ));
    HardwareReport { items, notes }
}

/// One of the kernel's little files, or nothing.
fn text(path: PathBuf) -> String {
    let text = std::fs::read(path).unwrap_or_default();
    String::from_utf8_lossy(&text).trim().to_string()
}

fn entries(dir: PathBuf) -> std::io::Result<Vec<PathBuf>> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)?
        .flatten()
        .map(|e| e.path())
        .collect();
    paths.sort();
    Ok(paths)
}

/// `0x10de` or `10de`
fn number(path: PathBuf) -> Option<u32> {
    let text = text(path);
    u32::from_str_radix(text.trim_start_matches("0x"), 16).ok()
}

fn computer(root: &Path) -> Computer {
    let of = |name: &str| text(root.join("sys/class/dmi/id").join(name));
    Computer {
        system_maker: of("sys_vendor"),
        system_name: of("product_name"),
        system_version: of("product_version"),
        board_maker: of("board_vendor"),
        board_name: of("board_name"),
        version: of("bios_version"),
        date: of("bios_date"),
    }
}

/// The driver of a device: its version, who it is by, and whether it is part
/// of Linux.
fn driver(root: &Path, device: &Path, maker: Option<&Maker>) -> Option<(String, String, bool)> {
    let about = text(device.join("uevent"));
    let name = about.lines().find_map(|l| l.strip_prefix("DRIVER="))?;
    let module = root.join("sys/module").join(name.replace('-', "_"));
    // The kernel marks modules that were built elsewhere or are not free.
    let foreign = text(module.join("taint")).contains(['O', 'P']);
    let version = text(module.join("version"));
    if foreign && !version.is_empty() {
        let by = maker.map_or(name, |m| m.name);
        return Some((version, by.to_string(), false));
    }
    let kernel = text(root.join("proc/sys/kernel/osrelease"));
    Some((kernel, "Linux".into(), true))
}

fn item(
    root: &Path,
    device: &Path,
    kind: HardwareKind,
    id: String,
    name: String,
    maker: Option<&'static Maker>,
) -> HardwareItem {
    let driver = driver(root, device, maker).filter(|(version, ..)| !version.is_empty());
    let update = match driver {
        // Those of others come as packages as well, or by the user's own hand.
        Some((_, _, true)) => HardwareUpdate::linux(maker),
        _ => HardwareUpdate::none(maker),
    };
    let (version, driver_by) = driver.map(|(version, by, _)| (version, by)).unzip();
    HardwareItem {
        id,
        kind,
        name,
        manufacturer: maker.map(|m| m.name.to_string()),
        count: 1,
        version,
        version_of: Some(VersionOf::Driver),
        driver_by,
        date: None,
        update,
    }
}

fn pci(root: &Path) -> std::io::Result<Vec<HardwareItem>> {
    let mut found = Vec::new();
    for device in entries(root.join("sys/bus/pci/devices"))? {
        let numbers = (
            number(device.join("class")),
            number(device.join("vendor")).and_then(|n| u16::try_from(n).ok()),
            number(device.join("device")).and_then(|n| u16::try_from(n).ok()),
        );
        let (Some(class), Some(maker), Some(model)) = numbers else {
            continue;
        };
        let kind = match class >> 8 {
            0x0300..=0x03ff => HardwareKind::Graphics,
            0x0200..=0x02ff | 0x0d11 => HardwareKind::Network,
            0x0401 | 0x0403 => HardwareKind::Sound,
            // The bridge to the slow devices is what the chipset is named after.
            0x0601 => HardwareKind::Chipset,
            _ => continue,
        };
        found.push((device, kind, maker, model));
    }
    let names = names(root, found.iter().map(|f| (f.2, f.3)).collect());
    let item = |(device, kind, number, model): (PathBuf, HardwareKind, u16, u16)| {
        let maker = makers::by_pci(number);
        let id = format!("pci:{number:04x}:{model:04x}");
        let name = names.get(&(number, model)).cloned().unwrap_or_else(|| {
            let maker = maker.map_or("PCI", |m| m.name);
            format!("{maker} {number:04x}:{model:04x}")
        });
        item(root, &device, kind, id, name, maker)
    };
    Ok(found.into_iter().map(item).collect())
}

/// Names from the list most distributions have. It is read line by line, for
/// a dozen names out of a file of more than a megabyte.
fn names(root: &Path, mut wanted: HashSet<(u16, u16)>) -> HashMap<(u16, u16), String> {
    let mut names = HashMap::new();
    let lists = ["usr/share/hwdata/pci.ids", "usr/share/misc/pci.ids"];
    let Some(file) = lists
        .iter()
        .find_map(|p| std::fs::File::open(root.join(p)).ok())
    else {
        return names;
    };
    let mut reader = std::io::BufReader::new(file);
    let mut maker = None;
    let mut line = Vec::new();
    while !wanted.is_empty() {
        line.clear();
        if !matches!(reader.read_until(b'\n', &mut line), Ok(n) if n > 0) {
            break;
        }
        // What follows are classes, numbered like makers.
        if line.starts_with(b"C ") {
            break;
        }
        let model = line.first() == Some(&b'\t');
        if line.starts_with(b"\t\t") || line.starts_with(b"#") {
            continue;
        }
        let text = String::from_utf8_lossy(&line);
        let Some((number, name)) = text.trim().split_once("  ") else {
            continue;
        };
        let number = u16::from_str_radix(number, 16).ok();
        if !model {
            maker = number;
        } else if let (Some(maker), Some(model)) = (maker, number)
            && wanted.remove(&(maker, model))
        {
            names.insert((maker, model), name.trim().to_string());
        }
    }
    names
}

fn usb(root: &Path) -> Vec<HardwareItem> {
    let devices = entries(root.join("sys/bus/usb/devices")).unwrap_or_default();
    let is_function = |p: &PathBuf| {
        p.file_name()
            .is_some_and(|n| n.to_string_lossy().contains(':'))
    };
    let (functions, devices): (Vec<_>, Vec<_>) = devices.into_iter().partition(is_function);
    devices
        .into_iter()
        .filter_map(|device| {
            let number = |name| u16::try_from(number(device.join(name))?).ok();
            let (maker, model) = (number("idVendor")?, number("idProduct")?);
            // `1d6b` is Linux itself, class 9 a hub.
            if maker == 0x1d6b || text(device.join("bDeviceClass")) == "09" {
                return None;
            }
            let own = format!("{}:", device.file_name()?.to_string_lossy());
            let functions: Vec<&PathBuf> = functions
                .iter()
                .filter(|f| {
                    let name = f.file_name().map(|n| n.to_string_lossy());
                    name.is_some_and(|n| n.starts_with(&own))
                })
                .collect();
            let class = |f: &&PathBuf| text(f.join("bInterfaceClass"));
            // 08 is a drive, which is listed as such.
            if functions.iter().any(|f| class(f) == "08") {
                return None;
            }
            let radio = functions.iter().find(|f| class(f) == "e0");
            let kind = match radio {
                Some(_) => HardwareKind::Network,
                None => HardwareKind::Usb,
            };
            let known = makers::by_usb(maker);
            let id = format!("usb:{maker:04x}:{model:04x}");
            let name = match super::plain_name(&text(device.join("product"))) {
                name if name.is_empty() => {
                    format!("{} {id}", known.map_or("USB", |m| m.name))
                }
                name => name,
            };
            let with_driver = radio.or(functions.first()).copied().unwrap_or(&device);
            let mut item = item(root, with_driver, kind, id, name, known);
            if item.manufacturer.is_none() {
                item.manufacturer = super::filled_in(&text(device.join("manufacturer")));
            }
            Some(item)
        })
        .collect()
}

fn drives(root: &Path, firmware: &[Updatable]) -> Vec<HardwareItem> {
    let disks = entries(root.join("sys/block")).unwrap_or_default();
    disks
        .iter()
        .filter_map(|disk| {
            let of = |name: &str| text(disk.join("device").join(name));
            let model = of("model");
            let version = match of("firmware_rev") {
                version if version.is_empty() => of("rev"),
                version => version,
            };
            let known = firmware.iter().any(|f| f.name == model);
            super::drive(&of("vendor"), &model, &version, known)
        })
        .collect()
}
