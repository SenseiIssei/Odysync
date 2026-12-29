# Working on the catalog

What ships is `src/direct/catalog.json`. Everything in this folder is for the
people who maintain it and never reaches the app.

| File | What |
|---|---|
| `drafts.json` | Proposed entries whose signer nobody has read yet (`UNPROVEN`). |
| `evidence/<id>.json` | What CI read from an entry's real installers. |
| `winget-ids.json` | Catalog id to winget id, for a second opinion on version and hash. `null`: winget does not have it. |

## Adding an app

1. `cargo run -p odysync-backends --example catalog_tool -- draft <winget-id>`
   proposes an entry. It downloads no installer. With `<winget-id>@<version>`
   it does not need GitHub's API either. Look at every note it prints, then put
   the entry into `drafts.json` and its winget id into `winget-ids.json`.
2. CI runs `catalog_tool prove --drafts`. It downloads each installer, compares
   its hash, reads its signature, kind, version and name, and deletes it again.
   Nothing is run. An unsigned installer ends here.
   `installs.yml` installs every draft for real, prints how Windows lists it
   and fails if the draft does not recognise it.
3. A person checks that the signer is the publisher, moves
   `<id>.entry.json` from the CI artifact into `catalog.json`, puts
   `<id>.json` into `evidence/`, and takes the draft out.
4. `cargo test -p odysync-backends --lib catalog` refuses an entry without
   evidence, or with evidence that says something else.

A signer whose name anybody could use, such as `.NET`, needs the organisation
from the same certificate in `signer_organization`.

Not every publisher uses GitHub. `text` reads the version from any page of the
publisher: a list of files, an update feed, a line of text. The address of the
installer is made from it, and `checksum` says where its hash is. `mozilla`,
`chrome`, `dotnet-desktop` and
`latest` (one address for whatever is newest) are explained in
`src/direct/sources.rs`; `draft` does not propose them. An installer of kind
`exe` names all of its switches in `extra_args`. `updaters` are parts of the
path of a program's own updater: while it runs, Odysync installs nothing.
Named groups in `display_name` say what the name tells about an install:
`arch`, `lang` and, for programs that live side by side, `line`.

An installer that needs a different switch for one user and for everybody gets
`scope_args`. An empty `hash_confirmed_by` means that nobody publishes a hash
and the signature is the only proof.

`catalog_tool check` resolves every entry and says where winget is ahead.
With `--drafts` it does the same for the drafts.
`catalog_tool inspect <file>` reads a file that is already on the machine.

## Holes that are being exploited

`exploited` in an entry names a CVE from CISA's list of known exploited
vulnerabilities and the version that closes it. It goes in only when the
publisher itself says both, and `source` is that page. `from` is the first
version of a line that got its own fix. `exploited_checked` at the top of the
catalog is the date of the list it was last compared with; do that before every
release. Similar names are not enough: ONLYOFFICE Workspace, MongoDB Server and
.NET Framework are on the list and are not the programs in the catalog.

## Looked at and left out

Read on 2026-12-24, 2026-12-28 and 2026-12-29 from the publishers' own files and winget's manifests. A
reason that no longer holds is a reason to look again.

| App | Why not |
|---|---|
| 7-Zip, MPC-HC, Jellyfin Media Player | The installer is not signed. |
| ShareX | Signed only recently, by a person nothing on the project's side names. |
| Mumble, Transmission, Rainmeter, Heroic, Ditto, Flameshot | Signed by SignPath Foundation, which signs for many projects. The signature does not say whose program it is. |
| Bitwarden | The installer is a small loader that fetches the program itself. What it fetches would be out of our sight. |
| TeamViewer | Its service always runs from the program's folder, so an update would always be refused. |
| AnyDesk | Its silent switch wants the folder as one quoted argument, which we cannot hand over yet. |
| Spotify | Its installer refuses administrator rights, and the program updates itself. |
| Logi Options+ | Signed by Logitech Inc, but neither the file at the fixed address nor Logitech's pages name the current version. |
| Brother iPrint&Scan | Signed by Brother Industries, Ltd., but we found no page of Brother's that names the version. Only winget does. |
| Corsair iCUE | The installer is a loader of 3 MB with a number of its own (1.22.16 for 5.54.46). |
| Discord, GitHub Desktop, Docker Desktop | The file at the fixed address names no version. |
| Adobe Reader, Foxit | No source of ours reads the publisher's list of versions. |
| Python, Blender | Several lines live side by side, and Python records `3.14.6150.0` for 3.14.6. |
| WinRAR | One installer per language, and the page names versions without a dot. |
| VirtualBox | An `.exe` around a Windows Installer package, so it is recorded as another kind than it is. |
| Tailscale, Everything | Run all the time from their own folder, so an update would always be refused. |
| darktable, Playnite, Lively, QuickLook, Upscayl, nomacs, AutoHotkey, Rosalie's Mupen GUI | The installer is not signed. |
| Git Extensions, Stellarium, TeXstudio, Pandoc, OpenRCT2, Espanso | Signed by SignPath Foundation, see above. |
| Ledger Live, Mullvad, Element | The latest release on GitHub is not the desktop program for Windows. |
| Zulip | The installer on the web is a small loader. |
| SumatraPDF | Its own update file is behind its releases. |
| Temurin | Patch releases such as `21.0.13.1+2` are recorded as `21.0.13.102`, which the tag does not say. |
| Brave | Installs as `159.1.101.68`, the tag says `1.101.68`. |
| VeraCrypt | The usual installer has no silent switch we could prove. |
| FreeCAD | A new version is installed beside the old one. |
| WinSCP, KeePass | SourceForge hands out the installers. On a CI machine another file came than the publisher's checksum names, and some of its mirrors broke off. |
| REAPER | The silent installer says "cancelled" (1223) although it did install, so every update would look failed. |
| foobar2000 | Signed by Illustrate Ltd, the maker of dBpoweramp. We found no word from the author that it signs for them. |
| Typora | Release 1.14.8 records itself as 1.14.1. After such an update Odysync would call it failed and offer it again and again. |
| BleachBit | The page says 6.0.6, the installer calls itself 6.0.6.633. The page does not name the last part. |
| iMazing | A licence is for one major version, and the publisher's feed lists version 3 only, so an owner of version 2 would be moved off it. |
| MakeMKV, Proton Mail, Proton Authenticator, Total Commander | Their servers hand out whole files only, so the signer has not been read yet. A reason to look again. |
| Bandizip, Honeyview, PotPlayer, Lunacy, Ocenaudio, Free Download Manager, Garmin Express, FreeOffice | One fixed address without a version in it. Not tried as `latest`. |
| PeaZip, Bulk Crap Uninstaller, GnuCash, SeaMonkey, Twinkle Tray, RawTherapee, MarkText, PCSX2, DuckStation, mGBA, DOSBox Staging, Hydra, Steam ROM Manager, YouTube Music, Mod Organizer 2 | The installer is not signed. |
| Floorp, SABnzbd, Mudlet | Signed by SignPath Foundation, see above. |
| Duplicati, TightVNC, Sunshine | Come with a service that is likely to run all the time. Not tried. |
| Recuva, Speccy, FileZilla, CDBurnerXP, Geekbench | Their pages refuse automated visitors (403). We do not get around that. |
| CrystalDiskInfo, CrystalDiskMark | Handed out by SourceForge, see WinSCP. |
| Mixxx | Signed by a private person. We have not found the project naming them. |
| ScreenToGif | Signed by "N-Tech", which nothing we read ties to the author. |
| Lunar Client | Its feed names 3.4.9, winget has 3.7.28. |
| Creality Print | GitHub marks 7.3.3 as the latest, winget already has 8.0.0. |
| Unity Hub | Its feed now leads to a converter for the MSIX package. |
| KDE Connect | Its file name has no version and names the compiler, and winget's version once differed from the folder. |
| GeoGebra | The version is written `6-0-940-0` only, which our reader does not take. |
| Synology Drive Client | `4.2.1-20062` is recorded as `8.2.1.20062`, and no page says so. |
| Ente Auth | Shares its releases with the phone apps, so the latest one is often not the desktop program. |
| Betterbird | Versions such as `153.9.0esr-bb15`. What Windows records was not found out. |
| AIMP | The address winget has answers 404, and we found no other with the version in it. |
| Gpg4win | On a PC with a long PATH, the GnuPG inside it shows an error window even when silent, and waits for a click. Seen in a real install on 2026-12-29. |
| HWiNFO | Its download page asks automated visitors to prove that they are human. We do not get around that. |
| K-Lite Codec Pack, Kodi, digiKam, Subtitle Edit, Sigil, ImgBurn, Jitsi Meet, Ferdium, Avidemux, DevToys | The installer is not signed. |
| LibreWolf, MKVToolNix, Zen Browser, Prism Launcher, Zettlr | Signed by a signing service, another company or a private person. Whether the project itself names them was not looked into. |
| DuckDuckGo, Proton Pass, eM Client, 1Password | Only as MSIX, or winget knows only that. The catalog has no such kind. |
| paint.net, Voicemeeter, MSI Afterburner | The installer comes inside a ZIP. |
| UltiMaker Cura | Each version seems to get a folder of its own. Not tried. |
| TreeSize Free | The file at the fixed address calls itself 4.8.1.610, Windows lists 4.8.1. |
| Inkscape | The address of each installer has a part of its own that no page names in advance. |
| Scratch, TIDAL, Deezer, Evernote, LM Studio | The addresses we tried name no version. |
| Stremio | The new line 5 uses another kind of installer than 4, which most people still have. |
| CurseForge | Its feed names `0.224.1-10030`, which reads like a preview. |
| PDF24, NordPass, MEGAsync, pCloud, Elgato Stream Deck, NVDA | Likely to run all the time from their own folder, so an update would always be refused. Not tried. |
| Steam, Epic Games Launcher, GOG Galaxy, EA app, Ubisoft Connect, Battle.net, Opera, Figma, GitKraken, Mailspring, balenaEtcher | They keep themselves up to date, as far as we know. |
| Slack for everybody (MSI) | Slack's own interface names a package that answers 404. The entry covers the installer for one user. |
