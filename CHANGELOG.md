# Changelog

All notable changes to Odysync will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added
- **Four more sources of updates:** MacPorts and the Mac App Store on macOS,
  programs installed with `uv tool` and global packages of pnpm everywhere. For
  the App Store Odysync needs [mas](https://github.com/mas-cli/mas) and only
  shows what is new, as nobody but Apple's own app can install it. MacPorts only
  renews its list of ports when Odysync runs with administrator rights.
- **Devices offers the update program of 20 more manufacturers,** among them
  Brother, Creative, DisplayLink, Elgato, Focusrite, Garmin, NZXT, Poly, Razer,
  Seagate, Shure and Yubico. That makes 44 programs of 36 manufacturers.
- **Seven more programs straight from their publisher,** 113 in all: Anytype,
  AppFlowy, ElegooSlicer, Jan, KopiaUI, Standard Notes and Yaak.

## [3.9.0] - 2027-01-02

### Added
- **Devices now offers the manufacturer's own update program,** where there is
  one in winget: Armoury Crate, Dell Command | Update, DeskUpdate, Epson Software
  Updater, HP Support Assistant, iCUE, Intel Driver & Support Assistant, Jabra
  Direct, Kingston SSD Manager, Lenovo System Update, Logi Options+, Logitech G
  HUB, MSI Center, SanDisk Dashboard, SteelSeries GG, Crucial Storage Executive
  and Wacom Tablet. Its setup opens and asks you, and nothing is installed
  unless you choose it.
- **Installed programs says who updates a program when Odysync does not:** Steam,
  Ubisoft Connect, Battle.net, Microsoft Office or an updater of its own. Those
  that name a page of their publisher have a button for it.
- **Eight more languages:** Azerbaijani, Georgian, Gujarati, Kannada, Kazakh,
  Malayalam, Punjabi and Swahili. That makes 56.

### Fixed
- **Update sources no longer calls a program not installed without having
  looked.** That hit Armoury Crate and 21 other sources that Odysync knows by
  name only. They are now listed apart, as not used by Odysync.

## [3.8.1] - 2026-12-31

### Fixed
- **A program on a drive made with `subst`, or behind a junction, is no longer
  updated while it is open.** Windows names a running program by its real path,
  and Odysync only compared the other one.
- **npm and Cargo no longer count as failed** when nothing was ever installed
  with `npm install -g` (Windows) or `cargo install`.
- **Odysync no longer tries to update itself through winget.** Its setup waits
  until Odysync is done, so both waited for each other for ten minutes and
  nothing was installed. Close Odysync and run
  `winget upgrade SenseiIssei.Odysync` instead. The setup also gives up after
  two minutes now, for the versions up to 3.8.0 that still try.
- **The log no longer grows without end.** From 1 MB on a new file is begun and
  the one before it is kept. The log page reads only the end of it.

## [3.8.0] - 2026-12-30

### Added
- **19 more programs are updated straight from their publisher,** and can be
  installed with `odysync install`: AusweisApp, Beeper, Cyberduck, Ente Photos,
  FastStone Photo Resizer, MusicBrainz Picard, NAPS2, Notion Calendar, Pale
  Moon, PDFgear, PDF-XChange Editor, PicPick, Portfolio Performance, Revo
  Uninstaller, Session, Thorium Reader, Vortex, XMedia Recode and XnConvert.
  That makes 106.
- **Updates of GIMP, HeidiSQL, Podman Desktop and Visual Studio Code can be taken
  back** as well, for up to 7 days, if they are installed for you only.
- A link to support Odysync with PayPal, next to the one to Ko-fi.

### Changed
- **Looking for updates needs about a quarter less memory at its peak** on the
  command line, and new programs in the catalog hardly add to it.
- Libraries raised within their ranges, among them the window layer on Windows,
  Linux and macOS.

### Fixed
- **Taking back an update of DBeaver** no longer carries over files that the newer
  version had written for itself into its program folder.
- **PuTTY's updates are found again** when its website does not answer. Odysync now
  asks the server the installers come from.

### Removed
- **Updates of Joplin can no longer be taken back.** Some of its updates change
  your notes in a way that the version before cannot read.

## [3.7.0] - 2026-12-29

### Added
- **Home says when a drive is almost full**, with the way to where space can be
  freed (Windows). It starts below a tenth of the drive, but never with more
  than 20 GB free, so a large drive does not warn too early. Automatic care
  says so too, but not again after every run.
- **Old installers in the downloads folder** can be shown under "Large files",
  or with `odysync large-files --installers`: files that say themselves that
  they are an installer and are older than 30 days. Nothing is picked
  beforehand, what you pick goes to the Recycle Bin, and automatic care never
  touches them.
- **18 more programs are updated straight from their publisher,** and can be
  installed with `odysync install`: Canva, CPU-Z, FastStone Image Viewer,
  HWMonitor, Kdenlive, Logseq, MediaInfo, Modrinth App, Mp3tag, Plex,
  PrusaSlicer, Simplenote, Streamlabs Desktop, TeamSpeak 3, Todoist, Tuta Mail,
  WizTree and XnView MP. That makes 87.

### Changed
- **Finding out who uses a large folder takes less of the processor.** Files
  that nobody has open are no longer asked about one by one. In a folder
  with 11,000 files that took a twelfth of the processor time; where there are
  many folders and program files it is about half. The search now uses at most
  four processor cores instead of eight, and lets other programs go first.
- **Simplified Chinese addresses you the same way everywhere.** Some of the
  newest texts were more formal than the rest.
- The Rust libraries are up to date.

## [3.6.0] - 2026-12-29

### Added
- **Which program uses this file?** Choose a file or a folder and see the
  programs that have it open, and ask them to close (Windows). Nothing is
  forced: a program that stays open is named. Services, Windows itself and
  consoles are only shown.
- **After a program was uninstalled, Odysync can show what it left behind.**
  It looks only once the program is really gone from the list, and only shows
  folders with exactly its name that no other program uses. Each comes with its
  size, its newest change and a warning where your own files or a wallet may be
  in it. Nothing is ticked beforehand, and what you pick goes to the Recycle
  Bin.
- **Three privacy switches for Windows**: no advertising ID, no tailored
  experiences, and only the required diagnostic data. Each can be switched off
  again and then puts back exactly what was there before. They need
  administrator rights. What somebody else has set stays, and on Windows Home
  and on computers of an organization they are only shown.
- **Odysync installs programs that are not there yet** (Windows), in the app
  or with `odysync install vlc firefox`. Installers come straight
  from the publisher and pass the same checks as an update: checksum, signer
  and version. Before anything is installed Odysync shows what, in which
  version and for whom. A program that is there already is left alone. Offered
  are 66 of the 69 programs that Odysync updates: those where it is proven for
  whom they are installed.
- **Take your programs along to another computer:** `odysync programs export`
  writes a list, `odysync programs import` shows what of it is missing and
  installs that. The list holds nothing but the names Odysync has for these
  programs, no versions, folders or names of people or computers. A list from
  somebody else can only pick programs that Odysync knows; an address in it is
  never used.
- **Windows apps can be uninstalled**, those from the Microsoft Store and
  others in its format. Only for the signed-in user, and parts of Windows, the
  store itself and what other apps need are not in the list.
- **Agents can look at more** (`odysync mcp`, Windows): which programs use a
  file or folder, the folders a program left behind, how the three privacy
  policies stand, and the list of Windows apps. They cannot close, switch,
  remove or install anything new there, not even with `--allow-changes`, and
  undoing a privacy setting is refused.
- **Bruno, Moonlight and OpenShot are updated straight from their publisher.**
  Real installs have shown how Windows lists them.

## [3.5.0] - 2026-12-28

### Added
- **Twenty-seven more programs are updated straight from their publisher:**
  VLC, LibreOffice, GIMP, PuTTY, Signal, Notion, Wireshark, Krita, Go, Zoom,
  Vivaldi, Zotero, Mattermost, Beekeeper Studio, MongoDB Compass, Bambu Studio,
  OrcaSlicer, Yubico Authenticator, Trezor Suite, Podman Desktop, Zed,
  Rocket.Chat, Git LFS, Azure CLI, Azure Storage Explorer, HeidiSQL and Anki.
  Each was installed in an older version and updated by Odysync on a test
  machine, and from now on that happens every week. Zoom, Vivaldi and Zotero
  publish no checksum; for them the signature is the only proof. LibreOffice
  and Krita stay on the line that is installed as long as the publisher offers
  it.
- **Automatic care waits three days before it installs a new version**, so that
  a release that is withdrawn or was tampered with does not reach you first.
  Windows and Defender updates, .NET security updates and updates that close an
  exploited hole do not wait, and after 14 days the newest version is taken in
  any case. What you start by hand is never held back. `minimum-age` in the
  configuration changes the number of days, 0 switches it off.
- **Updates that close a hole attackers are known to use are marked**, for
  Chrome, Firefox and Notepad++ so far. Only where the publisher itself names
  the hole and the version that closes it; no mark is no promise.
- **The history says where every update came from**: the address, the checksum
  of the file, who signed it, and the version read back afterwards. For now for
  programs that come directly from their publisher.
- **Updates can be taken back** (Windows, programs installed for one user only;
  at first DBeaver, Greenshot and Joplin). Odysync keeps
  the old version for up to 7 days and 2 GB in all, and offers the version that
  was taken back only once there is a newer one. Before an update it says
  whether that will be possible. What goes back is the program, not its data.
- **Which folders take up the space**: every folder with all that is in it,
  largest first. Counted is the space on the disk, files with several names
  once, and nothing is fetched from the cloud. `odysync folders` lists them.
- **Tasks and services that start with Windows**, with their publisher and the
  memory they take right now. Microsoft's own are left out, and nothing is
  switched. `odysync background` lists them.
- **A list of the hardware** with `odysync hardware`: BIOS or UEFI, mainboard,
  graphics, chipset, network, sound, drives, printers and USB devices, each with
  maker, model, the installed driver or firmware version, its date, and who has
  updates for it. Where Odysync knows no official way it says so. It only reads,
  asks nobody on the internet and leaves serial numbers out. AI agents get the
  same list with `list_hardware`. For Windows and Linux.
- **Optional drivers from Windows Update**, on a list of their own with
  `odysync drivers optional`, together with the driver each device runs on now.
  They are installed one at a time and only when you pick one, with
  `odysync drivers install`. The current driver is saved first, and afterwards
  Odysync checks which one the device uses.
- **Updates appear as soon as their source has answered**, not only when the whole
  check is finished. What is still from the last check says so.
- **New pages in the app:** "Devices" under System and "Disk space" under Clean up.
  The startup page also shows tasks and services that start along and how long
  Windows takes to start, full and fast starts apart, from the log of Windows
  itself. The history shows the receipt of each update and puts kept old versions
  back.
- Each update says when it was released.

### Changed
- Drivers that Windows would not install on its own no longer appear among the
  usual updates, so "update everything" leaves them alone.
- Firmware that Windows Update offers as a driver is shown but never installed.
- The README is short and the same in all 18 languages, with a film of the app in
  each. The full lists moved to `docs/features.md`, `docs/command-line.md` and
  `docs/building.md`.
- With the window closed the app gives free memory back to Windows and runs with
  fewer threads. It needs about a third less than before.

### Fixed
- **What is installed already is no longer listed as an update.** Without
  administrator rights a driver of the same version was shown, and counted, as
  waiting for them.
- **Problems with devices are explained in the language of the app**, and when
  Windows cannot be asked, the page says so instead of "every device is working".
- **A slow answer no longer holds up everything.** The hardware list shows after
  at most 10 seconds what it has and says that something is missing. A search
  for optional drivers ends after 3 minutes with an explanation and can be
  cancelled.
- Texts in 34 languages were proofread again and corrected: wrong or overly
  literal wording, mixed forms of address and terms that differed between pages.

### Removed
- **Arduino IDE and Raspberry Pi Imager are no longer updated by Odysync
  itself.** Their installers can wait for an answer although they were told to
  be silent: the update of Arduino IDE stopped after half an hour each time,
  and Raspberry Pi Imager brings a driver Windows asks about.

## [3.4.2] - 2026-12-28

### Security
- Windows: when Odysync cleaned up with administrator rights, another program on
  the same computer could swap a folder for a link at the right moment and have
  files elsewhere deleted. The folder now stays in place while it is cleaned.

## [3.4.1] - 2026-12-28

### Fixed
- `winget uninstall` removes Odysync without asking for a language first.
  Before, winget reported success while that question was still waiting.

### Security
- Linux: notifications no longer use a library version that a single malformed
  message could cut off from the desktop (RUSTSEC-2026-0724).

### Changed
- Libraries updated.
- The website and a short README are available in 18 languages. Native speakers
  have not read 16 of them yet; corrections are welcome.

## [3.4.0] - 2026-12-26

### Added
- **A program that is open no longer stops its update** (Windows, programs that
  come directly from their publisher). Odysync can ask it to close, update it
  and start it again if the program has told Windows how, or it can wait until
  you close it yourself. Nothing is forced: a program that asks about unsaved
  work stays open and is not updated. Automatic care never closes anything.
- An update that waits is checked again before it is installed: holds, the
  installed version and what the publisher offers.
- **Programs can be uninstalled** (Windows). Odysync starts the program's own
  uninstaller with all its questions, waits for it and for what it starts, and
  then looks whether the program is really gone. It never deletes anything of a
  program itself.
- **The page Installed shows every program Windows knows**, with publisher, size
  and date, sortable and searchable, and says how many of them Odysync updates.
  What Windows does not say is shown as unknown.
- **AI agents can use Odysync.** `odysync mcp` is a Model Context Protocol
  server on stdin and stdout, without a port or a service. It lists updates,
  history, holds, cleanup, duplicates, leftovers, disk health and update
  sources, and only looks. With `--allow-changes` it can also install updates,
  clean up, hold packages and undo changes, each as a plan that is confirmed in
  a second step and checked again. For programs installed for every user
  Windows asks the user, as in the app. No safety rule can be turned off through
  it. How to set it up is in `docs/mcp.md`.
- **More languages.** The app, its tray menu, its notifications and the Windows
  setup now also speak Bulgarian, Catalan, Croatian, Estonian, Latvian,
  Lithuanian, Malay, Persian, Serbian (Cyrillic and Latin), Slovak and
  Slovenian. Bengali, Filipino, Marathi, Tamil, Telugu and Urdu are new
  everywhere but in the setup, whose toolkit does not know them. That makes 48.
  Native speakers have not read the translations yet; corrections are welcome.
- **Twelve more programs are updated straight from their publisher:** PowerToys,
  Slack, calibre, Proton VPN, draw.io, ONLYOFFICE Desktop Editors, Joplin,
  MuseScore Studio, Arduino IDE, Cryptomator, PDFsam Basic and Raspberry Pi
  Imager. Slack is covered where it is installed for one user; the package for
  everybody is not, because Slack's own link to it leads nowhere.
- The caches of Opera, Opera GX, Vivaldi, Slack and the Epic Games Launcher can
  be cleared. Those of Slack and Epic only go when you pick them.

### Changed
- The search for large files reads several folders at the same time.
- The security audit no longer waits for BitLocker when it cannot get an answer
  without administrator rights, and it checks large signed programs much faster.
  What it finds and how strictly it checks stay the same.
- The hardware page is there about a second earlier.
- Checking the checksum of a download, and comparing files in the search for
  duplicates, take less than half of the processor time.

### Fixed
- A program whose publisher has announced a new version but not uploaded its
  installer yet is no longer listed with an unknown version. Odysync waits up to
  a week for the file before it reports that something is wrong.

## [3.3.0] - 2026-12-23

### Security
- A downloaded installer stays locked from the end of its download until it has
  run. Its checksum and its publisher's signature are checked after the download
  and again right before it starts.
- Directories for elevated downloads belong to the administrators, and cleaning
  up leaves alone what somebody else made there.
- **With administrator rights Odysync only writes in the user's folders where
  the path really says so.** Settings, history, the list of changes, stored scan
  results, the log, reports and diagnostics bundles are not written through a
  folder that leads to another place, and the message says which one it is. The
  same goes for switching startup files and removing shortcuts. All of these
  files stay where they are and are read as before.
- With administrator rights the offline installers stay as they are, and no
  files are moved to the Recycle Bin. Both work when Odysync is started
  normally.

### Added
- **Firefox, Thunderbird, Chrome, the Visual C++ runtime and the .NET Desktop
  Runtime are updated straight from their publisher.** Firefox and Thunderbird
  stay on their channel, normal or ESR, and .NET stays on its line. Chrome is
  offered once a version has reached everybody. Not included: Chrome from the
  MSI package, and Firefox or Thunderbird installed for one user only.
- A program whose own updater is at work is left to it.
- **Programs installed for every user are updated without restarting Odysync as
  administrator.** They can be picked like any other update. Windows asks once
  for all of them, and a helper without a window installs them and ends. It
  accepts only programs from the built-in catalogue, and checks version,
  checksum and signer itself. It uses none of the user's environment variables
  and needs an Odysync installed in a folder that only administrators can
  change.
- **Disks that get worse are noticed.** Odysync keeps up to 24 readings of each
  disk, one a week and one at every change, and says since when a disk reports
  problems it did not report before, or has used up most of its write endurance.
- `odysync optimize-disk` says whether Windows optimizes the drives by itself,
  and whether that schedule is switched off or has not run for a month.
- **Duplicate files.** Odysync finds files with the same content in your home
  folder, leaving out programs, projects under version control and files that
  are only in the cloud. `odysync duplicates` lists them.
- **Large and duplicate files can go to the Recycle Bin**, only those you pick.
  Each one is compared again right before it is moved, one copy always stays,
  and a file the Recycle Bin would not take is left alone instead of deleted.
  This is for Windows; elsewhere the files are listed.
- The cleanup page shows large and duplicate files. Nothing is picked
  beforehand, the last copy of a file cannot be picked, the button says how much
  goes to the Recycle Bin, and a file that stays says why.
- The app shows how disks do: the hardware page says since when a disk is worse and
  draws its earlier readings, with a gap where a value could not be read, and
  the cleanup page says whether Windows optimizes the drives, when it last did,
  and which drives are left alone and why.
- **Leftovers of programs that are gone** (Windows): shortcuts that lead
  nowhere, and entries in the list of installed programs whose program and
  uninstaller are both missing. Only what is surely broken is shown, nothing is
  removed by itself, and what you remove can be undone. `odysync leftovers`
  lists them. On the cleanup page you pick what goes, and take it back right
  there.
- **No driver is installed before the current one is saved.** This holds for
  Windows Update and for NVIDIA, in the app and on the command line. Only the
  driver of the device in question is copied, together with its extensions, into
  the folder that only administrators can change. If the copy fails or the disk
  is too full, nothing is installed. A driver that is part of Windows needs no
  copy.
- `odysync drivers rollback --remove-newer` removes a newer driver that won over
  the saved one.
- The app says before a driver update what is saved, and that firmware cannot be
  taken back. After a restore it names the driver each device uses, and offers
  to remove the other one as a step of its own that asks first.

### Changed
- **Everything is downloaded before the first installer starts.** A connection
  that breaks off costs one update and leaves the computer as it was. This holds
  for programs that come directly from their publisher; package managers and
  driver sources still download and install in one go.
- Cancelling breaks off a running download at once. An installer that has
  started is still finished.
- The progress bar counts downloads as well, and the app and the command line
  show their size. The restore point is made after the downloads, and only if
  there is something to install.
- A drive Windows cannot tell apart is named and left alone. It was left out of
  the plan without a word.
- Two saved drivers are kept per device, and one when all of them together take
  more than 3 GB. Backups you made yourself are not touched by that.
- Without administrator rights the app and `odysync apply` say that a driver can
  neither be saved nor replaced.

### Fixed
- Downloads left behind by a run that was killed are removed by the next scan
  instead of after a day; those of a run with administrator rights by the next
  scan that has them too.
- An installer that was stopped at its time limit counted as a success if the
  new version was entered already. It may have been in the middle of its work,
  so it is reported as failed now.
- Started as administrator, the app listed updates as needing administrator
  rights all the same.
- **Restoring a driver now says which driver the device uses.** Windows can stay
  with the newer one, and that was reported as "already current". A driver that
  only needs a restart was reported as failed.

## [3.2.2] - 2026-12-23

### Security
- **Drivers are only restored from a folder that nobody but administrators can
  change.** New driver backups go to `Odysync Backups` in Program Files, so
  making one now needs administrator rights too. Backups made with earlier
  versions stay where they are. Odysync lists them, says where they are and why
  it does not restore from them, and never deletes them.
- **With administrator rights the cleanup leaves the user's own folders alone**
  and cleans only those of the computer. It says so, and cleans the user's
  folders when it is started normally.
- What the security page saves with administrator rights, quarantined files, the
  previous `hosts` file and removed autostart entries, goes to a protected
  folder as well.
- With administrator rights, connections trust the computer's certificates only,
  no longer those of the current user. Proxy settings work as before. A company
  proxy that inspects connections needs its certificate installed for the
  computer.

## [3.2.1] - 2026-12-23

### Security
- **An installer's signature has to be trusted by the computer**, not only by
  the current user's certificate settings. The same goes for its timestamp.
- Installing no longer writes the publisher's answers to disk, and with
  administrator rights none are kept or read at all.
- Installers that run with administrator rights start in Windows' own directory
  instead of the one Odysync was started from.

### Added
- **Seven more programs are updated straight from their publisher:** Ollama,
  Nextcloud Desktop, WinDirStat, CMake, Greenshot, Obsidian and DBeaver
  Community. Who signs each installer was read from the real files, and the
  record of it is kept with the catalog.

## [3.2.0] - 2026-12-22

### Security
- **Elevated installers run from a protected directory.** The installer file was
  locked, but another program of the same user could have put a library next to
  it, which would have been loaded with administrator rights.
- Windows' own tools, among them the one that checks every installer's
  signature, are run by their full path instead of through `PATH`.
- **Signatures are checked by Windows directly, not through PowerShell.** With
  administrator rights, PowerShell could be made to load another program's
  library through the user's environment variables, before it checked anything.
  A file whose own signature is broken, or whose certificate cannot be asked
  about, is refused.
- **Elevated installers get a clean environment.** They see the computer's
  variables only, not those other programs of the user can set, and unpack into
  the protected directory.
- Which programs are running is read from Windows directly as well. Both checks
  no longer start a process.
- Pre-releases such as `1.0.0-rc1`, `2.0b3` and `5.0 Beta 2` were offered as
  stable versions. `3.5a` to `3.5` counted as an upgrade.
- Installing asks the publisher afresh and never uses an answer stored on disk.
  "Is the program running?" is asked again after the download, also works for
  programs whose location is not recorded, and stops the install when it cannot
  be answered.
- An installer that ran into its time limit is never started a second time, and
  what it started is waited for. What is installed is read again right before:
  a program that updated itself since the scan is not reinstalled or downgraded.
- `4.2.8-p15` to `4.2.8` and `7.1-full_build` to `7.1` counted as upgrades.
- Package ids and versions that could be read as options are refused.
- **Cleanup refuses more places.** A `TEMP` that pointed at a user's profile, at
  `AppData` or at a folder inside Documents would have been emptied, by
  automatic care without a question. A folder reached through a link is left
  alone, and `odysync maintain temp-cleanup` follows the same rules now; on
  Linux and macOS it used to empty `/tmp`.
- cookie, url and other transitive fixes (RUSTSEC-2026-0594,
  RUSTSEC-2026-0592); chrono, which is no longer maintained, is replaced by
  jiff.

### Fixed
- **OBS Studio and HandBrake were never updated.** Their installers are 32-bit
  programs, so the 64-bit apps they install were taken for 32-bit ones, for which
  there is no download.
- HandBrake renewed its certificate under a slightly different name; the new one
  is recognised.
- **Cleanup no longer takes half a folder.** When a program still had a file
  open, everything around that file was deleted. Such a folder stays whole now.
- **Windows Update and driver installs.** The result codes were off by two:
  every successful install was reported as failed, and a real failure passed as
  success. A search that fails is no longer "up to date", an update that waits
  for a restart counts as installed, and a hung Windows Update service no longer
  blocks Odysync.
- **Linux security updates were held back.** Debian and Ubuntu revisions such as
  `+deb12u5` to `+deb12u6` compared as equal, and versions with an epoch could
  not be read. dpkg, rpm and pacman versions follow their own rules now.
- Sources that could not find or install anything: dnf, snap, zypper, fwupd,
  Scoop, Nix, Chocolatey 2, npm packages with a scope, Go tools, cargo, winget
  lists with short columns.
- KeePassXC and PowerShell had silently stopped being updated after their
  publishers renamed or dropped files.
- Being offline, or a source that fails, is shown as such instead of as
  "everything is up to date" with a full score.
- An update refused because its program is open, or because another Odysync is
  installing, said "not available on this system" first. Only the reason is left.
- A leftover uninstall entry no longer offers the same update for ever.
- The scan interval, notification, proxy and timeout settings had no effect. The
  system proxy is used when none is set.
- Automatic care and other runs from the command line appear in the history,
  which is also written after every package and survives a damaged file.
- A source whose program was slow to start disappeared from the scan without a
  word. It is asked now, and says so if it cannot answer.
- The maximize button, the excluded-packages box and number fields in Settings.
- `--json` prints exactly one document, also for dry runs and with nothing to do.
- Cleanup keeps temporary files and Windows Update downloads from the last 24
  hours, and all of them while Windows waits for a restart. It says when folders
  could not be read instead of counting them as empty.
- Only a drive Windows knows to be a hard disk is defragmented. SSDs reported as
  "Unspecified", as behind some RAID controllers, were too.
- The system file repair always repairs, not only when the scan before it
  failed, has an hour instead of ten minutes per step, and says when it needs
  administrator rights.

### Added
- **Every startup program, and a way back.** The list now has 32-bit programs
  and all of the Startup folder, with the maker of each program. Entries for all
  users are shown and need administrator rights to change. Turning one off sets
  the same mark as Task Manager; nothing is renamed any more, and shortcuts an
  earlier version renamed are put back when turned on.
- **Odysync writes down what it changes** before it changes it. `odysync changes`
  lists it and `odysync changes undo` puts it back, to the exact state from
  before. What another program changed since is only overwritten when asked to.
- What startup programs cost, measured on this computer: processor time, data
  read and memory three minutes after signing in, as the median of the last
  five. Windows only, and only when Odysync itself starts with you.
- **Program caches on Windows,** one by one: Discord, Steam and VS Code, and on
  request Microsoft Teams, npm, Yarn, pip, uv, Cargo, Gradle and NuGet.
- **Automatic care clears large browser and program caches,** from 500 MB per
  program and only while it is closed. If that cannot be told, nothing is
  deleted. History, cookies and passwords are never touched.
- **Clean up shows each program's cache on its own,** with what is running right
  now and what automatic care clears too, and says afterwards what stayed and
  why.
- **The Startup page** shows what each program costs, sorts by memory, warns
  before a virus scanner or device program is turned off, and takes back what
  you changed there.
- **A page for automatic care:** on or off, the time, how often, a pause for a
  day or a week, and what the last run did and what is still waiting.
- Reasons, notes and errors from the engine appear in the language of the app. A
  test reports every one that has no text.
- The cleanup scan reads several folders at once and takes about a quarter of
  the time.
- `odysync-background`, automatic care without a console window. It works when
  nobody is at the computer, and not on battery, during a game, film or
  presentation, or on a connection that costs money. Somebody who comes back
  gets the computer after the program being installed. It keeps a report of
  the last ten runs.
- Automatic care says afterwards what it did, in a notification that waits in
  the notification centre, in the language of the app. It keeps quiet when there
  is nothing new, and never restarts the computer. If a restart is needed it says
  so, and once more at the first sign-in after it.
- Automatic care can be paused, started right away, and shows its last ten runs
  with the reason for everything that was left out.
- Automatic care starts when the computer rests, and at the chosen time as a
  fallback. The schedule 3.1.1 created is brought up to date by itself and keeps
  its time, how often it runs, and whether it is switched off. An old update
  schedule leaves developer packages alone from now on. Schedules changed by
  hand are not touched.
- The setup waits for a run that is installing updates instead of replacing its
  program in the middle. Uninstalling removes the schedules that would start
  nothing afterwards; updating keeps them.
- Why an update was not installed or an installer was refused is available as an
  id with values, so that it can be shown in every language. An update that
  meets another running installation is no longer reported as an unknown error.
- Scans show which sources are still busy, have a time limit each, and can be
  cancelled; installs can be cancelled between packages, with Ctrl-C too.
- Only one Odysync installs at a time, across app, terminal and schedule.
  Quitting during an install asks first.
- An update is not started when the disk has no room for it.
- The tray menu starts automatic care at once and pauses it for a day. While
  automatic care is on, the app itself no longer wakes up to look for updates.
- Background scans at the interval set in Settings, not on battery, with a
  notification.
- `odysync apply --unattended`. Schedules and the daemon leave drivers,
  firmware, system upgrades and developer packages to a person.
- Holds can be set and released in the app.
- A setting or a source in the config file that Odysync does not know is named
  in a warning, in the terminal and in the app's log. `disabled_backends`
  instead of `disabled-backends` used to leave every source on without a word.
- The Windows setup speaks 30 languages instead of two and suggests the one
  Windows is set to.
- Release files carry provenance attestations.
- `odysync.exe` names its product, version and publisher in its file properties,
  as the app does.
- A privacy policy and a code signing policy.
- New apps enter the direct catalog only with evidence read from their real
  installers. A maintainer tool drafts, proves and checks entries.

### Changed
- **Closing the window frees its memory.** The app stays in the tray without a
  WebView and builds the window again when it is opened. During an install it is
  only hidden, and a notification says how the install ended.
- The window is built before anything else, so it shows up sooner after the start.
- Scan results reach the window source by source, starting with what is known
  from last time. Sources that answered a moment ago, or whose packages have not
  changed, are not asked again when a window opens.
- The tray menu and notifications speak the language of the app.
- Windows Update shows its last results first, or its local ones when there are
  none, and software and drivers are searched in one go instead of two.
- Which package managers are there is seen from their files instead of by
  starting each one.
- **30 languages.** The app speaks Arabic, Chinese (Simplified and Traditional),
  Czech, Danish, Dutch, English, Finnish, French, German, Greek, Hebrew, Hindi,
  Hungarian, Indonesian, Italian, Japanese, Korean, Norwegian, Polish, Portuguese
  (Brazil and Portugal), Romanian, Russian, Spanish, Swedish, Thai, Turkish,
  Ukrainian and Vietnamese. It follows the system, and Settings has a switch,
  kept as `language` in the config file. Messages from programs and tools stay
  as they are, and the command line is English only. Native speakers have not
  read the translations yet; corrections are welcome.
- Every plural form, writing from right to left, the system's own typeface for
  each script, and lists, sizes and percentages the way the language writes them.
- **A new Home.** One sentence says how the machine is doing, one button takes
  care of it, and below stands what waits for you and what was done. The care
  score is gone.
- Seven areas instead of sixteen entries in the sidebar. Rarely used pages are
  tabs of the area they belong to; nothing was removed.
- A calmer look without glass, glow and endless animation, in the system's own
  typeface. Pages are loaded when they are opened, what only one page needs is
  read only for that page, and nothing is polled while the window is hidden.
- **Faster.** A full scan on the test machine went from 31 to 45 s to 11 to
  24 s. Naming one source asks only that one.
- Windows schedules make up for a missed run and are not stopped when a laptop
  is unplugged. A schedule for updates only has to be created again for this;
  automatic care changes by itself.
- pip lists only packages nothing else depends on, and refuses an update that
  would break the rest.
- PowerShell and Node.js stay on the installed line.
- Building Odysync needs Rust 1.92 (was 1.90), as Tauri 2.13 does.
- Text and controls meet WCAG AA contrast in both themes; keyboard, focus and
  screen reader support throughout the app.
- macOS: no forced restarts, and a new major version is never an ordinary
  update.

### Removed
- Sources that install a set instead of the approved item, or whose newest
  version nobody publishes: Dell, HP, Lenovo and other maker tools, AMD, Intel
  and Qualcomm graphics through winget, guest tools, VS Code and JetBrains
  extensions, .NET tools, AppImage, Windows optional features. Pacman is scan
  only.
- The settings for parallel sources and automatic installation, which did
  nothing. Automatic care does the second, safely.

## [3.1.1] - 2026-10-30

### Security
- rustls-webpki 0.103.16 and webpki-root-certs 1.0.11: certificate checks
  could accept distrusted intermediates (RUSTSEC-2026-0382, RUSTSEC-2026-0383).
  Every download Odysync verifies goes through this TLS stack.

### Changed
- **Faster scans.** Security updates, Defender definitions and feature upgrades
  share one Windows Update search instead of each running its own; the Update
  Agent answered them one after another. A full scan on the test machine went
  from 34 s to 12 s, and from several minutes to under one on a cold start.
- The app shows what the last scan found as soon as it opens and refreshes it
  in the background.

### Fixed
- PowerShell modules: the scan never found an update (it misread PowerShell's
  output) and took 30 s doing so. It now compares the modules installed from
  the PowerShell Gallery against the Gallery in one query, and installs exactly
  the version it found.

### Maintenance
- A weekly workflow refreshes both lockfiles, so fixes in transitive
  dependencies arrive without waiting for a release of the crate above them.
- A failing weekly CI run on main now opens an issue.

## [3.1.0] - 2026-10-16

### Added
- **Smart Care.** The app opens on one care score with every point taken off
  listed next to its reason, and a single *Fix everything* button that
  installs the safe updates and clears the junk files. Drivers, firmware,
  operating-system upgrades and developer packages (pip, npm, cargo …) are
  never part of it; they are listed for you to start.
- **Automatic care.** One switch schedules `odysync care` daily or weekly: the
  updates that pass every safety rule, then the cleanup categories that are
  safe by default. Also from the command line: `odysync care`,
  `odysync schedule --care`.
- **Disk and battery health** on Windows, macOS and Linux (`odysync health`,
  *System & health* in the app): SMART/NVMe status, wear, temperature, power-on
  hours and battery capacity against its design value, read from the hardware.
- PowerShell 7 and Shotcut in the direct-from-publisher catalog (15 apps).
- Dependabot patch and minor updates are merged automatically once the full CI
  has passed on that exact commit; CI also runs weekly.

### Changed
- A new look: near-black canvas with slow light, glass cards, an animated care
  ring, page transitions, and Plus Jakarta Sans for headings — light and dark.
- Simpler navigation: Home plus Updates, Drivers, Cleanup and Security; the
  rest sits under a collapsible *More tools*.
- Rust edition 2024.

## [3.0.0] - 2026-10-16

### Added
- **Updates without winget.** A new `direct` source reads the operating
  system's own list of installed programs, recognises them from a curated
  catalog and fetches installers straight from the publisher (GitHub releases,
  the VS Code update API, the Node.js release index). Before one runs: the
  version must equal the approved one, the URL must belong to the publisher,
  the file is locked and re-hashed, the published SHA-256 must match, and the
  Authenticode signer must be the one the catalog pins. Installers only run
  over an install of the same technology, never while the program is running.
- **NVIDIA drivers straight from NVIDIA**, looked up per GPU device id on
  NVIDIA's own service, WHQL only, refused unless signed by NVIDIA Corporation.
- **Mac apps through their own Sparkle feeds**: Ed25519 signature from the
  installed app's key, same Team ID, Gatekeeper approval, reversible swap.
- **Cross-platform cleanup**: Trash, caches and crash reports on macOS and
  Linux; new opt-in categories for GPU shader caches and the recently-opened
  files list; `odysync large-files` (report only).
- **Runtimes** (`odysync components`): Visual C++ v14, the legacy DirectX
  runtime and .NET patches, from Microsoft's installers, checked against the
  SHA-512 Microsoft publishes.
- **Device problems** (`odysync devices`): Device Manager codes in plain words.
- **Startup manager on Linux and macOS** (XDG autostart overrides, launchctl),
  and Odysync's own start-at-sign-in on both. `odysync startup`.
- **System info on every platform** (`odysync sysinfo`).
- **Redesigned app**: calm light and dark themes, grouped navigation, update
  tables, cleanup grouped by risk, runtimes, device problems and driver
  backups in the app, optional sources switchable in Settings.
- Platform-native packaging: NSIS on Windows, `.dmg` on macOS, `.deb`, `.rpm`
  and AppImage on Linux, each with the CLI bundled for scheduled runs.
- `--backend` on `scan` and `apply`; `--only` matches catalog ids.
- Frontend tests (Vitest + Testing Library) in CI on all three platforms.

### Changed
- **winget is opt-in**, together with everything that shells out to it
  (Microsoft Store, AMD/Intel/Qualcomm GPU, virtualization guest tools).
- Dependencies: reqwest 0.13, zip 9, directories 6, sha2 0.11, Tailwind 4,
  TypeScript 7, lucide 1.x; framer-motion removed. MSRV 1.90.
- PowerShell output is read as UTF-8, so localised names survive.

### Fixed
- GPU detection found no adapter on non-English Windows: pnputil translates
  its labels. Adapters now come from `Win32_VideoController`.
- Signature checks failed when Odysync was started from PowerShell 7, whose
  module path Windows PowerShell inherited.
- Schedules created in the app registered the GUI binary, which ignores
  command-line verbs, so they never updated anything.
- Optional sources could not be enabled from the app.
- The build failed on Linux and four cleanup tests failed on macOS/Linux.

### Removed
- `odysync-version-source`: never called, and its default endpoint pointed at
  a domain that does not exist.

The changes listed under 2.2.0 below were never released on their own and
ship as part of 3.0.0.

## [2.2.0] - not released separately

### Unreleased fixes folded into 3.0.0

### Fixed
- **A driver restore reported failure when it had succeeded.** `pnputil
  /add-driver /install` returns `ERROR_NO_MORE_ITEMS` (259) when the package
  was added to the store but no device needed it — every matching device
  already had a driver at least as good. That is the normal outcome of
  restoring a still-current package, and it is also what happens in the case
  the module documents at length: Windows ranks driver packages, so a newer one
  still in the store keeps winning. `RestoreReport` now has a third bucket,
  `already_current`, because folding it into `failed` misreports a working
  restore and folding it into `restored` claims a device changed when none did.
  Found by running a real restore elevated, which printed *"Re-added 0
  package(s); 1 failed"* for an operation that had done exactly the right
  thing.
- **Windows Update errors bypassed the translation table that existed to
  explain them.** `explain_hresult` was only ever reached by download and
  install *result codes*, never by a failure of the search itself — which is
  the most common way this goes wrong. A real elevated run surfaced
  `the update search failed: 0x8024001E` and left the user with a hex number.
  `wua_err` now takes the `HRESULT` and routes it through the table.
- Added `0x8024001E` (the Update Agent would not start its server for this
  session — seen when UAC elevates into a different account than the one
  signed in) and `0x8024001F` (no network) to that table.

### Added
- `odysync drivers backup --only oem23.inf` backs up named packages instead of
  the whole driver store. A name that matches nothing is an error rather than
  an empty backup, which would look like success right until someone needed it.

### Included from the 2.2 line

### Added
- **Windows Update.** Odysync now installs Windows' own security, quality and
  Defender updates, not just drivers. Three backends over one shared Windows
  Update Agent wrapper: `windows-update` (security and quality),
  `windows-defender-update` (definitions) and `windows-feature-update`
  (version upgrades). Updates are classified by category **GUID**, never by
  name, because category names are localised.
- Feature upgrades are **off until opted into** by name in `enabled-backends`.
  Gating them through `BackendKind::enabled_by_default` rather than a default
  `disabled-backends` entry means the gate also applies to config files
  written by earlier versions.
- `BackendKind::ALL` and `BackendKind::from_id`, replacing the hand-written
  46-arm id match in the Tauri layer. A test keeps the list exhaustive.
- **Hold a Windows update by its KB number.** Its native id has to be
  `<guid>.<revision>` — that is what the Update Agent accepts, and pinning the
  exact revision is required by the backend contract — but nobody holds an
  update by GUID. `PackageId` now carries an optional alias that the policy
  engine also matches, so `odysync hold KB5101650` works. The alias is
  deliberately excluded from equality and hashing: `PackageId` is a map key and
  correlates a scan result with its apply outcome, so a label must not change
  identity.
- **`odysync pause <backend> --days N` and `odysync resume <backend>`.** A
  deadline rather than an off switch — "off" gets set during one bad week and
  is still off a year later, which is how machines end up unpatched. An
  unparseable deadline in a hand-edited config is treated as *expired* rather
  than permanent, so a typo cannot silently stop security updates forever.
- **A Windows Update card on the Updates page**, breaking pending updates down
  by class — security & quality, Defender definitions, drivers, feature
  upgrades — with the blocking reason per row. The generic list flattens a real
  distinction: on an unelevated run every Windows update lands in *skipped*, so
  13 pending security updates sat inside a list of 49 skipped entries and read
  as "nothing to do".
- An empty or whitespace-only pattern in `exclude` or `holds` now matches
  nothing. It previously compared equal to a package whose native id was
  empty, and silently skipping an update is the exact failure the policy engine
  exists to prevent.
- `odysync backends` now names **who** verifies each backend's payloads —
  winget, apt, the Windows Update Agent — instead of implying Odysync did.
  Odysync almost never holds an installer file: the package manager downloads
  and validates it inside its own process. AppImage is reported as *not
  verified*, with the reason.
- **Disk cleanup.** `odysync clean` measures ten categories — temp files,
  thumbnail caches, Recycle Bin, error reports, crash dumps, Windows Update
  downloads, Delivery Optimization, browser caches, superseded components,
  `Windows.old` — and deletes nothing. `--apply` is required to remove
  anything, `--only` to touch a category that is not safe by default, and
  anything irreversible is named individually before the prompt.
  - Three independent path checks guard every deletion: roots are filtered
    through `is_safe_cleanup_root` so an unset `%LOCALAPPDATA%` cannot collapse
    one into `\Temp`; the walk never follows a directory symlink, so a junction
    inside a cache cannot lead it elsewhere; and each path is re-checked with
    `is_within` immediately before removal.
  - Browser caches are per profile and **refused while the browser is
    running**. Only `Cache`, `Code Cache`, `GPUCache` and `cache2` — never
    `Cookies`, `Login Data` or `Network`. A test asserts no declared directory
    is a credential store.
  - `Windows.old` is measured and never deleted: it is owned by
    TrustedInstaller, and a partial reimplementation of Disk Cleanup would
    leave the tree in a state neither tool understands.
  - `DISM /StartComponentCleanup` runs **without** `/ResetBase`, which would
    additionally make every installed update permanently un-uninstallable.
- **`odysync optimize-disk`** — `Optimize-Volume`, TRIM on SSD and defrag on
  HDD, chosen from the media type with no override. Defragmenting an SSD writes
  the whole drive for no benefit.
- **`odysync self-check`** reports whether a newer Odysync exists, comparing
  versions with the same algebra the policy engine uses rather than as strings.
  It **refuses to install one**: downloading an unsigned executable and running
  it elevated is the same supply-chain hole the v1 rewrite existed to close, so
  code signing comes first. A test enforces that refusal.
- **The daemon no longer scans on battery.** A scan spawns one process per
  detected backend — over thirty on a well-equipped Windows machine — and doing
  that hourly drains a laptop for nothing. `--on-battery` opts back in, and an
  explicit `--once` run always proceeds.
- The daemon logs its resident memory at startup, so the 15 MB idle target in
  `ROADMAP.md` §4 is measured rather than assumed.
- **Release signing wired into CI**, gated on a `SIGNING_ENABLED` repository
  variable so the workflow keeps working until the Azure Trusted Signing
  procurement completes and starts signing the moment it does. Both the CLI
  binaries and the NSIS installer are signed, with an RFC 3161 timestamp.
  `docs/SIGNING.md` covers the setup, the certificate choice and the ordering.
- SHA-256 checksums are now published for the installer, not just the CLI
  archives, and CI generates **winget manifests** for each release so Odysync
  becomes installable with `winget install`.
- **Driver backup and rollback.** `odysync drivers backup | list |
  rollback --to <id> | prune --keep <n>` exports the Windows driver store per
  package, with a manifest, and can re-add a saved package later. Exporting
  works unelevated; restoring does not.
  - Nothing parses a `pnputil` label — its output is fully localised and the
    console code page mangles non-ASCII on the way out. The parser reads
    values: `oem<n>.inf` is a published name in every language.
  - Automatic backup before applying driver updates is **off by default**:
    `DriverStore\FileRepository` measured 4.7 GB here, so an automatic export
    at the default retention would spend over ten gigabytes of the user's disk.
    `odysync apply` instead names the most recent backup, or says plainly that
    there is none. `driver-backup-before-apply` opts in.
  - Restore is not a forced downgrade, and says so on every run: Windows ranks
    driver packages, so a newer one still in the store can keep winning.
- Dependabot for cargo, npm and GitHub Actions, grouped weekly.
- `npm audit --audit-level=moderate` in the GUI CI job. Rust dependencies were
  audited by `cargo-audit` and `cargo-deny`; the 116 npm packages were not
  audited at all.

### Security
- **The offline cache refused nothing.** `download_and_cache` accepted an
  arbitrary URL from the front-end, including plaintext `http://`, where an
  installer can be replaced in transit — and `expected_sha256` is optional, so
  often nothing would have caught the swap. It is now HTTPS-only, and other
  schemes are refused.
- The offline cache is now the first real call site of `odysync-verify`. A
  download is staged under a `.partial` name, its Authenticode signature is
  checked, and only then is it moved into place. An **invalid** signature
  deletes the file and fails the download; unsigned is allowed but recorded in
  the manifest as `CachedSignature::Unsigned` rather than passing silently.
- A malformed `expected_sha256` is rejected as a caller error instead of
  degrading into an ordinary "digest did not match".

### Fixed
- **No driver could ever be installed.** The driver backend set
  `available = Version::parse("{update_guid}.{revision}")`, which collapses to
  the GUID's first block and parses as `Version::Unknown`. The policy engine
  blocks unknown versions and `apply` refused them outright, so drivers were
  listed and never installable. Windows updates now carry an orderable
  `0` → revision pair instead.
- **Driver installs never downloaded and never accepted a EULA.** The install
  path went straight from `SetUpdates` to `Install`, which fails with
  `WU_E_NOT_DOWNLOADED` unless Windows had already cached the update.
- **A failed search discarded valid results.** `orcFailed` was treated as "no
  updates", but the Windows Update Agent returns that code alongside a
  populated collection when one source in the aggregate fails. On the machine
  this was found on, that meant throwing away 17 pending updates.
- **Windows Update appeared to require elevation, and did not.** The WUA
  backends activated the COM object with `CLSCTX_LOCAL_SERVER`, forcing
  out-of-process activation that an unelevated caller may not perform —
  `E_ACCESSDENIED`. With `CLSCTX_ALL` the search runs unelevated, so an
  ordinary user now sees pending security updates and the reason they cannot
  be applied yet, instead of an empty page.
- **`RunReport::reboot_required` was never set to `true`.** It had three
  display sites in the GUI, one in the CLI renderer, and no assignment
  anywhere. The runner now asks the OS through `platform::reboot_pending`,
  which covers every backend rather than only the one that installed.
- **The npm and VS Code backends never worked on Windows.** `CreateProcess`
  only appends `.exe` when searching `PATH`; npm ships as `npm.cmd` and the VS
  Code CLI as `code.cmd`, so both reported themselves unavailable on every
  Windows host. `proc::resolve_program` now walks `PATH` against `PATHEXT`
  without routing through a shell.
- Duplicate Windows Update offerings — the same Defender signature listed once
  per servicing channel — are deduplicated on identity.
- The GUI lockfile version, which had drifted to `2.0.0-alpha.1` against a
  `2.1.0` `package.json`.

### Removed
- The v1 Python implementation (`legacy/`, 23 files). The Rust CLI has had
  feature parity since Phase 2, and this was the last open item on the
  rewrite roadmap. The Python tool remains available at the `v1.3.0` tag.

## [2.1.0]

### Added
- **Security page** — posture and indicator-of-compromise audit across five
  sections (Defender, persistence, integrity, network, hardening). Drives
  Microsoft Defender for malware scanning rather than implementing an engine;
  each section fails independently so a failure is never mistaken for a clean
  result. Remediation quarantines instead of deleting, refuses paths under
  `C:\Windows` or `Program Files`, and requires explicit confirmation.
- **Hardware Updates page** — drivers, firmware and vendor tools, grouped, with
  a separate confirmation step for firmware and a forced restore point.
- Start with Windows, optionally minimised to the tray (`--minimized`).
- `Backend::list_installed()` — a real inventory call, implemented for winget,
  chocolatey, scoop, pip, npm, cargo, dotnet and VS Code.
- Log viewer auto-scroll; error boundaries and frontend crash reporting into
  `odysync.log`.

### Fixed
- **Saving settings reset the entire config**, destroying `policy.holds` and
  `policy.exclude`: `Config` serializes kebab-case, the GUI posted snake_case,
  and `#[serde(default)]` with no `deny_unknown_fields` read that as "all
  fields absent". A held package silently became updatable again.
- **Arbitrary file deletion** via `remove_offline_entry`: an unvalidated
  `filename` from `manifest.json` was joined to the cache directory, and an
  absolute path there discards the base entirely.
- **PowerShell command injection** in `toggle_startup_program`, which
  interpolated registry-sourced strings unescaped; the same function referenced
  an undefined `$enable`, so entries could be disabled but never re-enabled.
- Every page refetched on navigation, losing state and re-scanning in a loop.
- `restore_backup` used the list index as the restore-point sequence number.
- Update history was never written (`Runner::with_history` had no call sites)
  and used a different config directory than everything else.
- "Installed Packages" listed only *upgradable* packages.
- Backend availability was re-probed (~36 process spawns) on every page load
  and always reported `true`.
- Failures reported as facts: a denied restore-point query as "none found", a
  disabled System Protection as the 24-hour throttle, unexpanded `%SystemRoot%`
  paths as deleted files, and an unparsed `{"value":[…]}` collection as
  "Defender absent or superseded by a third-party AV".
- `Remove-MpThreat -ThreatID` — no such parameter exists.

### Changed
- Severity policy: "unsigned", "outside `C:\Windows`" and "user-writable" are
  treated as context rather than signals, since per-user installs are how most
  software ships and self-built binaries are unsigned by definition. Only real
  indicators escalate. Handled Defender detections that never executed drop to
  informational; ones that *ran* keep full severity.
- Apply outcomes expose a stable status discriminant instead of `Debug` output.
- `Config::max_retries` is now actually used by the runner.

## [Unreleased] - v2.0.0

### Added
- Complete Rust rewrite of the Python toolchain
- `odysync-core` crate: policy engine, version algebra, planner, runner, config
- `odysync-verify` crate: installer digest and signature verification
- `odysync-backends` crate: winget, msstore, Windows drivers, homebrew, apt, flatpak
- `odysync-cli` crate: the `odysync` CLI (scan, apply, backends, hold, unhold, config, maintain, schedule, unschedule, diagnostics, daemon)
- `odysync-gui` crate: Tauri v2 + React + TypeScript + TailwindCSS desktop GUI
  - Updates tab: scan, select, apply with dry-run and restore point options
  - Maintenance tab: temp cleanup, recycle bin, system health, startup programs
  - Schedule tab: create/remove daily/weekly scheduled tasks
  - Settings tab: policy toggles, exclusions, backend status, config save
  - Dark/light mode with system-following default
- `odysync daemon` command for background scan/apply loops
- System tray icon with Show/Scan/Quit menu
- CI: cargo-audit, cargo-deny, CycloneDX SBOM generation
- Release workflow: cross-platform CLI builds with SHA-256 checksums, Tauri GUI NSIS installer

### Changed
- Windows driver updates now use the built-in Windows Update Agent COM API
- Version comparison uses proper semver ordering instead of string comparison
- Failed updates no longer fall back to reinstalling from scratch
- README rewritten for v2

### Fixed
- Lexical version comparison trap (`1.10` vs `1.9`)
- Unknown-version upgrades that could sidegrade or downgrade packages
- Reinstall-on-failure that wiped working package state
- Supply-chain hole from runtime-installed PowerShell module
- `is_elevated()` now uses `OpenProcessToken` + `GetTokenInformation`

### Security
- Policy engine refuses downgrades, same-version reinstalls, and pre-releases by default
- Store apps refused while elevated; driver updates refused without elevation

## [1.3.0] - 2025-10-20
### Added
- Visible progress animation during silent and interactive installs.
- Upgrade-scan cache with TTL (default 15 minutes), configurable via settings.
- Profiles export/import via CLI and Menu.
- Microsoft Store Library helper to open updates page.
- Log files for every run in `%LOCALAPPDATA%\Odysync\logs\`.

### Changed
- Faster, more resilient winget parsing with graceful timeouts and cache fallback.
- Settings file now includes defaults and cache TTL.

### Fixed
- Menu responsiveness while scanning; clearer feedback when winget is slow.

## [1.2.0] - 2025-10-20
### Added
- Run summaries and exportable reports (`--report json|txt`, `--out <path>`)
- Profiles and non-interactive updates (`--profile <name>`, `--yes`)
- Diagnostics pack (`--diagnostics`, `--diag-out <zip>`)
- Pending reboot detection with safety warning
- Scheduling via Windows Task Scheduler (`--schedule weekly|monthly`, `--time`, `--task-name`, `--unschedule`)
- EXE-first build flow and build script
- Modular package structure under `src/`

### Changed
- Smarter handling of Microsoft Store apps with context guidance
- Aggregated results for winget updates (updated, interactive, reinstalled, skipped, store-skipped, failed)
- Expanded README and troubleshooting

### Fixed
- Encoding issues by enforcing UTF-8 in PowerShell and console

### Notes
- No telemetry; privacy by default