<!-- Written by site/build.py from site/de.json. Change it there. -->
<div>

# Odysync

**Hält deine Programme aktuell. Und prüft, von wem das Update kommt.**

Odysync aktualisiert Programme und Treiber und räumt Datenmüll auf, wenn du willst ganz von selbst. Die Updates holt es direkt beim Hersteller.

Kostenlos und Open Source. Keine Werbung, kein Konto, keine Telemetrie.

**[Für Windows herunterladen](https://github.com/SenseiIssei/Odysync/releases/latest)** · [macOS, Linux und Kommandozeile](https://github.com/SenseiIssei/Odysync/releases/latest) · [Was ist neu](https://github.com/SenseiIssei/Odysync/releases/latest) · [Website](https://senseiissei.github.io/Odysync/de/)

```sh
winget install SenseiIssei.Odysync
```

<sub>[English](../../README.md) · **Deutsch** · [Español](README.es.md) · [Français](README.fr.md) · [Português](README.pt.md) · [Italiano](README.it.md) · [Nederlands](README.nl.md) · [Polski](README.pl.md) · [Čeština](README.cs.md) · [Русский](README.ru.md) · [Українська](README.uk.md) · [Türkçe](README.tr.md) · [العربية](README.ar.md) · [简体中文](README.zh.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [हिन्दी](README.hi.md) · [Bahasa Indonesia](README.id.md)</sub>

<picture>
  <source media="(prefers-reduced-motion: reduce) and (prefers-color-scheme: dark)" srcset="../../site/img/home-de-dark.webp">
  <source media="(prefers-reduced-motion: reduce) and (prefers-color-scheme: light)" srcset="../../site/img/home-de-light.webp">
  <source media="(prefers-color-scheme: dark)" srcset="../../site/img/care-de-dark.webp">
  <img src="../../site/img/care-de-light.webp" alt="Odysync kümmert sich: ein Klick, vier Updates werden installiert und 7 GB Datenmüll gelöscht" width="900">
</picture>

<sub>Die Startseite zeigt, wie es dem Rechner geht und was auf dich wartet. Hier mit Beispieldaten.</sub>

## Darum kümmert es sich

**Programme**<br>
Findet neue Versionen und installiert sie. Ist ein Programm offen, bittet Odysync es, sich zu schließen, oder wartet, bis du fertig bist. Neue installieren und alte deinstallieren geht hier auch.

**Treiber**<br>
Über Windows Update oder direkt von NVIDIA. Der alte Treiber wird vorher gesichert, und installiert wird erst, wenn du zustimmst.

**Datenmüll**<br>
Temporäre Dateien, Zwischenspeicher, große und doppelte Dateien, alte Installationsdateien und was deinstallierte Programme zurücklassen. Du siehst zuerst die Größe und entscheidest, was weg kann.

**Alles von selbst**<br>
Täglich oder wöchentlich, während niemand am Rechner sitzt. Nicht im Akkubetrieb und nicht bei Spiel, Film oder Präsentation.

**Überblick**<br>
Welche Geräte im Rechner stecken und welchen Treiber sie nutzen, welche Ordner den Platz belegen, welches Programm eine Datei benutzt und was mit Windows startet.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../site/img/updates-de-dark.webp">
  <img src="../../site/img/updates-de-light.webp" alt="Liste der Programm-Updates mit Quelle, alter und neuer Version" width="900">
</picture>

<sub>Bei jedem Update stehen Quelle und beide Versionen.</sub>

## Bevor ein Installer starten darf

Beide Dateien sind gültig signiert. Nur eine davon kommt von Mozilla.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../site/img/signatures-de-dark.svg">
  <img src="../../site/img/signatures-de-light.svg" alt="Beide Dateien sind gültig signiert. Nur eine davon kommt von Mozilla." width="900">
</picture>

Odysync prüft jeden Installer, den es herunterlädt. Stimmt einer dieser Punkte nicht, bricht es ab.

1. **Die Version**: Es ist genau die, der du zugestimmt hast, und keine andere, die inzwischen erschienen ist.
2. **Die Adresse**: Die Datei kommt vom Hersteller, durchgehend über eine verschlüsselte Verbindung.
3. **Die Datei**: Sie ist während der Prüfung gesperrt, damit sie niemand austauschen kann.
4. **Die Prüfsumme**: Sie passt zu der des Herstellers, sofern er eine veröffentlicht.
5. **Die Signatur**: Sie ist gültig und gehört dem erwarteten Hersteller. Eine gültige Signatur von jemand anderem reicht nicht.

## 113 Programme, direkt vom Hersteller

Diese Programme kennt Odysync unter Windows ganz ohne Paketmanager. Nutzt du winget, Chocolatey oder Scoop, kann es auch deren Programme aktualisieren. Unter macOS und Linux arbeitet es mit Homebrew, apt, dnf, pacman, Flatpak und weiteren.

<details>
<summary>Alle Programme zeigen</summary>

.NET Desktop Runtime, Anki, Anytype, AppFlowy, Audacity, AusweisApp, Bambu Studio, Beekeeper Studio, Beeper, Bruno, calibre, Canva, CMake, CPU-Z, Cryptomator, Cyberduck, DBeaver Community, draw.io, ElegooSlicer, Ente Photos, FastStone Image Viewer, FastStone Photo Resizer, GIMP, Git for Windows, Git LFS, GitHub CLI, Go, Google Chrome, Greenshot, HandBrake, HeidiSQL, HWMonitor, Jan, Joplin, Kdenlive, KeePassXC, KopiaUI, Krita, LibreOffice, LocalSend, Logseq, Mattermost, MediaInfo, Microsoft Azure CLI, Microsoft Azure Storage Explorer, Microsoft Visual C++ v14 Redistributable, Modrinth App, MongoDB Compass, Moonlight, Mozilla Firefox, Mozilla Firefox ESR, Mozilla Thunderbird, Mozilla Thunderbird ESR, Mp3tag, MuseScore Studio, MusicBrainz Picard, NAPS2, Nextcloud Desktop, Node.js, Notepad++, Notion, Notion Calendar, OBS Studio, Obsidian, Ollama, ONLYOFFICE Desktop Editors, OpenShot Video Editor, OrcaSlicer, Pale Moon, PDF-XChange Editor, PDFgear, PDFsam Basic, PicPick, Plex, Podman Desktop, Portfolio Performance, PowerShell 7, PowerToys, Proton VPN, PrusaSlicer, PuTTY, Revo Uninstaller, Rocket.Chat, RustDesk, Session, Shotcut, Signal, Simplenote, Slack, Standard Notes, Streamlabs Desktop, TeamSpeak 3 Client, Telegram Desktop, Thorium Reader, Todoist, Trezor Suite, Tuta Mail, Visual Studio Code, Vivaldi, VLC media player, Vortex, WinDirStat, WinMerge, Wireshark, WizTree, XMedia Recode, XnConvert, XnView MP, Yaak, Yubico Authenticator, Zed, Zoom Workplace, Zotero

</details>

[Fehlt ein Programm? Schreib es mir auf GitHub.](https://github.com/SenseiIssei/Odysync/issues/new/choose)

## Davon lässt es die Finger

- Kein Registry-Cleaner. Er bringt nichts Messbares und kann Windows beschädigen.
- Kein RAM-Booster. Leergeräumter Speicher macht den Rechner langsamer, nicht schneller.
- Keine Treiber aus fremden Sammlungen.
- Browserverlauf und Cookies bleiben. Gelöscht werden nur Zwischenspeicher.

## Windows und macOS zeigen eine Warnung

Odysync selbst ist noch nicht signiert, deshalb warnen beide Systeme beim Installieren. Unter Windows wählst du „Weitere Informationen“ und dann „Trotzdem ausführen“. Unter macOS erlaubst du es in „Datenschutz & Sicherheit“. GitHub baut jede Datei aus dem öffentlichen Quelltext. Das kannst du mit der GitHub-Kommandozeile nachprüfen:

```sh
gh attestation verify <file> -R SenseiIssei/Odysync
```

## Gut zu wissen

**Braucht es Administratorrechte?**<br>
Die App läuft ohne. Windows fragt nach, wenn ein Update für alle Benutzer des Rechners installiert wird.

**Was sendet Odysync?**<br>
An mich nichts. Um Updates zu finden, fragt es bei den Herstellern deiner Programme nach. Die sehen dabei deine IP-Adresse, wie bei jeder Webseite.

**Kann ich erst nur schauen?**<br>
Ja. Die Kommandozeile braucht keine Installation: „odysync scan“ listet Updates auf, „odysync clean“ misst den Datenmüll. Beide ändern nichts.

**Welches System ist am besten getestet?**<br>
Windows. Vor jeder Version laufen dort echte Installationen auf Testrechnern. Unter macOS und Linux ist weniger ausprobiert.

## Mehr auf Englisch

[Alle Funktionen](../../docs/features.md) · [Alle Befehle](../../docs/command-line.md) · [Selbst bauen](../../docs/building.md) · [Datenschutz](../../docs/PRIVACY.md) · [MIT](../../LICENSE) · [GitHub Sponsors](https://github.com/sponsors/SenseiIssei) · [PayPal](https://paypal.me/DevMercySF) · [Ko-fi](https://ko-fi.com/senseiissei)

<sub>Programmnamen gehören ihren Herstellern.</sub>

</div>
