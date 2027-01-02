//! Who made it, and where they put their drivers.
//!
//! Only pages of the makers themselves. Each was opened once before it came in
//! here. They lead to the search on the maker's side, not to a model: names in
//! addresses change, and what somebody owns is not passed on by a link.

pub struct Maker {
    pub name: &'static str,
    /// `None` where no page for owners is known.
    pub page: Option<&'static str>,
    /// Vendor numbers on PCI and in HD Audio.
    pci: &'static [u16],
    /// Vendor numbers on USB.
    usb: &'static [u16],
    /// How names of the maker begin, in lower case.
    names: &'static [&'static str],
    /// How model names of its drives begin, in lower case. `#` is a digit.
    drives: &'static [&'static str],
}

macro_rules! makers {
    ($($name:literal, $page:expr, $pci:expr, $usb:expr, $names:expr, $drives:expr;)*) => {
        &[$(Maker { name: $name, page: $page, pci: &$pci, usb: &$usb, names: &$names, drives: &$drives }),*]
    };
}

#[rustfmt::skip]
static MAKERS: &[Maker] = makers![
    // Computers and mainboards.
    "MSI", Some("https://www.msi.com/support/download"), [0x1462], [0x0db0], ["micro-star", "msi"], ["msi "];
    "ASUS", Some("https://www.asus.com/support/download-center/"), [0x1043], [0x0b05], ["asus", "asustek"], [];
    "GIGABYTE", Some("https://www.gigabyte.com/Support"), [0x1458], [0x1044], ["gigabyte", "giga-byte"], ["gigabyte", "gp-"];
    "ASRock", Some("https://www.asrock.com/support/index.asp"), [0x1849], [0x26ce], ["asrock"], [];
    "Biostar", Some("https://www.biostar.com.tw/app/en/support/download.php"), [0x1565], [], ["biostar"], [];
    "Supermicro", None, [0x15d9], [], ["supermicro", "super micro"], [];
    "Dell", Some("https://www.dell.com/support/home"), [0x1028], [0x413c], ["dell", "alienware"], [];
    "HP", Some("https://support.hp.com/drivers"), [0x103c], [0x03f0], ["hp", "hewlett"], ["hp ssd"];
    "Lenovo", Some("https://support.lenovo.com/"), [0x17aa], [0x17ef], ["lenovo"], ["lenovo"];
    "Acer", Some("https://www.acer.com/support"), [0x1025], [0x0502], ["acer"], [];
    "Microsoft", Some("https://support.microsoft.com/surface"), [0x1414], [0x045e], ["microsoft"], [];
    "Framework", Some("https://knowledgebase.frame.work/"), [0xf111], [0x32ac], ["framework"], [];
    "Fujitsu", Some("https://support.ts.fujitsu.com/"), [0x10cf, 0x1734], [0x04c5], ["fujitsu"], [];
    "Dynabook", Some("https://support.dynabook.com/"), [0x1179], [], ["dynabook", "toshiba client"], [];
    "HUAWEI", Some("https://consumer.huawei.com/en/support/"), [0x19e5], [0x12d1], ["huawei"], [];
    "Apple", Some("https://support.apple.com/"), [0x106b], [0x05ac], ["apple"], ["apple"];

    // Chips.
    "NVIDIA", Some("https://www.nvidia.com/drivers"), [0x10de], [0x0955], ["nvidia"], [];
    "AMD", Some("https://www.amd.com/en/support/download/drivers.html"), [0x1002, 0x1022], [], ["advanced micro devices", "amd"], [];
    "Intel", Some("https://www.intel.com/content/www/us/en/download-center/home.html"), [0x8086, 0x8087], [0x8086, 0x8087], ["intel"], [];
    "Realtek", Some("https://www.realtek.com/Download/Index"), [0x10ec], [0x0bda], ["realtek"], [];
    // Only for makers of devices: owners get the driver from those.
    "MediaTek", None, [0x14c3], [0x0e8d], ["mediatek", "ralink"], [];
    "Qualcomm", Some("https://www.qualcomm.com/support"), [0x168c, 0x17cb, 0x5143, 0x1969], [0x0cf3], ["qualcomm", "atheros"], [];
    "Broadcom", Some("https://www.broadcom.com/support/download-search"), [0x14e4, 0x1000], [0x0a5c], ["broadcom"], [];
    "Marvell", None, [0x1b4b, 0x11ab, 0x1d6a], [], ["marvell", "aquantia"], [];
    "ASMedia", None, [0x1b21], [0x174c], ["asmedia"], [];
    "Conexant", None, [0x14f1], [], ["conexant", "synaptics audio"], [];
    "Creative", Some("https://support.creative.com/"), [0x1102], [0x041e], ["creative"], [];

    // Drives.
    "Samsung", Some("https://semiconductor.samsung.com/consumer-storage/support/tools/"), [0x144d], [0x04e8], ["samsung"], ["samsung", "mz"];
    "Western Digital", Some("https://support-en.wd.com/"), [0x1b96], [0x1058], ["western digital", "wd"], ["wd", "hgst"];
    "SanDisk", Some("https://support-en.sandisk.com/"), [0x15b7], [0x0781], ["sandisk"], ["sandisk"];
    "Crucial", Some("https://www.crucial.com/support"), [0xc0a9], [0xc0a9], ["crucial"], ["ct#", "crucial"];
    "Micron", None, [0x1344], [0x0634], ["micron"], ["micron", "mtfd"];
    "Kingston", Some("https://www.kingston.com/en/support"), [0x2646], [0x0951], ["kingston"], ["kingston"];
    "Seagate", Some("https://www.seagate.com/support/downloads/"), [0x1bb1], [0x0bc2], ["seagate"], ["st#", "seagate"];
    "SK hynix", Some("https://ssd.skhynix.com/download/"), [0x1c5c], [], ["sk hynix", "skhynix"], ["sk hynix", "skhynix", "shgp", "shpp", "hfs"];
    "Solidigm", Some("https://www.solidigm.com/support-page/drivers-downloads.html"), [0x025e], [], ["solidigm"], ["solidigm", "intel ssd"];
    "KIOXIA", None, [0x1e0f], [0x30de], ["kioxia"], ["kioxia"];
    "Toshiba", None, [], [0x0930], ["toshiba"], ["toshiba"];
    "ADATA", Some("https://www.adata.com/en/support/downloads/"), [0x1cc1], [0x125f], ["adata"], ["adata", "xpg"];
    "Lexar", Some("https://www.lexar.com/support/"), [0x1d97], [0x05dc, 0x21c4], ["lexar"], ["lexar"];
    "PNY", Some("https://www.pny.com/support"), [], [0x154b], ["pny"], ["pny"];

    // Printers.
    "Canon", Some("https://www.canon.com/support/"), [], [0x04a9], ["canon"], [];
    "Epson", Some("https://epson.com/support"), [], [0x04b8], ["epson", "seiko epson"], [];
    "Brother", Some("https://support.brother.com/"), [], [0x04f9], ["brother"], [];
    "Lexmark", Some("https://support.lexmark.com/"), [], [0x043d], ["lexmark"], [];
    "Ricoh", Some("https://support.ricoh.com/"), [], [0x05ca], ["ricoh"], [];
    "Xerox", Some("https://www.support.xerox.com/"), [], [0x0924], ["xerox"], [];
    "Kyocera", Some("https://www.kyoceradocumentsolutions.com/"), [], [0x0482], ["kyocera"], [];
    "DYMO", None, [], [0x0922], ["dymo"], [];

    // What is plugged in.
    "Logitech", Some("https://support.logi.com/"), [], [0x046d], ["logitech", "logi"], [];
    "Razer", Some("https://mysupport.razer.com/"), [0x1a58], [0x1532], ["razer"], [];
    "Corsair", Some("https://www.corsair.com/us/en/s/downloads"), [], [0x1b1c], ["corsair"], ["corsair", "force mp"];
    "Elgato", Some("https://www.elgato.com/us/en/s/downloads"), [0x1cfa], [0x0fd9], ["elgato"], [];
    "SteelSeries", None, [], [0x1038], ["steelseries"], [];
    "Jabra", Some("https://www.jabra.com/support"), [], [0x0b0e], ["jabra", "gn netcom", "gn audio"], [];
    "Wacom", Some("https://www.wacom.com/en-us/support/product-support/drivers"), [], [0x056a], ["wacom"], [];
    "NZXT", Some("https://support.nzxt.com/"), [], [0x1e71], ["nzxt"], [];
    "Turtle Beach", Some("https://support.turtlebeach.com/"), [], [0x10f5], ["turtle beach"], [];
    "Poly", Some("https://support.hp.com/us-en/poly"), [], [0x047f], ["plantronics", "poly"], [];
    "EPOS", Some("https://www.eposaudio.com/en/support"), [], [0x1395], ["epos"], [];
    "Focusrite", None, [], [0x1235], ["focusrite", "novation"], [];
    "PreSonus", None, [], [0x194f], ["presonus"], [];
    "RODE", None, [], [0x19f7], ["rode", "røde"], [];
    "Shure", Some("https://www.shure.com/en-US/support"), [], [0x14ed], ["shure"], [];
    "Yamaha", Some("https://usa.yamaha.com/support/"), [], [0x0499], ["yamaha"], [];
    "DisplayLink", Some("https://www.synaptics.com/products/displaylink-graphics/downloads"), [], [0x17e9], ["displaylink"], [];
    "3Dconnexion", None, [], [0x256f], ["3dconnexion"], [];
    "Yubico", Some("https://support.yubico.com/"), [], [0x1050], ["yubico"], [];
    "Garmin", None, [], [0x091e], ["garmin"], [];
    "8BitDo", Some("https://support.8bitdo.com/"), [], [0x2dc8], ["8bitdo"], [];
    "TP-Link", Some("https://www.tp-link.com/support/download/"), [], [0x2357], ["tp-link"], [];
    "Sony", None, [0x104d], [0x054c], ["sony"], [];
    "Nintendo", None, [], [0x057e], ["nintendo"], [];
    "Valve", None, [], [0x28de], ["valve"], [];
];

pub fn by_pci(number: u16) -> Option<&'static Maker> {
    MAKERS.iter().find(|m| m.pci.contains(&number))
}

pub fn by_usb(number: u16) -> Option<&'static Maker> {
    MAKERS.iter().find(|m| m.usb.contains(&number))
}

/// By the name on a mainboard or in a driver. The whole first word counts:
/// "HP" is one, "HPE" is somebody else.
pub fn by_name(name: &str) -> Option<&'static Maker> {
    let name = name.trim().to_lowercase();
    let begins = |start: &&str| {
        name.strip_prefix(*start)
            .is_some_and(|rest| !rest.starts_with(char::is_alphanumeric))
    };
    MAKERS.iter().find(|m| m.names.iter().any(begins))
}

pub fn by_drive(model: &str) -> Option<&'static Maker> {
    let model = model.trim().to_lowercase();
    let begins = |start: &&str| match start.strip_suffix('#') {
        Some(start) => model
            .strip_prefix(start)
            .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit())),
        None => model.starts_with(*start),
    };
    MAKERS.iter().find(|m| m.drives.iter().any(begins))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_number_and_name_leads_to_one_maker() {
        for maker in MAKERS {
            let same = |found: Option<&Maker>| found.is_some_and(|f| f.name == maker.name);
            assert!(maker.pci.iter().all(|n| same(by_pci(*n))), "{}", maker.name);
            assert!(maker.usb.iter().all(|n| same(by_usb(*n))), "{}", maker.name);
            assert!(
                maker.names.iter().all(|n| same(by_name(n))),
                "{}",
                maker.name
            );
        }
    }

    #[test]
    fn pages_are_https_and_say_nothing_about_the_owner() {
        for page in MAKERS.iter().filter_map(|m| m.page) {
            assert!(page.starts_with("https://"), "{page}");
            assert!(!page.contains(['?', '#']), "{page}");
        }
    }

    #[test]
    fn drives_are_known_by_the_names_makers_give_them() {
        let maker = |model| by_drive(model).map(|m| m.name);
        assert_eq!(maker("CT9999EXAMPLE"), Some("Crucial"));
        assert_eq!(maker("WDC WD99EXAMPLE"), Some("Western Digital"));
        assert_eq!(maker("ST2000DM008-2FR102"), Some("Seagate"));
        assert_eq!(maker("Samsung SSD 990 PRO 2TB"), Some("Samsung"));
        assert_eq!(maker("Storage Device"), None);
        assert_eq!(maker("Ctrl"), None);
    }

    #[test]
    fn a_name_counts_as_a_whole_word() {
        assert_eq!(by_name("HP Inc.").map(|m| m.name), Some("HP"));
        assert_eq!(
            by_name("Micro-Star INT'L CO., LTD.").map(|m| m.name),
            Some("MSI")
        );
        let asus = by_name("ASUSTeK COMPUTER INC.");
        assert_eq!(asus.map(|m| m.name), Some("ASUS"));
        assert!(by_name("HPE").is_none());
        assert!(by_name("(Standard USB Host Controller)").is_none());
        assert!(by_name("").is_none());
    }
}
