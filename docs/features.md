# All functions

[Back to the README](../README.md)

## What works on which system

| | Windows | macOS | Linux |
|---|:---:|:---:|:---:|
| One-click care: *Take care of it* for safe updates and junk files | yes | yes | yes |
| Automatic care: the same, daily or weekly, on its own (`odysync care`) | yes | yes | yes |
| Automatic care without a console window, with a pause and a report of the last runs | yes | no | no |
| Disk and battery health: SMART/NVMe status, wear, temperature, battery capacity | yes | yes | yes (smartctl) |
| Programs, direct from the publisher: signature-pinned installers from GitHub releases and vendor feeds | 106 programs | Sparkle apps | no |
| System package managers: Homebrew, MacPorts, apt, dnf, pacman, zypper, Flatpak, Snap, Nix, Chocolatey, Scoop | yes | yes | yes |
| Language ecosystems: pip, uv, npm, pnpm, cargo and Go tools; PowerShell modules on Windows | yes | yes | yes |
| Mac App Store: shows what has an update, when [mas](https://github.com/mas-cli/mas) is there; the App Store installs it | no | shown | no |
| OS updates: Windows Update (security, quality, Defender), `softwareupdate` | yes | yes | via package manager |
| Drivers: Windows Update drivers, NVIDIA straight from NVIDIA, `fwupd` firmware | yes | firmware | yes `fwupd` |
| Driver backup and restore: the current driver is saved before every driver update; export the driver store, roll back | yes | no | no |
| Runtimes: Visual C++, DirectX, .NET patches, from Microsoft's own installers | yes | no | no |
| Device problems: Device Manager error codes explained in plain words | yes | no | no |
| Cleanup: temp files, caches, trash, GPU shader caches, recent-files list; measure first, ask before anything permanent | yes | yes | yes |
| Caches program by program, never while the program is open: browsers, and on Windows Discord, Steam, VS Code, npm and more | yes | browsers | browsers |
| Large and duplicate files in your home folder; on Windows the ones you pick go to the Recycle Bin | yes | list only | list only |
| Old installers in the downloads folder: only files that say themselves that they are one, older than 30 days, never picked beforehand | yes | list only | list only |
| Drives that are almost full: said on Home and once by automatic care (`odysync full-drives`) | yes | no | no |
| Leftovers of programs that are gone: broken shortcuts and entries, removed only when you pick them, with undo | yes | no | no |
| Programs that are open: ask them to close and update them, or wait until you close them; nothing is forced | yes | no | no |
| Installed programs: publisher, size and date, and uninstalling with the program's own uninstaller | yes | no | no |
| Programs Odysync does not update: whether Steam, another launcher or an updater of their own does, and the publisher's page | yes | no | no |
| Installing programs of the catalog that are not there yet, and a list of programs to take along to another computer | yes | no | no |
| What an uninstalled program left behind: folders with exactly its name, nothing ticked, moved to the Recycle Bin | yes | no | no |
| Windows apps: a list without the parts of Windows, and uninstalling for the signed-in user | yes | no | no |
| Which programs use a file or folder, and asking them to close | yes | no | no |
| Privacy: advertising ID off, no tailored experiences, only required diagnostic data, each with its way back | yes, not Home | no | no |
| Startup programs: turn them off and take the change back | yes | LaunchAgents | XDG autostart |
| Security audit: persistence, tampering, network exposure, hardening, Microsoft Defender | yes | no | no |
| Restore points, disk optimisation, system file repair | yes | no | no |
| What startup programs cost: memory, data read and processor time, measured on your computer | yes | no | no |
| Devices: maker, model and driver or firmware version of what is built in and plugged in (`odysync hardware`) | yes | no | yes |
| The manufacturer's own update program for a device, from winget, where there is one: 44 programs of 36 makers | yes | no | no |
| Optional drivers from Windows Update, one at a time and only when you pick one | yes | no | no |
| Taking an update back: at first DBeaver, GIMP, Greenshot, HeidiSQL, Podman Desktop and Visual Studio Code, installed for one user only | yes | no | no |
| Disk space: every folder with all that is in it, largest first | yes | yes | yes |
| Tasks and services that start with Windows, shown only | yes | no | no |
| Waiting three days before automatic care installs a new version; security updates do not wait | yes | yes | yes |
| System info, schedules, profiles, update history | yes | yes | yes |
| Access for agents: `odysync mcp`, a [Model Context Protocol server](mcp.md) without a port; it only looks unless you allow changes | yes | yes | yes |
| 56 languages in the app, following your system; the command line is in English | yes | yes | yes |

Everything is in the app and on the command line, except the security audit, the update history, taking an update back, the list of restore points, leftover folders, Windows apps, files in use and the privacy settings. Those are in the app only.

## Before an installer runs

**Before an installer Odysync downloaded runs**, all of these must hold, and each one is fatal on its own:

1. **Exact version.** The release is exactly the version you approved; if the publisher shipped another one in between, Odysync stops and asks for a new scan.
2. **Publisher URL.** The download belongs to the publisher the catalog names (a GitHub asset must be a release of *that* repository), over HTTPS on every redirect.
3. **Locked file, protected directory.** The file is locked against writes and deletion, then re-hashed from disk, so nothing can swap it between the check and the run. An elevated installer runs from a directory only administrators can write to, so nothing can be planted next to it either.
4. **SHA-256.** The hash matches whatever the source publishes (GitHub, VS Code and Node.js all publish one; .NET publishes SHA-512).
5. **Pinned signer.** The Authenticode signature is valid **and** issued to the expected publisher, parsed from the certificate subject, so `GitHub, Inc. Evil` does not pass for `GitHub, Inc.`.

Installers only run over an install of the same kind (MSI over MSI, Inno over Inno), never while the program is running, never when the disk has no room for them, and never a second time: one that runs into its time limit is checked, not restarted. Only one Odysync installs at a time. On macOS, an app update must carry the same Apple Team ID as the app you already have, a valid Ed25519 signature from the key in it where it has one, and Gatekeeper's approval; the old app is kept until the new one is in place.

Package managers are asked again right before installing: if the version on offer is no longer the one you approved, Odysync stops. Distribution packages are compared by the rules of dpkg, rpm and pacman, Python packages by PEP 440.

## What Odysync does not do

| Feature found in optimizer suites | Why it is not here |
|---|---|
| Registry cleaner | No measurable benefit on modern Windows; Microsoft does not support them and the failure mode is an unbootable system. |
| RAM "booster" | Freeing working sets pushes pages to disk and makes the machine slower. |
| "Internet boost" TCP tweaks | Windows auto-tunes TCP; the tweaks are folklore that can break networking. |
| Drivers from a third-party database | Odysync uses Windows Update and the hardware makers only. |
| Dropping "missing DLLs" into System32 | That is how DLL-download sites work; Odysync installs Microsoft's own runtime packages instead. |
| Deleting browser history or cookies | That is your data, and browsers clear it correctly themselves. Odysync clears caches only. |
| A startup "impact score" | Task Manager's score comes from undocumented telemetry; a number that disagrees with it is worse than none. Odysync shows what it measured itself, in seconds and megabytes. |

## Where Odysync is weaker today

- **Few programs of its own.** The catalog has [106 entries](../crates/odysync-backends/src/direct/catalog.json). Without winget, Chocolatey or Scoop, many of your programs will not be recognised.
- **No code signature**, and because of that no updates of Odysync itself: you install new versions by hand, or with `winget upgrade SenseiIssei.Odysync` while Odysync is closed.
- **Windows is the best tested system.** Real installs run on Windows test machines before a release. Updating other apps on macOS has only been tested with made-up app bundles, and most Linux package managers only against their documented output.
- **A way back for few programs.** Drivers are always saved first. Of the programs, three can be taken back so far. For the others there is at most a Windows restore point, and only when Odysync runs as administrator and System Protection is on.

If something else suits you better, the [comparison page](https://senseiissei.github.io/Odysync/compare/) says so, with a source for every claim.
