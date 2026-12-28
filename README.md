<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/banner-dark.svg">
  <source media="(prefers-color-scheme: light)" srcset="docs/assets/banner-light.svg">
  <img src="docs/assets/banner-dark.svg" alt="Odysync: safe software and driver updates for Windows, macOS and Linux" width="100%">
</picture>

<br>

**Updates your programs and drivers, clears junk files, and leaves the rest of your computer alone.**<br>
Free and open source, for Windows, macOS and Linux. No ads, no account, no telemetry.

**English** · [Deutsch](docs/readme/README.de.md) · [Español](docs/readme/README.es.md) · [Français](docs/readme/README.fr.md) · [Português](docs/readme/README.pt.md) · [Italiano](docs/readme/README.it.md) · [Nederlands](docs/readme/README.nl.md) · [Polski](docs/readme/README.pl.md) · [Čeština](docs/readme/README.cs.md) · [Русский](docs/readme/README.ru.md) · [Українська](docs/readme/README.uk.md) · [Türkçe](docs/readme/README.tr.md) · [العربية](docs/readme/README.ar.md) · [简体中文](docs/readme/README.zh.md) · [日本語](docs/readme/README.ja.md) · [한국어](docs/readme/README.ko.md) · [हिन्दी](docs/readme/README.hi.md) · [Bahasa Indonesia](docs/readme/README.id.md)

### [⬇ Download the latest release](https://github.com/SenseiIssei/Odysync/releases/latest)

Windows: `x64-setup.exe` · macOS (Apple Silicon): `.dmg` · Linux: `.deb`, `.rpm`, `.AppImage`<br>
<sub>Not code-signed yet, so Windows and macOS will warn you. [What that means and how to check the file](#the-warning-when-you-install-it)</sub>

[![CI](https://img.shields.io/github/actions/workflow/status/SenseiIssei/Odysync/rust.yml?branch=main&label=CI&logo=githubactions&logoColor=white)](https://github.com/SenseiIssei/Odysync/actions/workflows/rust.yml)
[![Release](https://img.shields.io/github/v/release/SenseiIssei/Odysync?logo=github&color=5a6ad8)](https://github.com/SenseiIssei/Odysync/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-5a6ad8)](LICENSE)

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/home-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="docs/screenshots/home-light.png">
  <img src="docs/screenshots/home-light.png" alt="Home in Odysync: three updates are ready and 7 GB can be cleared, with one button to take care of it" width="900">
</picture>

<sub>The start page, shown with invented data.</sub>

[Why](#why-odysync) · [Compared with others](#compared-with-others) · [Features](#features) · [Safety](#how-it-stays-safe) · [Install](#install) · [Command line](#command-line) · [Build](#build-from-source)

</div>

<br>

## Why Odysync

Most "PC optimizer" suites mix a few genuinely useful tools with features that only look busy (registry cleaners, RAM boosters, "internet speed-ups") and update drivers from their own repackaged databases. Odysync does the useful part, does it carefully, and leaves the rest out on purpose.

<table>
<tr>
<td colspan="2" valign="top">

### ✨ One click, or none at all
**Home** says in one sentence how the computer is doing. *Take care of it* installs the safe updates and clears the junk files in one go; **automatic care** does the same daily or weekly. On Windows it runs without a console window while nobody is at the computer, and not on battery or during a game, film or presentation. Drivers, firmware, system upgrades and developer packages (pip, npm, cargo …) are never part of it, they wait for you.

</td>
</tr>
<tr>
<td width="50%" valign="top">

### 📦 Straight from the publisher
On Windows, 41 catalog entries such as Firefox, Chrome, VS Code, OBS and KeePassXC are updated from their publishers' own GitHub releases and update feeds. **winget is not required**: for everything else, winget, Chocolatey and Scoop are optional extra sources.

</td>
<td width="50%" valign="top">

### 🔏 Nothing runs unverified
Every installer Odysync downloads must carry a valid code signature *from the publisher it expects*. A valid signature from anyone else is refused.

</td>
</tr>
<tr>
<td width="50%" valign="top">

### ↩️ Never downgrade, never guess
A failed update stays failed; an unreadable version is a reason to skip, not to install. A driver from Windows Update or NVIDIA is installed only once the current one is saved, and when Odysync runs as administrator it asks Windows for a restore point first.

</td>
<td width="50%" valign="top">

### 🧾 Says who checked
Each source names who verified what it installs (*verified by Odysync*, *by the Windows Update Agent*, *by apt*) instead of a generic tick.

</td>
</tr>
</table>

## Compared with others

Odysync is young and made by one person. Depending on what you need, something else may suit you better:

| If you want | Look at |
|---|---|
| to search for, install and remove software from many package managers in one window | [UniGetUI](https://github.com/Devolutions/UniGetUI) |
| a much longer list of Windows programs, without a package manager | [Patch My PC Home Updater](https://patchmypc.com/home-updater), which names over 500 |
| one terminal command that runs every updater you have | [Topgrade](https://github.com/topgrade-rs/topgrade) |
| programs, drivers and cleanup in one app that names who checked each update and says why it holds one back | Odysync |

**Where Odysync is weaker today**

- **Few programs of its own.** The catalog has [41 entries](crates/odysync-backends/src/direct/catalog.json). Without winget, Chocolatey or Scoop, many of your programs will not be recognised.
- **No code signature**, and because of that no updates of Odysync itself: you install new versions by hand.
- **Windows is the best tested system.** Real installs run on Windows test machines before a release. Updating other apps on macOS has only been tested with made-up app bundles, and most Linux package managers only against their documented output.
- **No way back for program updates.** Drivers are saved first. For programs there is at most a Windows restore point, and only when Odysync runs as administrator and System Protection is on.

## Features

| | Windows | macOS | Linux |
|---|:---:|:---:|:---:|
| **One-click care**: *Take care of it* for safe updates and junk files | ✅ | ✅ | ✅ |
| **Automatic care**: the same, daily or weekly, on its own (`odysync care`) | ✅ | ✅ | ✅ |
| **Automatic care without a console window**, with a pause and a report of the last runs | ✅ | no | no |
| **Disk and battery health**: SMART/NVMe status, wear, temperature, battery capacity | ✅ | ✅ | ✅ (smartctl) |
| **Programs, direct from the publisher**: signature-pinned installers from GitHub releases and vendor feeds | ✅ 41 entries | ✅ Sparkle apps | no |
| **System package managers**: Homebrew, apt, dnf, pacman, zypper, Flatpak, Snap, Nix, Chocolatey, Scoop | ✅ | ✅ | ✅ |
| **Language ecosystems**: pip, npm, cargo and Go tools; PowerShell modules on Windows | ✅ | ✅ | ✅ |
| **OS updates**: Windows Update (security, quality, Defender), `softwareupdate` | ✅ | ✅ | via package manager |
| **Drivers**: Windows Update drivers, NVIDIA straight from NVIDIA, `fwupd` firmware | ✅ | firmware | ✅ `fwupd` |
| **Driver backup and restore**: the current driver is saved before every driver update; export the driver store, roll back | ✅ | no | no |
| **Runtimes**: Visual C++, DirectX, .NET patches, from Microsoft's own installers | ✅ | no | no |
| **Device problems**: Device Manager error codes explained in plain words | ✅ | no | no |
| **Cleanup**: temp files, caches, trash, GPU shader caches, recent-files list; measure first, ask before anything permanent | ✅ | ✅ | ✅ |
| **Caches program by program**, never while the program is open: browsers, and on Windows Discord, Steam, VS Code, npm and more | ✅ | browsers | browsers |
| **Large and duplicate files** in your home folder; on Windows the ones you pick go to the Recycle Bin | ✅ | list only | list only |
| **Leftovers of programs that are gone**: broken shortcuts and entries, removed only when you pick them, with undo | ✅ | no | no |
| **Programs that are open**: ask them to close and update them, or wait until you close them; nothing is forced | ✅ | no | no |
| **Installed programs**: publisher, size and date, and uninstalling with the program's own uninstaller | ✅ | no | no |
| **Startup programs**: turn them off and take the change back | ✅ | ✅ LaunchAgents | ✅ XDG autostart |
| **Security audit**: persistence, tampering, network exposure, hardening, Microsoft Defender | ✅ | no | no |
| **Restore points, disk optimisation, system file repair** | ✅ | no | no |
| **What startup programs cost**: memory, data read and processor time, measured on your computer | ✅ | no | no |
| **System info, schedules, profiles, update history** | ✅ | ✅ | ✅ |
| **Access for agents**: `odysync mcp`, a [Model Context Protocol server](docs/mcp.md) without a port; it only looks unless you allow changes | ✅ | ✅ | ✅ |
| **48 languages** in the app, following your system; the command line is in English | ✅ | ✅ | ✅ |

Updating, cleanup, care, drivers, runtimes, health, startup and schedules are in the app and in the CLI; the security audit, update history and restore-point list are in the app.

<table>
<tr>
<td width="50%" valign="top">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/updates-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="docs/screenshots/updates-light.png">
  <img src="docs/screenshots/updates-light.png" alt="The Updates page with five program updates, their source and versions" width="100%">
</picture>
<p align="center"><sub><b>Updates</b>: what is ready, what is held back and why</sub></p>

</td>
<td width="50%" valign="top">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/cleanup-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="docs/screenshots/cleanup-light.png">
  <img src="docs/screenshots/cleanup-light.png" alt="The Clean up page with browser and program caches listed one by one" width="100%">
</picture>
<p align="center"><sub><b>Clean up</b>: measured first, caches program by program</sub></p>

</td>
</tr>
<tr>
<td width="50%" valign="top">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/startup-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="docs/screenshots/startup-light.png">
  <img src="docs/screenshots/startup-light.png" alt="The Startup page with the memory and processor time of each program" width="100%">
</picture>
<p align="center"><sub><b>Startup</b>: what each program costs, and a way back</sub></p>

</td>
<td width="50%" valign="top">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/automatic-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="docs/screenshots/automatic-light.png">
  <img src="docs/screenshots/automatic-light.png" alt="The Automatic care page with its time, a pause and the last run" width="100%">
</picture>
<p align="center"><sub><b>Automatic care</b>: when it runs, a pause, and what it did last</sub></p>

</td>
</tr>
</table>

### Made to be left alone

Seven areas cover everything: Home, Updates, Clean up, Protection, System, History and Settings. Rarely used pages are tabs of the area they belong to, and every page says in a sentence what it is for.

The app follows your system's language and its light or dark theme; both can be set by hand. It honours *reduce motion*, works with the keyboard and screen readers, and frees the memory of its window when you close it.

The 48 languages have not been read by native speakers yet. If something sounds wrong, please [open an issue](https://github.com/SenseiIssei/Odysync/issues).

## How it stays safe

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/verification-dark.svg">
  <source media="(prefers-color-scheme: light)" srcset="docs/assets/verification-light.svg">
  <img src="docs/assets/verification-dark.svg" alt="Before an installer runs: exact version, publisher URL, locked file, SHA-256, pinned signer" width="100%">
</picture>

**Before an installer Odysync downloaded runs**, all of these must hold, and each one is fatal on its own:

1. **Exact version.** The release is exactly the version you approved; if the publisher shipped another one in between, Odysync stops and asks for a new scan.
2. **Publisher URL.** The download belongs to the publisher the catalog names (a GitHub asset must be a release of *that* repository), over HTTPS on every redirect.
3. **Locked file, protected directory.** The file is locked against writes and deletion, then re-hashed from disk, so nothing can swap it between the check and the run. An elevated installer runs from a directory only administrators can write to, so nothing can be planted next to it either.
4. **SHA-256.** The hash matches whatever the source publishes (GitHub, VS Code and Node.js all publish one; .NET publishes SHA-512).
5. **Pinned signer.** The Authenticode signature is valid **and** issued to the expected publisher, parsed from the certificate subject, so `GitHub, Inc. Evil` does not pass for `GitHub, Inc.`.

Installers only run over an install of the same kind (MSI over MSI, Inno over Inno), never while the program is running, never when the disk has no room for them, and never a second time: one that runs into its time limit is checked, not restarted. Only one Odysync installs at a time. On macOS, an app update must carry the same Apple Team ID as the app you already have, a valid Ed25519 signature from the key in it where it has one, and Gatekeeper's approval; the old app is kept until the new one is in place.

Package managers are asked again right before installing: if the version on offer is no longer the one you approved, Odysync stops. Distribution packages are compared by the rules of dpkg, rpm and pacman, Python packages by PEP 440.

### What Odysync deliberately does not do

| Feature found in optimizer suites | Why it is not here |
|---|---|
| 🚫 Registry cleaner | No measurable benefit on modern Windows; Microsoft does not support them and the failure mode is an unbootable system. |
| 🚫 RAM "booster" | Freeing working sets pushes pages to disk and makes the machine slower. |
| 🚫 "Internet boost" TCP tweaks | Windows auto-tunes TCP; the tweaks are folklore that can break networking. |
| 🚫 Drivers from a third-party database | Odysync uses Windows Update and the hardware makers only. |
| 🚫 Dropping "missing DLLs" into System32 | That is how DLL-download sites work; Odysync installs Microsoft's own runtime packages instead. |
| 🚫 Deleting browser history or cookies | That is your data, and browsers clear it correctly themselves. Odysync clears caches only. |
| 🚫 A startup "impact score" | Task Manager's score comes from undocumented telemetry; a number that disagrees with it is worse than none. Odysync shows what it measured itself, in seconds and megabytes. |

## Install

Download the package for your system from the [**latest release**](https://github.com/SenseiIssei/Odysync/releases/latest). Every file has a `.sha256` next to it.

| System | App | CLI |
|---|---|---|
| 🪟 Windows 10/11 (x64) | `Odysync_<version>_x64-setup.exe` | `odysync-windows-x86_64.zip` |
| 🍎 macOS 11+ | `Odysync_<version>_aarch64.dmg` (Apple Silicon) | `odysync-macos-arm64.tar.gz`, `odysync-macos-x86_64.tar.gz` |
| 🐧 Linux (x64) | `.deb`, `.rpm` or `.AppImage` | `odysync-linux-x86_64.tar.gz` |

### The warning when you install it

The releases are **not code-signed yet**. A certificate costs money or needs an application, and Odysync does not have one so far. That is an odd thing to read from a program that refuses unsigned installers itself, so here is what you can do:

- **Windows** shows "Windows protected your PC". Choose *More info*, then *Run anyway*.
- **macOS** blocks the first start. Allow it under *System Settings → Privacy & Security → Open Anyway*; before macOS 15, right-click the app and choose *Open*. If neither works, run `xattr -dr com.apple.quarantine /Applications/Odysync.app`.
- **Check the file first.** Every release is built by GitHub from the public source and carries a proof of that. With the [GitHub CLI](https://cli.github.com/):

  ```sh
  gh attestation verify <file> -R SenseiIssei/Odysync
  ```

- **Or do not install it.** You can [build it yourself](#build-from-source), or wait for a signed version.

The plan for signing is in [docs/SIGNING.md](docs/SIGNING.md).

The app installs the CLI next to itself; scheduled runs use it.

## Command line

```sh
odysync care --dry-run               # what one-click care would do: safe updates + junk files
odysync care                         # do it (drivers, firmware and pip/npm are left for you)
odysync health                       # disk and battery health

odysync scan                         # what can be updated, and what is held back and why
odysync apply                        # install everything that passes the safety rules
odysync apply --only vscode --yes    # one package, no prompt
odysync apply --yes --unattended     # for scripts: leaves drivers, firmware and pip/npm to you
odysync scan --backend direct        # ask one source only (naming an opt-in source enables it for this run)

odysync clean                        # measure reclaimable space; deletes nothing
odysync clean --apply                # remove the safe-by-default categories
odysync large-files --min-mb 500     # the biggest files in your home folder
odysync duplicates                   # files with the same content; deletes nothing
odysync leftovers                    # broken shortcuts and entries of programs that are gone (Windows)

odysync drivers backup               # export the driver store (Windows, as administrator)
odysync components                   # Visual C++, DirectX and .NET status (Windows)
odysync devices                      # devices Windows reports as not working
odysync startup                      # programs that start at sign-in
odysync changes                      # what Odysync switched there; `changes undo` puts it back
odysync sysinfo                      # processor, memory, graphics, disks

odysync hold vscode                  # never update this one
odysync schedule --frequency daily --care   # automatic care
odysync backends                     # every source, and who verifies what it installs
```

`odysync --help` and `odysync <command> --help` list everything; `--json` prints exactly one document on stdout. Exit codes: 0 fine, 1 something failed, 2 nothing could be checked or done. Ctrl-C during an install finishes the package in progress and skips the rest.

## Build from source

Requirements: Rust 1.92+, Node.js 22+, and on Linux the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).

```sh
cargo build --release -p odysync-cli          # the CLI, in target/release/
cd apps/gui && npm ci && npx tauri dev        # the app, with hot reload
npm run dev                                   # the UI alone in a browser, on demo data
```

Tests and lints, as CI runs them:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --lib --bins
cd apps/gui && npx tsc -b && npx oxlint && npm test
```

CI runs all of this on Windows, macOS and Linux, builds and starts the CLI and the packaged app on all three, and adds `cargo audit`, `cargo deny`, `npm audit` and a CycloneDX SBOM. Once a week it resolves every catalog entry against its publisher and builds with the oldest supported Rust.

## Architecture

```mermaid
flowchart TB
    cli[odysync-cli] --> backends[odysync-backends]
    gui[apps/gui] --> backends
    backends --> verify[odysync-verify]
    backends --> core[odysync-core]
    verify --> core
    cli --> core
    gui --> core
```

| Crate | What it does |
|---|---|
| `odysync-core` | Domain model, version rules, safety policy, planner, runner |
| `odysync-verify` | SHA-256 and platform code-signature checks (Authenticode, `codesign`) |
| `odysync-backends` | Every update source, cleanup, drivers, runtimes, startup, system info |
| `odysync-cli` | The `odysync` command |
| `apps/gui` | The desktop app: Tauri 2, React 19, TypeScript 7, Tailwind 4 |

Every safety decision lives in `odysync-core`, which is unit-tested on all three systems and knows no package manager. The CLI and the app are thin shells over the same engine and cannot disagree about what is safe. Adding an update source means implementing one five-method trait. See [ARCHITECTURE.md](ARCHITECTURE.md).

## Code signing policy

Releases are not signed yet. Who may approve a signature, what is signed and how releases are built is written down in the [code signing policy](docs/CODE_SIGNING_POLICY.md). Odysync has no telemetry; what it asks whom, and how to turn that off, is in the [privacy policy](docs/PRIVACY.md).

## License

[MIT](LICENSE) © SenseiIssei

<div align="center">
<br>
<a href="https://ko-fi.com/senseiissei"><img src="https://img.shields.io/badge/Support%20on-Ko--fi-ff5e5b?logo=kofi&logoColor=white&style=for-the-badge" alt="Support on Ko-fi"></a>
</div>
