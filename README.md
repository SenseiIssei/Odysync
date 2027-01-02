<!-- Written by site/build.py from site/en.json. Change it there. -->
<div>

# Odysync

**Keeps your programs up to date. And checks who the update is from.**

Odysync updates programs and drivers and clears junk files, on its own if you like. It gets updates straight from the makers.

Free and open source. No ads, no account, no telemetry.

**[Download for Windows](https://github.com/SenseiIssei/Odysync/releases/latest)** · [macOS, Linux and command line](https://github.com/SenseiIssei/Odysync/releases/latest) · [What is new](https://github.com/SenseiIssei/Odysync/releases/latest) · [Website](https://senseiissei.github.io/Odysync/)

```sh
winget install SenseiIssei.Odysync
```

<sub>**English** · [Deutsch](docs/readme/README.de.md) · [Español](docs/readme/README.es.md) · [Français](docs/readme/README.fr.md) · [Português](docs/readme/README.pt.md) · [Italiano](docs/readme/README.it.md) · [Nederlands](docs/readme/README.nl.md) · [Polski](docs/readme/README.pl.md) · [Čeština](docs/readme/README.cs.md) · [Русский](docs/readme/README.ru.md) · [Українська](docs/readme/README.uk.md) · [Türkçe](docs/readme/README.tr.md) · [العربية](docs/readme/README.ar.md) · [简体中文](docs/readme/README.zh.md) · [日本語](docs/readme/README.ja.md) · [한국어](docs/readme/README.ko.md) · [हिन्दी](docs/readme/README.hi.md) · [Bahasa Indonesia](docs/readme/README.id.md)</sub>

<picture>
  <source media="(prefers-reduced-motion: reduce) and (prefers-color-scheme: dark)" srcset="site/img/home-en-dark.webp">
  <source media="(prefers-reduced-motion: reduce) and (prefers-color-scheme: light)" srcset="site/img/home-en-light.webp">
  <source media="(prefers-color-scheme: dark)" srcset="site/img/care-en-dark.webp">
  <img src="site/img/care-en-light.webp" alt="Odysync takes care of the computer: one click, four updates are installed and 7 GB of junk files are cleared" width="900">
</picture>

<sub>The start page says how the computer is doing and what is waiting for you. Shown with sample data.</sub>

## What it takes care of

**Programs**<br>
Finds new versions and installs them. If a program is open, Odysync asks it to close or waits until you are done. You can also install new programs here, and uninstall old ones.

**Drivers**<br>
From Windows Update, or from NVIDIA directly. The current driver is saved first, and nothing is installed until you say so.

**Junk files**<br>
Temporary files, caches, large and duplicate files, old installers, and what uninstalled programs left behind. You see the size first, and choose what goes.

**All of it by itself**<br>
Daily or weekly, while nobody is at the computer. Not on battery, and not during a game, film or presentation.

**An overview**<br>
Which devices are in your computer and which driver they use, which folders take up the space, which program is using a file, and what starts along with Windows.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="site/img/updates-en-dark.webp">
  <img src="site/img/updates-en-light.webp" alt="List of program updates with source, old and new version" width="900">
</picture>

<sub>Every update shows its source and both versions.</sub>

## Before an installer may run

Both files have a valid signature. Only one of them comes from Mozilla.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="site/img/signatures-en-dark.svg">
  <img src="site/img/signatures-en-light.svg" alt="Both files have a valid signature. Only one of them comes from Mozilla." width="900">
</picture>

Odysync checks every installer it downloads. If one of these is wrong, it stops.

1. **The version**: It is exactly the version you agreed to, not a different one that came out in between.
2. **The address**: The file comes from the maker, over an encrypted connection all the way.
3. **The file**: It is locked while it is being checked, so nobody can swap it.
4. **The checksum**: It matches the one the maker published, where there is one.
5. **The signature**: It is valid and belongs to the maker Odysync expects. A valid signature from anyone else is not enough.

## 113 programs, straight from the maker

On Windows, Odysync knows these programs without any package manager. If you use winget, Chocolatey or Scoop, it can update what those know as well. On macOS and Linux it works with Homebrew, apt, dnf, pacman, Flatpak and others.

<details>
<summary>Show all programs</summary>

.NET Desktop Runtime, Anki, Anytype, AppFlowy, Audacity, AusweisApp, Bambu Studio, Beekeeper Studio, Beeper, Bruno, calibre, Canva, CMake, CPU-Z, Cryptomator, Cyberduck, DBeaver Community, draw.io, ElegooSlicer, Ente Photos, FastStone Image Viewer, FastStone Photo Resizer, GIMP, Git for Windows, Git LFS, GitHub CLI, Go, Google Chrome, Greenshot, HandBrake, HeidiSQL, HWMonitor, Jan, Joplin, Kdenlive, KeePassXC, KopiaUI, Krita, LibreOffice, LocalSend, Logseq, Mattermost, MediaInfo, Microsoft Azure CLI, Microsoft Azure Storage Explorer, Microsoft Visual C++ v14 Redistributable, Modrinth App, MongoDB Compass, Moonlight, Mozilla Firefox, Mozilla Firefox ESR, Mozilla Thunderbird, Mozilla Thunderbird ESR, Mp3tag, MuseScore Studio, MusicBrainz Picard, NAPS2, Nextcloud Desktop, Node.js, Notepad++, Notion, Notion Calendar, OBS Studio, Obsidian, Ollama, ONLYOFFICE Desktop Editors, OpenShot Video Editor, OrcaSlicer, Pale Moon, PDF-XChange Editor, PDFgear, PDFsam Basic, PicPick, Plex, Podman Desktop, Portfolio Performance, PowerShell 7, PowerToys, Proton VPN, PrusaSlicer, PuTTY, Revo Uninstaller, Rocket.Chat, RustDesk, Session, Shotcut, Signal, Simplenote, Slack, Standard Notes, Streamlabs Desktop, TeamSpeak 3 Client, Telegram Desktop, Thorium Reader, Todoist, Trezor Suite, Tuta Mail, Visual Studio Code, Vivaldi, VLC media player, Vortex, WinDirStat, WinMerge, Wireshark, WizTree, XMedia Recode, XnConvert, XnView MP, Yaak, Yubico Authenticator, Zed, Zoom Workplace, Zotero

</details>

[Is a program missing? Tell me on GitHub.](https://github.com/SenseiIssei/Odysync/issues/new/choose)

## What it leaves alone

- No registry cleaner. It brings nothing measurable and can break Windows.
- No RAM booster. Emptying memory makes a computer slower, not faster.
- No drivers from third-party collections.
- Your browser history and cookies stay. Only caches are cleared.

## Windows and macOS will warn you

Odysync itself is not signed yet, so both systems show a warning when you install it. On Windows, choose “More info” and then “Run anyway”. On macOS, allow it under Privacy & Security. GitHub builds every file from the public source code. You can check that with the GitHub command line:

```sh
gh attestation verify <file> -R SenseiIssei/Odysync
```

## Good to know

**Does it need administrator rights?**<br>
The app runs without them. Windows asks when an update is installed for every user of the computer.

**What does Odysync send?**<br>
Nothing to me. To find updates it asks the makers of your programs, and they see your IP address, as with any website.

**Can I look first without changing anything?**<br>
Yes. The command line needs no installation: “odysync scan” lists updates and “odysync clean” measures junk files. Neither changes anything.

**Which system is tested best?**<br>
Windows. Real installations run on test machines before every release. On macOS and Linux less has been tried out.

## More

[All functions](docs/features.md) · [All commands](docs/command-line.md) · [Build it yourself](docs/building.md) · [Privacy](docs/PRIVACY.md) · [MIT](LICENSE) · [GitHub Sponsors](https://github.com/sponsors/SenseiIssei) · [PayPal](https://paypal.me/DevMercySF) · [Ko-fi](https://ko-fi.com/senseiissei)

<sub>Program names belong to their makers.</sub>

</div>
