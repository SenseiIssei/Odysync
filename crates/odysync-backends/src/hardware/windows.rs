//! What Windows has on file, read without another program and without
//! administrator rights.

use std::ffi::c_void;
use std::sync::mpsc::Sender;
use std::time::Instant;

use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_GETIDLIST_FILTER_PRESENT, CM_Get_DevNode_PropertyW,
    CM_Get_Device_ID_List_SizeW, CM_Get_Device_ID_ListW, CM_Get_Device_Interface_List_SizeW,
    CM_Get_Device_Interface_ListW, CM_LOCATE_DEVNODE_NORMAL, CM_Locate_DevNodeW, CONFIGRET,
    CR_SUCCESS,
};
use windows::Win32::Devices::Properties::{
    DEVPKEY_Device_BusReportedDeviceDesc, DEVPKEY_Device_ClassGuid, DEVPKEY_Device_DeviceDesc,
    DEVPKEY_Device_DriverDate, DEVPKEY_Device_DriverProvider, DEVPKEY_Device_DriverVersion,
    DEVPKEY_Device_FriendlyName, DEVPKEY_Device_Manufacturer, DEVPKEY_Device_Service,
    DEVPROP_TYPE_FILETIME, DEVPROP_TYPE_GUID, DEVPROP_TYPE_STRING, DEVPROPTYPE,
};
use windows::Win32::Foundation::{CloseHandle, DEVPROPKEY};
use windows::Win32::Storage::FileSystem::{
    BusTypeFileBackedVirtual, BusTypeSpaces, BusTypeVirtual, CreateFileW,
    FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Ioctl::{
    GUID_DEVINTERFACE_DISK, IOCTL_STORAGE_QUERY_PROPERTY, PropertyStandardQuery,
    STORAGE_DEVICE_DESCRIPTOR, STORAGE_PROPERTY_QUERY, StorageDeviceProperty,
};
use windows::core::{HSTRING, PCWSTR};
use winreg::RegKey;
use winreg::enums::HKEY_LOCAL_MACHINE;

use odysync_core::said::Said;

use super::devices::{self, Printer, Raw};
use super::{Computer, HardwareReport, apart};

pub fn read() -> HardwareReport {
    // All at once: one that is slow keeps nobody else waiting.
    let about = apart::ask(|answers| {
        let _ = answers.send(computer());
    });
    let present = apart::ask(present_devices);
    let disks = apart::ask(drives);
    let printing = apart::ask(|answers| {
        let _ = answers.send(printers());
    });
    let deadline = Instant::now() + apart::LIMIT;
    let (about, about_done) = about.until(deadline);
    let (present, present_done) = present.until(deadline);
    let (disks, disks_done) = disks.until(deadline);
    let (printing, printing_done) = printing.until(deadline);

    let mut notes = Vec::new();
    let mut items: Vec<_> = about.iter().flat_map(|c| c.items(false)).collect();
    match present.into_iter().collect::<Result<Vec<_>, _>>() {
        Ok(found) => items.extend(devices::items(found)),
        Err(e) => notes.push(super::devices_unreadable(&e)),
    }
    match disks.into_iter().collect::<Result<Vec<_>, _>>() {
        Ok(found) => items.extend(
            found
                .iter()
                .filter_map(|d| super::drive(&d.vendor, &d.model, &d.firmware, false)),
        ),
        Err(e) => notes.push(
            Said::new(
                "hardware.note.drives",
                "Could not read the drives: {detail}",
            )
            .with("detail", e),
        ),
    }
    items.extend(printing.iter().flatten().filter_map(devices::printer));
    if !(about_done && present_done && disks_done && printing_done) {
        tracing::warn!(
            about_done,
            present_done,
            disks_done,
            printing_done,
            "some hardware did not answer in time"
        );
        notes.push(super::too_slow());
    }
    HardwareReport { items, notes }
}

fn text(key: &RegKey, name: &str) -> String {
    key.get_value(name).unwrap_or_default()
}

fn computer() -> Computer {
    let Ok(key) =
        RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"HARDWARE\DESCRIPTION\System\BIOS")
    else {
        return Computer::default();
    };
    Computer {
        system_maker: text(&key, "SystemManufacturer"),
        system_name: text(&key, "SystemProductName"),
        system_version: text(&key, "SystemVersion"),
        board_maker: text(&key, "BaseBoardManufacturer"),
        board_name: text(&key, "BaseBoardProduct"),
        version: text(&key, "BIOSVersion"),
        date: text(&key, "BIOSReleaseDate"),
    }
}

// ── Devices ─────────────────────────────────────────────────────────────────

/// A list in Windows' form: every entry ends with a zero, the list with two.
/// It can grow between the question for its size and the one for itself.
fn list(
    size: impl Fn(&mut u32) -> CONFIGRET,
    fill: impl Fn(&mut [u16]) -> CONFIGRET,
) -> Result<Vec<String>, String> {
    let mut last = CR_SUCCESS;
    for _ in 0..3 {
        let mut length = 0;
        last = size(&mut length);
        if last == CR_SUCCESS {
            let mut buffer = vec![0u16; length as usize + 64];
            last = fill(&mut buffer);
            if last == CR_SUCCESS {
                return Ok(buffer
                    .split(|c| *c == 0)
                    .filter(|entry| !entry.is_empty())
                    .map(String::from_utf16_lossy)
                    .collect());
            }
        }
    }
    Err(format!("Windows error {}", last.0))
}

fn present_devices(answers: Sender<Result<Raw, String>>) {
    let present = CM_GETIDLIST_FILTER_PRESENT;
    // SAFETY: Windows writes the length to a live variable, and no more than
    // the buffer holds.
    let ids = list(
        |length| unsafe { CM_Get_Device_ID_List_SizeW(length, PCWSTR::null(), present) },
        |buffer| unsafe { CM_Get_Device_ID_ListW(PCWSTR::null(), buffer, present) },
    );
    let answer = |answer| answers.send(answer).is_ok();
    match ids {
        // Stops as soon as nobody listens any more.
        Ok(ids) => {
            let _ = ids
                .iter()
                .filter_map(|id| device(id))
                .all(|d| answer(Ok(d)));
        }
        Err(e) => {
            answer(Err(e));
        }
    }
}

/// Buses with nothing but Windows' own inventions are not worth ten questions.
fn device(instance: &str) -> Option<Raw> {
    let mut parts = instance.split('\\');
    let (bus, kind) = (parts.next()?, parts.next()?);
    let real = ["PCI", "ACPI", "HDAUDIO", "INTELAUDIO", "SOUNDWIRE", "USB"];
    if !real.iter().any(|r| r.eq_ignore_ascii_case(bus)) {
        return None;
    }
    let mut node = 0;
    // SAFETY: both live through the call.
    let found = unsafe {
        CM_Locate_DevNodeW(
            &mut node,
            &HSTRING::from(instance),
            CM_LOCATE_DEVNODE_NORMAL,
        )
    };
    if found != CR_SUCCESS {
        return None;
    }
    let name = match string(node, &DEVPKEY_Device_FriendlyName) {
        name if name.is_empty() => string(node, &DEVPKEY_Device_DeviceDesc),
        name => name,
    };
    Some(Raw {
        // The rest of it can be a serial number.
        id: format!(r"{bus}\{kind}"),
        class: class(node),
        name,
        own_name: string(node, &DEVPKEY_Device_BusReportedDeviceDesc),
        maker: string(node, &DEVPKEY_Device_Manufacturer),
        service: string(node, &DEVPKEY_Device_Service),
        provider: string(node, &DEVPKEY_Device_DriverProvider),
        version: string(node, &DEVPKEY_Device_DriverVersion),
        date: date(node),
    })
}

/// The value of `key`, if it is there and of the type `wanted`.
fn property(node: u32, key: &DEVPROPKEY, wanted: DEVPROPTYPE) -> Option<Vec<u8>> {
    let mut buffer = vec![0u8; 512];
    for _ in 0..2 {
        let mut kind = DEVPROPTYPE::default();
        let mut length = buffer.len() as u32;
        // SAFETY: Windows is told how long the buffer is and says how much it
        // used or needs.
        let answer = unsafe {
            CM_Get_DevNode_PropertyW(
                node,
                key,
                &mut kind,
                Some(buffer.as_mut_ptr()),
                &mut length,
                0,
            )
        };
        let length = length as usize;
        if answer == CR_SUCCESS {
            buffer.truncate(length);
            return (kind == wanted).then_some(buffer);
        }
        if length <= buffer.len() {
            return None;
        }
        buffer.resize(length, 0);
    }
    None
}

fn string(node: u32, key: &DEVPROPKEY) -> String {
    let bytes = property(node, key, DEVPROP_TYPE_STRING).unwrap_or_default();
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .take_while(|c| *c != 0)
        .collect();
    String::from_utf16_lossy(&units).trim().to_string()
}

fn class(node: u32) -> String {
    let guid = property(node, &DEVPKEY_Device_ClassGuid, DEVPROP_TYPE_GUID)
        .and_then(|b| <[u8; 16]>::try_from(b).ok());
    let Some(b) = guid else {
        return String::new();
    };
    let first = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    let (second, third) = (
        u16::from_le_bytes([b[4], b[5]]),
        u16::from_le_bytes([b[6], b[7]]),
    );
    let rest = hex::encode(&b[8..]);
    format!(
        "{first:08x}-{second:04x}-{third:04x}-{}-{}",
        &rest[..4],
        &rest[4..]
    )
}

fn date(node: u32) -> Option<String> {
    let bytes = property(node, &DEVPKEY_Device_DriverDate, DEVPROP_TYPE_FILETIME)?;
    let since_1601 = i64::from_le_bytes(bytes.try_into().ok()?);
    let seconds = since_1601 / 10_000_000 - 11_644_473_600;
    let time = jiff::Timestamp::from_second(seconds).ok()?;
    Some(jiff::tz::Offset::UTC.to_datetime(time).date().to_string())
}

// ── Drives ──────────────────────────────────────────────────────────────────

struct Drive {
    vendor: String,
    model: String,
    firmware: String,
}

fn drives(answers: Sender<Result<Drive, String>>) {
    let (disks, present) = (GUID_DEVINTERFACE_DISK, CM_GET_DEVICE_INTERFACE_LIST_PRESENT);
    // SAFETY: as in `present_devices`.
    let paths = list(
        |length| unsafe {
            CM_Get_Device_Interface_List_SizeW(length, &disks, PCWSTR::null(), present)
        },
        |buffer| unsafe { CM_Get_Device_Interface_ListW(&disks, PCWSTR::null(), buffer, present) },
    );
    let paths = match paths {
        Ok(paths) => paths,
        Err(e) => {
            let _ = answers.send(Err(e));
            return;
        }
    };
    // Each on its own: a drive that hangs does not hide the others.
    std::thread::scope(|threads| {
        for path in &paths {
            let answers = answers.clone();
            threads.spawn(move || ask_drive(path).map(|d| answers.send(Ok(d))));
        }
    });
}

/// Opened for neither reading nor writing, which needs no rights and wakes no
/// drive: the answer comes from its driver.
fn ask_drive(path: &str) -> Option<Drive> {
    let query = STORAGE_PROPERTY_QUERY {
        PropertyId: StorageDeviceProperty,
        QueryType: PropertyStandardQuery,
        ..Default::default()
    };
    // u32: the descriptor has to be aligned.
    let mut buffer = [0u32; 256];
    let mut length = 0;
    // SAFETY: query, buffer and length live through the call, Windows is told
    // their sizes, and the handle is closed.
    unsafe {
        let drive = CreateFileW(
            &HSTRING::from(path),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
        .ok()?;
        let asked = DeviceIoControl(
            drive,
            IOCTL_STORAGE_QUERY_PROPERTY,
            Some((&raw const query).cast::<c_void>()),
            size_of_val(&query) as u32,
            Some(buffer.as_mut_ptr().cast()),
            size_of_val(&buffer) as u32,
            Some(&mut length),
            None,
        );
        let _ = CloseHandle(drive);
        asked.ok()?;
    }
    if (length as usize) < size_of::<STORAGE_DEVICE_DESCRIPTOR>() {
        return None;
    }
    // SAFETY: Windows has filled in at least this much, and it is aligned.
    let about = unsafe { &*buffer.as_ptr().cast::<STORAGE_DEVICE_DESCRIPTOR>() };
    if [BusTypeVirtual, BusTypeFileBackedVirtual, BusTypeSpaces].contains(&about.BusType) {
        return None;
    }
    let bytes: Vec<u8> = buffer.iter().flat_map(|w| w.to_ne_bytes()).collect();
    // There is a serial number as well. It is not looked at.
    let at = |offset: u32| {
        let field = bytes
            .get(offset as usize..length as usize)
            .filter(|_| offset != 0)
            .unwrap_or_default();
        let field = field.split(|b| *b == 0).next().unwrap_or_default();
        String::from_utf8_lossy(field).trim().to_string()
    };
    Some(Drive {
        vendor: at(about.VendorIdOffset),
        model: at(about.ProductIdOffset),
        firmware: at(about.ProductRevisionOffset),
    })
}

// ── Printers ────────────────────────────────────────────────────────────────

fn printers() -> Vec<Printer> {
    let print =
        RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"SYSTEM\CurrentControlSet\Control\Print");
    let Ok(print) = print else {
        return Vec::new();
    };
    let Ok(printers) = print.open_subkey("Printers") else {
        return Vec::new();
    };
    let driver = |name: &str| {
        let environment = match cfg!(target_arch = "aarch64") {
            true => "Windows ARM64",
            false => "Windows x64",
        };
        [4, 3].iter().find_map(|v| {
            let path = format!(r"Environments\{environment}\Drivers\Version-{v}\{name}");
            print.open_subkey(path).ok()
        })
    };
    let names = printers.enum_keys().flatten();
    names
        .filter_map(|name| {
            let key = printers.open_subkey(&name).ok()?;
            let mut printer = Printer {
                driver: text(&key, "Printer Driver"),
                port: text(&key, "Port"),
                name,
                ..Printer::default()
            };
            if let Some(key) = driver(&printer.driver) {
                printer.maker = text(&key, "Manufacturer");
                printer.provider = text(&key, "Provider");
                printer.version = text(&key, "DriverVersion");
                printer.date = text(&key, "DriverDate");
                printer.attributes = key.get_value("PrinterDriverAttributes").unwrap_or(0);
            }
            Some(printer)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_serial_number_leaves_the_place_where_it_is_read() {
        let (ids, _) = apart::ask(present_devices).until(Instant::now() + apart::LIMIT);
        let ids: Vec<Raw> = ids.into_iter().map(Result::unwrap).collect();
        assert!(!ids.is_empty(), "every computer has a device on a real bus");
        assert!(ids.iter().all(|d| d.id.matches('\\').count() == 1));
    }

    #[test]
    fn the_drive_with_windows_on_it_says_what_it_is() {
        let (drives, _) = apart::ask(drives).until(Instant::now() + apart::LIMIT);
        let drives: Vec<Drive> = drives.into_iter().map(Result::unwrap).collect();
        // A computer in the cloud can have nothing but virtual ones.
        assert!(drives.iter().all(|d| !d.model.is_empty()));
    }
}
