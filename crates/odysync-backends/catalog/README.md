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

Read on 2026-12-24 and 2026-12-28 from the publishers' own files and winget's manifests. A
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
| Slack for everybody (MSI) | Slack's own interface names a package that answers 404. The entry covers the installer for one user. |
