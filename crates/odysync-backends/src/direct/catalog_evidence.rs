//! The catalog against what was read from the publishers' real installers.
//!
//! `examples/catalog_tool` writes one evidence file per entry in CI. These
//! tests refuse an entry that has none, or whose evidence says otherwise.

use std::collections::BTreeSet;
use std::path::Path;

use super::catalog::{self, Catalog, InstallerKind, Scope, Technology};
use super::sources;

#[path = "../../examples/catalog_tool/draft.rs"]
mod draft;
#[path = "../../examples/catalog_tool/evidence.rs"]
mod evidence;
#[path = "../../examples/catalog_tool/inspect.rs"]
mod inspect;

use evidence::{Evidence, FileEvidence};

/// Entries from before evidence was kept. Their signers were read by hand.
/// Only ever gets shorter: `catalog_tool prove <id>` in CI, then remove it.
const BEFORE_EVIDENCE: [&str; 15] = [
    "notepad-plus-plus",
    "git",
    "github-cli",
    "telegram-desktop",
    "keepassxc",
    "obs-studio",
    "audacity",
    "handbrake",
    "winmerge",
    "localsend",
    "rustdesk",
    "vscode",
    "nodejs",
    "powershell",
    "shotcut",
];

const DRAFTS: &str = include_str!("../../catalog/drafts.json");

#[test]
fn every_entry_is_proven_by_its_evidence() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("catalog/evidence");
    let catalog = Catalog::embedded();
    let mut wrong = Vec::new();
    for entry in &catalog.apps {
        let old = BEFORE_EVIDENCE.contains(&entry.id.as_str());
        match std::fs::read_to_string(dir.join(format!("{}.json", entry.id))) {
            Err(_) if old => {}
            Err(e) => wrong.push(format!("{}: no evidence ({e})", entry.id)),
            Ok(_) if old => wrong.push(format!(
                "{}: has evidence now, take it off BEFORE_EVIDENCE",
                entry.id
            )),
            Ok(text) => match serde_json::from_str::<Evidence>(&text) {
                Err(e) => wrong.push(format!("{}: {e}", entry.id)),
                Ok(found) => wrong.extend(
                    evidence::problems(entry, &found)
                        .into_iter()
                        .map(|p| format!("{}: {p}", entry.id)),
                ),
            },
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn drafts_are_complete_entries_that_nobody_ships_yet() {
    let drafts: Catalog = serde_json::from_str(DRAFTS).expect("drafts parse as a catalog");
    let shipped = Catalog::embedded();
    let ids: serde_json::Value =
        serde_json::from_str(include_str!("../../catalog/winget-ids.json")).unwrap();
    let mut seen = BTreeSet::new();
    for entry in &drafts.apps {
        assert!(seen.insert(&entry.id), "{} is drafted twice", entry.id);
        assert!(shipped.find(&entry.id).is_none(), "{} ships", entry.id);
        assert!(ids.get(&entry.id).is_some(), "{}: no winget id", entry.id);
        assert_eq!(entry.signer, draft::UNPROVEN_SIGNER, "{}", entry.id);
        assert!(!evidence::targets(entry).is_empty(), "{}", entry.id);
        regex::Regex::new(&entry.matcher.display_name).unwrap();
        if entry.installer == InstallerKind::Msi {
            assert!(!entry.processes.is_empty(), "{}: processes", entry.id);
        }
    }
    // The placeholder must never pass for a publisher.
    for entry in &shipped.apps {
        assert_ne!(entry.signer, draft::UNPROVEN_SIGNER, "{}", entry.id);
        assert!(ids.get(&entry.id).is_some(), "{}: no winget id", entry.id);
    }
}

/// The names are the ones the publishers' installers and winget record.
#[test]
fn new_entries_recognise_real_names_and_nothing_beside_them() {
    use Technology::{Burn, Inno, Msi, Other};
    let all = catalog::with_drafts();
    let cases = [
        ("Slack", "Slack Technologies Inc.", Other, "slack"),
        // For everybody, from a package that Slack no longer hands out.
        ("Slack (Machine - MSI)", "Slack Technologies Inc.", Msi, ""),
        (
            "PowerToys (Preview) x64",
            "Microsoft Corporation",
            Burn,
            "powertoys",
        ),
        (
            "PowerToys (Preview) ARM64",
            "Microsoft Corporation",
            Burn,
            "powertoys",
        ),
        ("PowerToys Run Plugin", "Somebody", Burn, ""),
        ("calibre 64bit", "Kovid Goyal", Msi, "calibre"),
        ("calibre-web", "Kovid Goyal", Msi, ""),
        ("Proton VPN", "Proton AG", Inno, "proton-vpn"),
        ("Proton VPN TUN", "Proton AG", Inno, ""),
        ("draw.io 33.0.6", "JGraph", Other, "drawio"),
        // The same program from its Windows Installer package.
        ("draw.io 33.0.6", "JGraph", Msi, ""),
        (
            "ONLYOFFICE 9.4.0 (x64)",
            "Ascensio System SIA",
            Inno,
            "onlyoffice",
        ),
        ("ONLYOFFICE Docs", "Ascensio System SIA", Inno, ""),
        ("Joplin 3.7.27", "Laurent Cozic", Other, "joplin"),
        ("MuseScore Studio 4", "MuseScore Limited", Msi, "musescore"),
        ("MuseScore 3", "MuseScore Limited", Msi, ""),
        ("Arduino IDE 2.3.8", "Arduino SA", Other, ""),
        ("Cryptomator", "Skymatic GmbH", Msi, "cryptomator"),
        ("PDFsam Basic", "Sober Lemur S.r.l.", Msi, "pdfsam"),
        ("PDFsam Visual", "Sober Lemur S.r.l.", Msi, ""),
        ("Raspberry Pi Imager", "Raspberry Pi Ltd", Inno, ""),
        ("VLC media player", "VideoLAN", Other, "vlc"),
        (
            "LibreOffice 26.8.4.1",
            "The Document Foundation",
            Msi,
            "libreoffice",
        ),
        (
            "LibreOffice 26.8 Help Pack (German)",
            "The Document Foundation",
            Msi,
            "",
        ),
        ("GIMP 3.2.8", "The GIMP Team", Inno, "gimp"),
        ("GIMP 2.10.38", "The GIMP Team", Inno, ""),
        ("PuTTY release 0.85 (64-bit)", "Simon Tatham", Msi, "putty"),
        ("Signal 8.39.3", "Signal Messenger, LLC", Other, "signal"),
        ("Signal Beta 8.40.0", "Signal Messenger, LLC", Other, ""),
        ("Notion 7.48.0", "Notion Labs, Inc", Other, "notion"),
        (
            "Wireshark 5.0.1 x64",
            "The Wireshark developer community, https://www.wireshark.org",
            Other,
            "wireshark",
        ),
        ("Krita (x64) 6.0.5", "Krita Foundation", Other, "krita"),
        (
            "Go Programming Language amd64 go1.27.5",
            "https://go.dev",
            Msi,
            "go",
        ),
        (
            "Zoom Workplace (64-bit)",
            "Zoom Communications, Inc.",
            Msi,
            "zoom",
        ),
        ("Zoom Outlook Plugin", "Zoom Communications, Inc.", Msi, ""),
        ("Vivaldi", "Vivaldi Technologies AS.", Other, "vivaldi"),
        (
            "Zotero",
            "Corporation for Digital Scholarship",
            Other,
            "zotero",
        ),
        ("Bruno 4.4.0", "Anoop M D", Other, "bruno"),
        (
            "Moonlight Game Streaming Client",
            "Moonlight Game Streaming Project",
            Burn,
            "moonlight",
        ),
        ("Mattermost", "Mattermost, Inc.", Msi, "mattermost"),
        // As real installs of 2026-12-29 registered them.
        ("WizTree v4.35", "Antibody Software", Inno, "wiztree"),
        ("CPUID CPU-Z 3.02.1", "CPUID, Inc.", Inno, "cpu-z"),
        ("CPUID CPU-Z MSI 2.19", "CPUID, Inc.", Inno, ""),
        ("CPUID HWMonitor 1.69", "CPUID, Inc.", Inno, "hwmonitor"),
        ("CPUID HWMonitorPro 1.55", "CPUID, Inc.", Inno, ""),
        ("XnView MP (x64)", "Gougelet Pierre-e", Inno, "xnview-mp"),
        ("XnView 2.52", "Gougelet Pierre-e", Inno, ""),
        ("Mp3tag v3.37.2", "Florian Heidenreich", Other, "mp3tag"),
        ("MediaInfo 26.12", "MediaArea.net", Other, "mediainfo"),
        ("Kdenlive", "KDE e.V.", Other, "kdenlive"),
        ("Todoist 9.37.0", "Doist", Other, "todoist"),
        ("Canva", "Canva Pty Ltd", Other, "canva"),
        (
            "Streamlabs Desktop 1.22.6",
            "General Workings, Inc.",
            Other,
            "streamlabs-desktop",
        ),
        ("Tuta 377.261215.0", "Tutao GmbH", Other, "tuta"),
        ("Simplenote 2.27.3", "Automattic, Inc.", Other, "simplenote"),
        ("Logseq 2.0.4", "Logseq", Other, "logseq"),
        ("PrusaSlicer", "Prusa Research s.r.o.", Inno, "prusaslicer"),
        (
            "TeamSpeak 3 Client",
            "TeamSpeak Systems GmbH",
            Other,
            "teamspeak3",
        ),
        ("TeamSpeak", "TeamSpeak", Other, ""),
        ("Plex", "Plex, Inc.", Other, "plex"),
        ("Plex Media Server", "Plex, Inc.", Other, ""),
        (
            "FastStone Image Viewer 8.5",
            "FastStone Corporation",
            Other,
            "faststone-viewer",
        ),
        ("FastStone Capture 11.2", "FastStone Corporation", Other, ""),
        ("Modrinth App", "ModrinthApp", Other, "modrinth"),
        (
            "Beekeeper Studio 6.3.7",
            "Beekeeper Studio Team",
            Other,
            "beekeeper-studio",
        ),
        ("MongoDB Compass", "MongoDB Inc", Msi, "mongodb-compass"),
        ("MongoDB Compass Readonly", "MongoDB Inc", Msi, ""),
        ("Bambu Studio", "BambuLab", Other, "bambu-studio"),
        ("OrcaSlicer", "SoftFever", Other, "orcaslicer"),
        (
            "OpenShot Video Editor 4.3.0",
            "OpenShot Studios, LLC",
            Inno,
            "openshot",
        ),
        (
            "Yubico Authenticator",
            "Yubico AB",
            Msi,
            "yubico-authenticator",
        ),
        ("Trezor Suite 26.12.1", "SatoshiLabs", Other, "trezor-suite"),
        ("Podman Desktop 1.31.0", "Red Hat", Other, "podman-desktop"),
        ("Zed", "Zed Industries", Inno, "zed"),
        (
            "Rocket.Chat 4.20.0",
            "Rocket.Chat Support",
            Other,
            "rocket-chat",
        ),
        ("Git LFS version 3.8.1", "GitHub, Inc.", Inno, "git-lfs"),
        (
            "Microsoft Azure CLI (64-bit)",
            "Microsoft Corporation",
            Msi,
            "azure-cli",
        ),
        (
            "Microsoft Azure Storage Explorer version 1.48.0",
            "Microsoft Corporation",
            Inno,
            "azure-storage-explorer",
        ),
        ("HeidiSQL 12.23.0.7453", "Ansgar Becker", Inno, "heidisql"),
        ("Anki", "Anki Software LLC", Msi, "anki"),
        // As real installs of 2026-12-29 registered them.
        ("XnConvert (x64)", "Pierre-e Gougelet", Inno, "xnconvert"),
        (
            "FastStone Photo Resizer 4.5",
            "FastStone Corporation",
            Other,
            "faststone-resizer",
        ),
        (
            "MusicBrainz Picard",
            "MusicBrainz",
            Other,
            "musicbrainz-picard",
        ),
        ("AusweisApp", "Governikus Service GmbH", Msi, "ausweisapp"),
        ("AusweisApp", "Governikus GmbH & Co. KG", Msi, "ausweisapp"),
        ("Vortex", "Black Tree Gaming Ltd.", Other, "vortex"),
        ("NAPS2", "NAPS2 Software", Inno, "naps2"),
        // As real installs of 2027-01-02 registered them.
        ("Anytype 0.58.0", "Any Association", Other, "anytype"),
        ("AppFlowy", "AppFlowy-IO", Inno, "appflowy"),
        (
            "ElegooSlicer 1.5.3.5",
            "Shenzhen Elegoo Technology Co.,Ltd",
            Other,
            "elegoo-slicer",
        ),
        ("Jan", "Menlo Research Pte. Ltd.", Other, "jan"),
        ("Jan", "Somebody", Other, ""),
        ("KopiaUI 0.23.1", "Kopia Authors", Other, "kopia-ui"),
        (
            "Standard Notes 3.203.0",
            "Standard Notes",
            Other,
            "standard-notes",
        ),
        ("Yaak", "Yaak", Other, "yaak"),
        (
            "Revo Uninstaller 2.7.5",
            "VS Revo Group, Ltd.",
            Inno,
            "revo-uninstaller",
        ),
        (
            "Revo Uninstaller Pro 5.5.6",
            "VS Revo Group, Ltd.",
            Inno,
            "",
        ),
        ("Cyberduck", "iterate GmbH", Burn, "cyberduck"),
        (
            "Notion Calendar 1.144.0",
            "Notion Labs, Inc.",
            Other,
            "notion-calendar",
        ),
        ("Beeper 4.3.462", "Automattic, Inc.", Other, "beeper"),
        ("ente 2.0.1", "Ente", Other, "ente-photos"),
        ("Ente Auth version 4.4.27+1158", "ente", Inno, ""),
        ("Thorium 3.5.1", "EDRLab", Other, "thorium-reader"),
        // A browser of the same name.
        ("Thorium", "The Chromium Authors", Other, ""),
        (
            "PDF-XChange Editor",
            "PDF-XChange Co Ltd.",
            Msi,
            "pdf-xchange-editor",
        ),
        ("PDF-XChange Editor Plus", "PDF-XChange Co Ltd.", Msi, ""),
        ("PDFgear 3.0.2", "PDFgear", Inno, "pdfgear"),
        (
            "Pale Moon 35.1.1 (x64 en-US)",
            "Moonchild Productions",
            Other,
            "pale-moon",
        ),
        ("PicPick", "NGWIN", Other, "picpick"),
        (
            "XMedia Recode 64bit",
            "XMedia Recode 64bit",
            Inno,
            "xmedia-recode",
        ),
        (
            "Portfolio Performance",
            "Andreas Buchen",
            Other,
            "portfolio-performance",
        ),
        ("Session 1.19.2", "Session Foundation", Other, "session"),
        ("Session Manager 2.0", "Somebody", Other, ""),
    ];
    for (name, publisher, technology, wanted) in cases {
        let app = catalog::InstalledApp {
            display_name: name.into(),
            display_version: None,
            publisher: Some(publisher.into()),
            scope: Scope::Machine,
            arch: "x64",
            technology,
            install_dir: None,
            uninstall: None,
        };
        let found: Vec<&str> = all
            .apps
            .iter()
            .filter(|entry| entry.matches(&app))
            .map(|entry| entry.id.as_str())
            .collect();
        let wanted: Vec<&str> = Some(wanted)
            .filter(|id| !id.is_empty())
            .into_iter()
            .collect();
        assert_eq!(found, wanted, "{name}");
    }
}

fn good_evidence() -> Evidence {
    let file = |arch: &str, name: &str| FileEvidence {
        scope: "machine".into(),
        arch: arch.into(),
        url: format!("https://github.com/cli/cli/releases/download/v2.96.0/{name}"),
        size_bytes: 1,
        sha256: "a".repeat(64),
        hash_confirmed_by: vec!["publisher".into()],
        signer_subject: r#"CN="GitHub, Inc.", O="GitHub, Inc.", C=US"#.into(),
        kind: "msi".into(),
        file_version: Some("2.96.0".into()),
        product_name: Some("GitHub CLI".into()),
    };
    Evidence {
        schema: evidence::SCHEMA,
        id: "github-cli".into(),
        version: "2.96.0".into(),
        checked_at: "2026-12-22T12:00:00Z".into(),
        run: "https://github.com/x/y/actions/runs/1".into(),
        files: vec![
            file("x64", "gh_2.96.0_windows_amd64.msi"),
            file("x86", "gh_2.96.0_windows_386.msi"),
            file("arm64", "gh_2.96.0_windows_arm64.msi"),
        ],
    }
}

#[test]
fn evidence_that_says_something_else_is_refused() {
    let catalog = Catalog::embedded();
    let entry = catalog.find("github-cli").unwrap();
    assert_eq!(
        evidence::problems(entry, &good_evidence()),
        Vec::<String>::new()
    );

    type Change = fn(&mut Evidence);
    let changes: [(&str, Change); 8] = [
        ("signed by", |e| {
            e.files[0].signer_subject = "CN=Somebody Else, C=US".into()
        }),
        ("the file is", |e| e.files[0].kind = "nsis".into()),
        ("never read", |e| {
            e.files.pop();
        }),
        ("not the publisher's", |e| {
            e.files[0].url = "https://github.com/evil/cli/releases/download/v1/x.msi".into()
        }),
        ("calls itself", |e| {
            e.files[0].product_name = Some("Another Program".into())
        }),
        ("belongs to", |e| e.id = "git".into()),
        ("CI run", |e| e.run = "my own computer".into()),
        ("no usable hash", |e| e.files[0].sha256 = "abc".into()),
    ];
    for (expected, change) in changes {
        let mut changed = good_evidence();
        change(&mut changed);
        let found = evidence::problems(entry, &changed);
        assert_eq!(found.len(), 1, "{expected}: {found:?}");
        assert!(found[0].contains(expected), "{found:?}");
    }
}

/// Microsoft signs .NET under a name that says nothing about Microsoft.
#[test]
fn dotnet_from_another_organisation_is_refused() {
    let catalog = Catalog::embedded();
    let entry = catalog.find("dotnet-desktop").unwrap();
    let text = include_str!("../../catalog/evidence/dotnet-desktop.json");
    let mut found: Evidence = serde_json::from_str(text).unwrap();
    assert_eq!(evidence::problems(entry, &found), Vec::<String>::new());
    found.files[1].signer_subject = "CN=.NET, O=Somebody Else, C=US".into();
    let problems = evidence::problems(entry, &found);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("signed by"), "{problems:?}");
}

/// Shortened from Greenshot's manifest for 1.3.328, as winget publishes it.
const GREENSHOT: &str = "# Created with YamlCreate.ps1\r
PackageIdentifier: Greenshot.Greenshot\r
PackageVersion: 1.3.328\r
InstallerType: inno\r
FileExtensions:\r
- greenshot\r
ProductCode: Greenshot_is1\r
Installers:\r
- Architecture: x86\r
  Scope: user\r
  InstallerUrl: https://github.com/greenshot/greenshot/releases/download/v1.3.328/Greenshot-INSTALLER-1.3.328-RELEASE.exe\r
  InstallerSha256: 5D6EC298FB30C010351C100D85DEC0FA6F2188833F2BC8EDF594D785D9AA478A\r
  InstallerSwitches:\r
    Custom: /CURRENTUSER\r
- Architecture: x86\r
  Scope: machine\r
  InstallerUrl: https://github.com/greenshot/greenshot/releases/download/v1.3.328/Greenshot-INSTALLER-1.3.328-RELEASE.exe\r
  InstallerSha256: 5D6EC298FB30C010351C100D85DEC0FA6F2188833F2BC8EDF594D785D9AA478A\r
  InstallerSwitches:\r
    Custom: /ALLUSERS\r
ManifestType: installer\r
";

/// Shortened from CMake's manifest for 4.5.2: a portable archive beside the
/// package, with lists nested inside the list of installers.
const CMAKE: &str = "PackageIdentifier: Kitware.CMake
Installers:
- Architecture: x64
  InstallerType: zip
  NestedInstallerFiles:
  - RelativeFilePath: cmake-4.5.2-windows-x86_64/bin/cmake-gui.exe
    PortableCommandAlias: cmake-gui
  InstallerUrl: https://github.com/Kitware/CMake/releases/download/v4.5.2/cmake-4.5.2-windows-x86_64.zip
- InstallerLocale: en-US
  Architecture: x64
  InstallerType: wix
  Scope: machine
  InstallerUrl: https://github.com/Kitware/CMake/releases/download/v4.5.2/cmake-4.5.2-windows-x86_64.msi
  InstallerSwitches:
    InstallLocation: INSTALL_ROOT=\"<INSTALLPATH>\"
    Custom: ADD_CMAKE_TO_PATH=System
  ProductCode: '{24B8B708-6E0A-4982-A7E8-F3A322F4E085}'
  AppsAndFeaturesEntries:
  - DisplayVersion: 4.5.2
    ProductCode: '{00000000-0000-0000-0000-000000000000}'
ManifestType: installer
";

#[test]
fn a_manifest_lists_each_installer_with_what_it_inherits() {
    let found = draft::installers(GREENSHOT);
    assert_eq!(found.len(), 2);
    assert_eq!(found[0]["InstallerType"], "inno", "inherited");
    assert_eq!(found[0]["Custom"], "/CURRENTUSER");
    assert_eq!(found[1]["Custom"], "/ALLUSERS");

    let found = draft::installers(CMAKE);
    assert_eq!(found.len(), 2, "nested lists are not installers");
    assert_eq!(
        found[1]["ProductCode"], "{24B8B708-6E0A-4982-A7E8-F3A322F4E085}",
        "its own, not a nested one"
    );
}

#[test]
fn a_draft_is_an_entry_the_catalog_can_read() {
    let locale = "PackageName: Greenshot\nPackageUrl: https://getgreenshot.org/\n";
    let (entry, notes) = draft::entry_from_manifest("greenshot", GREENSHOT, locale).unwrap();
    assert!(notes.is_empty(), "{notes:?}");
    let entry: catalog::CatalogApp = serde_json::from_value(entry).unwrap();
    assert_eq!(entry.signer, draft::UNPROVEN_SIGNER);
    assert_eq!(entry.scope_args["user"], ["/CURRENTUSER"]);
    assert_eq!(entry.scope_args["machine"], ["/ALLUSERS"]);
    let catalog::Source::Github {
        repo,
        tag,
        assets,
        user_assets,
        ..
    } = &entry.source
    else {
        panic!("a GitHub release");
    };
    assert_eq!(repo, "greenshot/greenshot");
    assert!(user_assets.is_empty(), "one file for both scopes");
    // The patterns fit the next release too, and nothing else.
    assert_eq!(
        catalog::version_from_tag(tag, "v1.4.0").as_deref(),
        Some("1.4.0")
    );
    assert_eq!(catalog::version_from_tag(tag, "v1.4.0-rc1"), None);
    let file = regex::Regex::new(&assets["x86"]).unwrap();
    assert!(file.is_match("Greenshot-INSTALLER-1.4.0-RELEASE.exe"));
    assert!(!file.is_match("Greenshot-INSTALLER-1.4.0-RELEASE.exe.sig"));
}

#[test]
fn what_the_catalog_cannot_run_is_said_not_drafted() {
    let locale = "PackageName: CMake\nPackageUrl: https://cmake.org/\n";
    let (entry, notes) = draft::entry_from_manifest("cmake", CMAKE, locale).unwrap();
    assert_eq!(entry["installer"], "msi");
    let notes = notes.join("\n");
    assert!(notes.contains("skipped a zip installer"), "{notes}");
    assert!(notes.contains("ADD_CMAKE_TO_PATH"), "{notes}");

    let only_exe = GREENSHOT.replace("inno", "exe");
    let error = draft::entry_from_manifest("x", &only_exe, locale).unwrap_err();
    assert!(error.contains("nothing the catalog can use"), "{error}");
}

#[test]
fn tags_with_a_path_in_them_are_understood() {
    let url = "https://github.com/windirstat/windirstat/releases/download/release/v2.9.3/WinDirStat-x64.msi";
    let (repo, tag, file) = draft::github_asset(url).unwrap();
    assert_eq!(
        (repo.as_str(), tag.as_str(), file.as_str()),
        (
            "windirstat/windirstat",
            "release/v2.9.3",
            "WinDirStat-x64.msi"
        )
    );
    let pattern = draft::tag_pattern(&tag).unwrap();
    assert_eq!(
        catalog::version_from_tag(&pattern, "release/v2.10.0").as_deref(),
        Some("2.10.0")
    );
    assert_eq!(draft::github_asset("https://example.org/x.msi"), None);
}

#[test]
fn the_kind_of_an_installer_is_read_from_the_file() {
    let kind = |bytes: &[u8]| inspect::kind_of(bytes).unwrap();
    assert_eq!(kind(b""), "other");
    assert_eq!(kind(b"MZ just a program"), "other");
    assert_eq!(
        kind(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1, 0]),
        "msi"
    );
    assert_eq!(kind(b"MZ ... .wixburn ... Nullsoft.NSIS.exehead"), "burn");

    // Across the border between two pieces, and far into the file.
    for at in [65_530usize, 65_536, 200_000] {
        let mut file = vec![0u8; at];
        file[..2].copy_from_slice(b"MZ");
        file.extend_from_slice(b"JR.Inno.Setup");
        file.extend_from_slice(b"Nullsoft.NSIS.exehead");
        assert_eq!(kind(&file), "inno", "at {at}");
    }
}
