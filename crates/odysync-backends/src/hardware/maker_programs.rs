//! The makers' own programs that bring drivers and firmware.
//!
//! Most makers let nobody else ask their lists for drivers. Their own program
//! may, so where there is one Odysync offers that: from winget, started when
//! the user asks for it, with the questions of its own setup.
//!
//! Only programs of which the maker itself says that they update drivers or
//! firmware. Each package was looked up in winget, and its download is on a
//! server of that maker.

use odysync_core::error::{Error, Result};
use serde::Serialize;

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct MakerProgram {
    /// The maker, by the name it has in the list of makers.
    #[serde(skip)]
    maker: &'static str,
    pub name: &'static str,
    /// Its id in winget.
    pub package: &'static str,
}

const fn program(maker: &'static str, name: &'static str, package: &'static str) -> MakerProgram {
    MakerProgram {
        maker,
        name,
        package,
    }
}

/// The programs of one maker stand next to each other.
#[rustfmt::skip]
static PROGRAMS: &[MakerProgram] = &[
    program("MSI", "MSI Center", "MSI.MSICenter"),
    program("ASUS", "Armoury Crate", "Asus.ArmouryCrate"),
    program("Dell", "Dell Command | Update", "Dell.CommandUpdate"),
    program("Dell", "Dell Display and Peripheral Manager", "Dell.DisplayAndPeripheralManager"),
    program("HP", "HP Support Assistant", "HP.SupportAssistant"),
    program("Lenovo", "Lenovo System Update", "Lenovo.SystemUpdate"),
    program("Lenovo", "Lenovo Dock Manager", "Lenovo.DockManager"),
    program("Fujitsu", "DeskUpdate", "FujitsuClientComputingLimited.DeskUpdate"),
    program("Intel", "Intel Driver & Support Assistant", "Intel.IntelDriverAndSupportAssistant"),
    program("Creative", "Creative App", "CreativeTechnology.CreativeApp"),
    program("Seagate", "SeaTools", "Seagate.SeaTools"),
    program("SanDisk", "SanDisk Dashboard", "SanDisk.Dashboard"),
    program("Crucial", "Crucial Storage Executive", "Crucial.StorageExecutive"),
    program("Kingston", "Kingston SSD Manager", "Kingston.SSDManager"),
    program("Epson", "Epson Software Updater", "EPSON.SoftwareUpdater"),
    program("Brother", "iPrint&Scan", "Brother.iPrintScan"),
    program("DYMO", "DYMO Connect", "DYMO.DYMOConnect"),
    program("Logitech", "Logi Options+", "Logitech.OptionsPlus"),
    program("Logitech", "Logitech G HUB", "Logitech.GHUB"),
    program("Logitech", "Logi Tune", "Logitech.LogiTune"),
    program("Razer", "Razer Synapse 4", "RazerInc.RazerInstaller.Synapse4"),
    program("Corsair", "iCUE", "Corsair.iCUE.5"),
    program("SteelSeries", "SteelSeries GG", "SteelSeries.GG"),
    program("Elgato", "Stream Deck", "Elgato.StreamDeck"),
    program("Elgato", "Camera Hub", "Elgato.CameraHub"),
    program("Elgato", "Wave Link", "Elgato.WaveLink"),
    program("NZXT", "NZXT CAM", "NZXT.CAM"),
    program("Turtle Beach", "Turtle Beach Audio Hub", "TurtleBeach.AudioHub"),
    program("8BitDo", "8BitDo Ultimate Software V2", "8BitDo.UltimateSoftwareV2"),
    program("Jabra", "Jabra Direct", "Jabra.Direct"),
    program("Poly", "Plantronics Hub", "Poly.PlantronicsHub"),
    program("EPOS", "EPOS Connect", "EPOS.EPOSConnect"),
    program("Focusrite", "Focusrite Control 2", "FocusriteAudioEngineeringLtd.FocusriteControl2"),
    program("Focusrite", "Focusrite Control", "FocusriteAudioEngineeringLtd.FocusriteControl"),
    program("PreSonus", "Universal Control", "PreSonus.UniversalControl"),
    program("RODE", "RODE Central", "RODE.RODECentral"),
    program("RODE", "RODECaster App", "RODE.RODECasterApp"),
    program("Shure", "Shure Update Utility", "Shure.UpdateUtility"),
    program("Yamaha", "Yamaha Steinberg USB Driver", "Yamaha.SteinbergUSBDriver"),
    program("DisplayLink", "DisplayLink Graphics", "DisplayLink.GraphicsDriver"),
    program("3Dconnexion", "3DxWare", "3Dconnexion.3DxWare.10"),
    program("Yubico", "Yubico Authenticator", "Yubico.Authenticator"),
    program("Garmin", "Garmin Express", "Garmin.Express"),
    program("Wacom", "Wacom Tablet", "Wacom.WacomTabletDriver"),
];

/// The setup is the maker's and waits for answers.
#[cfg(windows)]
const LIMIT: std::time::Duration = std::time::Duration::from_secs(60 * 60);

/// What `maker` offers, on Windows. Nothing elsewhere.
pub(super) fn of(maker: &str) -> &'static [MakerProgram] {
    if !cfg!(any(windows, test)) {
        return &[];
    }
    let Some(first) = PROGRAMS.iter().position(|p| p.maker == maker) else {
        return &[];
    };
    let count = PROGRAMS[first..]
        .iter()
        .take_while(|p| p.maker == maker)
        .count();
    &PROGRAMS[first..first + count]
}

/// What installing came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Setup {
    Done,
    /// It was there already, and there is nothing newer.
    AlreadyThere,
    Cancelled,
}

#[cfg(any(windows, test))]
fn args(package: &str) -> [&str; 9] {
    [
        "install",
        "--id",
        package,
        "--exact",
        "--source",
        "winget",
        // The setup shows itself, and its terms are for the user to accept.
        "--interactive",
        "--accept-source-agreements",
        // Only winget's own questions, which nobody would see.
        "--disable-interactivity",
    ]
}

/// Install one of the programs above. Any other package is refused.
#[cfg(windows)]
pub async fn install(package: &str) -> Result<Setup> {
    let Some(known) = PROGRAMS.iter().find(|p| p.package == package) else {
        return Err(Error::unavailable(
            "winget",
            "This is not a program of a hardware manufacturer that Odysync knows.",
        ));
    };
    let out = odysync_core::proc::run("winget", &args(known.package), LIMIT).await?;
    result(out.code).unwrap_or_else(|| {
        Err(Error::CommandFailed {
            command: format!("winget install --id {} --exact", known.package),
            code: out.code,
            stderr: crate::winget::describe_exit(out.code, &out.stderr, &out.stdout),
        })
    })
}

/// There is no winget here, and nothing that offers this.
#[cfg(not(windows))]
pub async fn install(_package: &str) -> Result<Setup> {
    Err(Error::unavailable(
        "winget",
        "winget only exists on Windows.",
    ))
}

/// `None` for a failure.
#[cfg(any(windows, test))]
fn result(code: i32) -> Option<Result<Setup>> {
    match code as u32 {
        0 | 0x8A150109 | 0x8A15010B => Some(Ok(Setup::Done)),
        // No applicable update, already installed, and the two of the setup.
        0x8A15002B | 0x8A150061 | 0x8A15010D | 0x8A15010E => Some(Ok(Setup::AlreadyThere)),
        0x8A15010C => Some(Ok(Setup::Cancelled)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hardware::makers;

    #[test]
    fn every_program_belongs_to_a_known_maker_and_is_found_there() {
        for p in PROGRAMS {
            let maker = makers::by_name(p.maker).expect(p.maker);
            assert_eq!(maker.name, p.maker);
            assert!(of(p.maker).contains(p), "{} is not together", p.maker);
            // It goes into a command line.
            let plain = |c: char| c.is_ascii_alphanumeric() || c == '.';
            assert!(p.package.contains('.') && p.package.chars().all(plain));
        }
        assert_eq!(of("Logitech").len(), 3);
        assert!(of("Realtek").is_empty());
    }

    #[tokio::test]
    async fn nothing_else_can_be_installed_this_way() {
        for package in [
            "Vendor.App",
            "--all",
            "",
            "intel.inteldriverandsupportassistant",
        ] {
            assert!(install(package).await.is_err(), "{package}");
        }
    }

    #[test]
    fn the_setup_asks_the_user_and_terms_are_not_accepted_for_them() {
        let args = args("Intel.IntelDriverAndSupportAssistant");
        assert!(args.contains(&"--interactive"));
        assert!(!args.contains(&"--silent"));
        assert!(!args.contains(&"--accept-package-agreements"));
    }

    #[test]
    fn being_there_already_and_being_cancelled_are_no_failures() {
        assert_eq!(result(0).unwrap().unwrap(), Setup::Done);
        assert_eq!(
            result(0x8A15002Bu32 as i32).unwrap().unwrap(),
            Setup::AlreadyThere
        );
        assert_eq!(
            result(0x8A15010Cu32 as i32).unwrap().unwrap(),
            Setup::Cancelled
        );
        assert!(result(1).is_none());
    }
}
