use std::path::Path;

use super::devices::{Printer, Raw, printer};
use super::*;
use crate::fwupd::Updatable;

fn raw(id: &str, class: &str, name: &str, provider: &str, version: &str) -> Raw {
    Raw {
        id: id.into(),
        class: class.into(),
        name: name.into(),
        provider: provider.into(),
        version: version.into(),
        ..Raw::default()
    }
}

const MEDIA: &str = "4d36e96c-e325-11ce-bfc1-08002be10318";
const HID: &str = "745a17a0-74d3-11d0-b6fe-00a0c90f57da";
const USB: &str = "36fc9e60-c465-11cf-8056-444553540000";

fn list(devices: Vec<Raw>) -> Vec<HardwareItem> {
    tidy(devices::items(devices))
}

fn board(maker: &str, name: &str) -> Computer {
    Computer {
        system_maker: maker.into(),
        system_name: "System Product Name".into(),
        board_maker: maker.into(),
        board_name: name.into(),
        version: "1.20".into(),
        date: "05/17/2024".into(),
        ..Computer::default()
    }
}

/// The page reads exactly these.
#[test]
fn the_page_gets_the_fields_it_was_promised() {
    let items = board("ASUSTeK COMPUTER INC.", "Example Board").items(false);
    let json = serde_json::to_value(&items[0]).unwrap();
    let keys: Vec<&str> = json.as_object().unwrap().keys().map(|k| &**k).collect();
    let mut wanted = [
        "id",
        "kind",
        "name",
        "manufacturer",
        "count",
        "version",
        "version_of",
        "driver_by",
        "date",
        "update",
    ];
    wanted.sort_unstable();
    let mut keys = keys;
    keys.sort_unstable();
    assert_eq!(keys, wanted);
    assert_eq!(json["kind"], "firmware");
    assert_eq!(json["version_of"], "firmware");
    assert_eq!(json["date"], "2024-05-17");
    assert_eq!(json["update"]["way"], "maker");
    assert_eq!(json["update"]["source"], serde_json::Value::Null);
    assert_eq!(json["update"]["said"]["id"], "hardware.way.firmware");
    let ways = [
        Way::Odysync,
        Way::System,
        Way::WindowsUpdate,
        Way::Maker,
        Way::None,
    ];
    assert_eq!(
        serde_json::to_value(ways).unwrap(),
        serde_json::json!(["odysync", "system", "windows_update", "maker", "none"])
    );
}

#[test]
fn a_board_of_its_own_is_named_and_a_bought_computer_by_its_own_name() {
    let own = board("ASUSTeK COMPUTER INC.", "ROG STRIX B550-F").items(false);
    assert_eq!(own[0].name, "ROG STRIX B550-F");

    let bought = Computer {
        system_name: "XPS 15 9500".into(),
        ..board("Dell Inc.", "0C1PF2")
    };
    let bought = bought.items(false);
    assert_eq!(bought[0].name, "XPS 15 9500");
    assert_eq!(bought[0].manufacturer.as_deref(), Some("Dell"));
    assert_eq!(bought[1].name, "0C1PF2");

    let lenovo = Computer {
        system_name: "20XW0026GE".into(),
        system_version: "ThinkPad X1 Carbon Gen 9".into(),
        ..board("LENOVO", "20XW0026GE")
    };
    assert_eq!(lenovo.items(false)[0].name, "ThinkPad X1 Carbon Gen 9");
}

#[test]
fn nothing_filled_in_is_nothing_shown() {
    let empty = board("To Be Filled By O.E.M.", "Default string");
    let items = empty.items(false);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].name, "BIOS/UEFI");
    assert_eq!(items[0].manufacturer, None);
    assert_eq!(items[0].update.way, Way::None, "no maker, no page");
    assert!(Computer::default().items(false).is_empty());
}

/// Windows makes five devices out of this one.
#[test]
fn a_headset_is_one_device_with_the_name_it_gives_itself() {
    let whole = Raw {
        own_name: "Example Microphone".into(),
        service: "usbccgp".into(),
        ..raw(
            r"USB\VID_1234&PID_0003",
            USB,
            "USB-Verbundgerät",
            "Microsoft",
            "10.0.1",
        )
    };
    let sound = raw(
        r"USB\VID_1234&PID_0003&MI_00",
        MEDIA,
        "USB Audio",
        "Microsoft",
        "10.0.2",
    );
    let keys = raw(
        r"USB\VID_1234&PID_0003&MI_03",
        HID,
        "USB-Eingabegerät",
        "Microsoft",
        "10.0.3",
    );
    let items = list(vec![keys, sound, whole]);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].id, "usb:1234:0003");
    assert_eq!(items[0].name, "Example Microphone");
    assert_eq!((items[0].kind, items[0].count), (HardwareKind::Usb, 1));
    assert_eq!(items[0].update.way, Way::System);
}

#[test]
fn hubs_drives_and_printers_are_no_usb_devices() {
    let with = |id: &str, service: &str| Raw {
        service: service.into(),
        ..raw(id, USB, "x", "Microsoft", "1")
    };
    let items = list(vec![
        with(r"USB\VID_1234&PID_0101", "USBHUB3"),
        with(r"USB\ROOT_HUB30", "USBHUB3"),
        with(r"USB\VID_0000&PID_0002", ""),
        with(r"USB\VID_0781&PID_5581", "USBSTOR"),
        with(r"USB\VID_04A9&PID_1234", "usbccgp"),
        with(r"USB\VID_04A9&PID_1234&MI_01", "usbprint"),
    ]);
    assert_eq!(items, []);
}

#[test]
fn two_of_the_same_are_listed_once() {
    let mouse = || Raw {
        own_name: "Mouse".into(),
        ..raw(
            r"USB\VID_1234&PID_0001",
            HID,
            "USB-Eingabegerät",
            "Microsoft",
            "1",
        )
    };
    let items = list(vec![mouse(), mouse()]);
    assert_eq!((items.len(), items[0].count), (1, 2));
    assert_eq!(items[0].manufacturer, None, "nobody knows who 1234 is");

    let twice = |version: &str| HardwareItem {
        version: Some(version.into()),
        ..items[0].clone()
    };
    let items = tidy(vec![twice("1"), twice("2")]);
    assert_eq!(items[0].id, "usb:1234:0001");
    assert_eq!(items[1].id, "usb:1234:0001#2");
}

#[test]
fn a_graphics_card_without_its_driver_is_not_part_of_windows() {
    const DISPLAY: &str = "4d36e968-e325-11ce-bfc1-08002be10318";
    let id = r"PCI\VEN_10DE&DEV_0001&SUBSYS_00000000&REV_00";
    let name = "Microsoft Basic Display Adapter";
    let items = list(vec![raw(id, DISPLAY, name, "Microsoft", "10.0.26100.1")]);
    assert_eq!(items[0].update.way, Way::WindowsUpdate);
    assert_eq!(items[0].version.as_deref(), Some("10.0.26100.1"));
    assert_eq!(items[0].manufacturer.as_deref(), Some("NVIDIA"));
}

#[test]
fn names_lose_what_tells_one_device_from_the_next() {
    assert_eq!(
        plain_name("Brother HL-L2350DW series [3c2af4aabbcc]"),
        "Brother HL-L2350DW series"
    );
    assert_eq!(
        plain_name("Canon Example (00:1E:8F:AA:BB:CC)"),
        "Canon Example"
    );
    assert_eq!(
        plain_name("Example Wi-Fi 6E 160MHz #2"),
        "Example Wi-Fi 6E 160MHz"
    );
    assert_eq!(plain_name("Realtek(R) Audio"), "Realtek(R) Audio");
}

#[test]
fn dates_that_makers_made_up_are_not_shown() {
    assert_eq!(honest_date(Some("2006-06-21".into())), None);
    assert_eq!(honest_date(Some("1968-07-18".into())), None);
    assert_eq!(
        honest_date(Some("2024-04-11".into())).as_deref(),
        Some("2024-04-11")
    );
    assert_eq!(american_date("3/7/2024").as_deref(), Some("2024-03-07"));
    assert_eq!(american_date("13/40/2024"), None);
    assert_eq!(american_date(""), None);
}

#[test]
fn a_printer_is_one_that_puts_something_on_paper() {
    let canon = Printer {
        name: "Canon Example series".into(),
        port: "WSD-1".into(),
        driver: "Microsoft IPP Class Driver".into(),
        maker: "Microsoft".into(),
        provider: "Microsoft".into(),
        version: "10.0.26100.1".into(),
        date: "06/21/2006".into(),
        attributes: 11,
    };
    let item = printer(&canon).unwrap();
    assert_eq!(item.manufacturer.as_deref(), Some("Canon"));
    assert_eq!((item.update.way, item.date), (Way::System, None));

    let lexmark = Printer {
        name: "Office".into(),
        port: "USB001".into(),
        driver: "Lexmark Example series".into(),
        maker: "Lexmark".into(),
        provider: "Lexmark".into(),
        version: "1.2".into(),
        ..Printer::default()
    };
    let item = printer(&lexmark).unwrap();
    assert_eq!(item.name, "Lexmark Example series");
    assert_eq!(item.update.way, Way::None);
    assert!(item.update.url.is_some());

    // Brother has a program that looks for updates.
    let brother = Printer {
        name: "Office".into(),
        port: "USB001".into(),
        driver: "Brother Example series".into(),
        maker: "Brother".into(),
        provider: "Brother".into(),
        version: "1.2".into(),
        ..Printer::default()
    };
    let update = printer(&brother).unwrap().update;
    assert_eq!((update.way, update.programs.len()), (Way::Maker, 1));

    let pdf = Printer {
        attributes: 163,
        ..canon
    };
    assert!(printer(&pdf).is_none());
    let file = Printer {
        port: "nul:".into(),
        ..lexmark
    };
    assert!(printer(&file).is_none());
}

#[test]
fn a_drive_shows_its_firmware_and_who_has_a_newer_one() {
    let ssd = drive("ATA", "CT9999EXAMPLE ", "ABC123", false).unwrap();
    assert_eq!(ssd.id, "drive:ct9999example");
    assert_eq!(ssd.manufacturer.as_deref(), Some("Crucial"));
    assert_eq!(ssd.version.as_deref(), Some("ABC123"));
    assert_eq!(ssd.update.way, Way::Maker);

    let stick = drive("Generic", "Flash Disk", "", false).unwrap();
    assert_eq!(stick.name, "Generic Flash Disk");
    assert_eq!((stick.version, stick.update.way), (None, Way::None));
    assert!(drive("", " ", "1", false).is_none());
}

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// A small `/sys`. Everything with a serial number says SECRET.
fn a_linux_computer(root: &Path) {
    let dmi = "sys/class/dmi/id";
    for (name, text) in [
        ("sys_vendor", "LENOVO\n"),
        ("product_name", "20XW0026GE\n"),
        ("product_version", "ThinkPad X1 Carbon Gen 9\n"),
        ("board_vendor", "LENOVO\n"),
        ("board_name", "20XW0026GE\n"),
        ("bios_version", "N32ET91W (1.67 )\n"),
        ("bios_date", "07/10/2024\n"),
        ("product_serial", "SECRET\n"),
    ] {
        write(root, &format!("{dmi}/{name}"), text);
    }
    write(root, "proc/sys/kernel/osrelease", "6.12.4-arch1\n");
    write(
        root,
        "usr/share/hwdata/pci.ids",
        "# comment\n10de  NVIDIA Corporation\n\t0001  Example Card\n\
         8086  Intel Corporation\n\ta0f0  Wi-Fi 6 AX201\n\t\t8086 0070  Another name\n\
         C 02  Network controller\n",
    );
    for (slot, class, maker, model, driver) in [
        ("0000:00:14.3", "0x028000", "0x8086", "0xa0f0", "iwlwifi"),
        ("0000:01:00.0", "0x030000", "0x10de", "0x0001", "nvidia"),
        ("0000:00:1d.0", "0x060400", "0x8086", "0xa0b0", "pcieport"),
    ] {
        // Colons are not allowed in file names on Windows, where this runs too.
        let dir = format!("sys/bus/pci/devices/{}", slot.replace(':', "_"));
        write(root, &format!("{dir}/class"), class);
        write(root, &format!("{dir}/vendor"), maker);
        write(root, &format!("{dir}/device"), model);
        write(
            root,
            &format!("{dir}/uevent"),
            &format!("DRIVER={driver}\nPCI_ID=x\n"),
        );
    }
    write(root, "sys/module/nvidia/version", "570.86.16\n");
    write(root, "sys/module/nvidia/taint", "PO\n");
    write(root, "sys/module/iwlwifi/taint", "\n");
    let mouse = "sys/bus/usb/devices/1-2";
    for (name, text) in [
        ("idVendor", "046d"),
        ("idProduct", "c08b"),
        ("bDeviceClass", "00"),
        ("product", "G502 HERO Gaming Mouse"),
        ("serial", "SECRET"),
    ] {
        write(root, &format!("{mouse}/{name}"), text);
    }
    write(root, "sys/bus/usb/devices/usb1/idVendor", "1d6b");
    write(root, "sys/bus/usb/devices/usb1/idProduct", "0002");
    write(
        root,
        "sys/block/nvme0n1/device/model",
        "Samsung SSD 990 PRO 2TB  \n",
    );
    write(root, "sys/block/nvme0n1/device/firmware_rev", "4B2QJXD7\n");
    write(root, "sys/block/nvme0n1/device/serial", "SECRET\n");
    std::fs::create_dir_all(root.join("sys/block/loop0")).unwrap();
}

#[test]
fn a_linux_computer_is_read_from_sys() {
    let dir = tempfile::tempdir().unwrap();
    a_linux_computer(dir.path());
    let firmware = [Updatable {
        name: "Samsung SSD 990 PRO 2TB".into(),
        plugin: "nvme".into(),
    }];
    let report = linux::read(dir.path(), &firmware);
    let items = tidy(report.items);
    let shown: Vec<_> = items
        .iter()
        .map(|i| (i.name.as_str(), i.version.as_deref(), i.update.way))
        .collect();
    assert_eq!(
        shown,
        [
            (
                "ThinkPad X1 Carbon Gen 9",
                Some("N32ET91W (1.67 )"),
                Way::Maker
            ),
            ("20XW0026GE", None, Way::Maker),
            ("Example Card", Some("570.86.16"), Way::None),
            ("Wi-Fi 6 AX201", Some("6.12.4-arch1"), Way::System),
            ("Samsung SSD 990 PRO 2TB", Some("4B2QJXD7"), Way::Odysync),
            ("G502 HERO Gaming Mouse", None, Way::None),
        ]
    );
    assert_eq!(items[2].driver_by.as_deref(), Some("NVIDIA"));
    assert_eq!(items[4].update.source, Some("fwupd"));
    let all = serde_json::to_string(&items).unwrap();
    assert!(!all.contains("SECRET"), "{all}");
}

#[test]
fn fwupd_updates_the_firmware_the_computer_starts_with() {
    let system = Updatable {
        name: "System Firmware".into(),
        plugin: "uefi_capsule".into(),
    };
    assert!(system.is_system());
    let items = board("LENOVO", "x").items(true);
    assert_eq!(items[0].update.source, Some("fwupd"));
}

/// An invented computer with a German Windows. It has the cases that make a
/// list hard to read: devices of Windows' own, hubs, a headset with a nameless
/// function, a camera whose name only its functions know, and two controllers
/// of one name.
#[test]
fn a_whole_computer_becomes_a_list_people_can_read() {
    let devices: Vec<Raw> = serde_json::from_str(include_str!("sample_devices.json")).unwrap();
    let items = list(devices);
    let of = |kind| {
        let names = items.iter().filter(|i| i.kind == kind);
        names.map(|i| i.name.as_str()).collect::<Vec<_>>()
    };
    assert_eq!(
        of(HardwareKind::Graphics),
        ["AMD Example Graphics", "NVIDIA Example Card"]
    );
    assert_eq!(
        of(HardwareKind::Network),
        [
            "Example Bluetooth(R) Adapter",
            "Example Wi-Fi 6E 160MHz",
            "Realtek Example Ethernet Controller"
        ]
    );
    assert_eq!(
        of(HardwareKind::Sound),
        [
            "AMD Example Audio",
            "NVIDIA High Definition Audio",
            "Realtek(R) Audio"
        ]
    );
    assert_eq!(
        of(HardwareKind::Usb),
        [
            "Example Camera",
            "Example Headset",
            "Example Keyboard",
            "Example Microphone",
            "Example Mouse",
            "Gamepad",
            "LED CONTROLLER"
        ]
    );
    assert_eq!(
        of(HardwareKind::Chipset),
        [
            "AMD Example Controller",
            "AMD Example Controller",
            "AMD Example Security Device",
            "AMD SMBUS",
            "Example Software Component Interface",
            "High Definition Audio Bus"
        ]
    );
    let card = items.iter().find(|i| i.id == "pci:10de:0001").unwrap();
    assert_eq!(card.update.source, Some("nvidia-gpu"));
    assert_eq!(card.date.as_deref(), Some("2024-04-11"));
    #[cfg(windows)]
    assert_eq!(card.version.as_deref(), Some("552.22"));
}
