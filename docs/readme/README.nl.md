<!-- Written by site/build.py from site/nl.json. Change it there. -->
<div>

# Odysync

**Houdt je programma’s bij de tijd. En controleert van wie de update komt.**

Odysync werkt programma’s en stuurprogramma’s bij en ruimt rommel op, vanzelf als je dat wilt. De updates komen rechtstreeks van de makers.<br>
Gratis en open source. Geen reclame, geen account, geen telemetrie.

### [⬇ Downloaden voor Windows](https://github.com/SenseiIssei/Odysync/releases/latest)

[macOS, Linux en opdrachtregel](https://github.com/SenseiIssei/Odysync/releases/latest) · [Website](https://senseiissei.github.io/Odysync/nl/) · [Wat is er nieuw](https://github.com/SenseiIssei/Odysync/releases/latest)

[English](../../README.md) · [Deutsch](README.de.md) · [Español](README.es.md) · [Français](README.fr.md) · [Português](README.pt.md) · [Italiano](README.it.md) · **Nederlands** · [Polski](README.pl.md) · [Čeština](README.cs.md) · [Русский](README.ru.md) · [Українська](README.uk.md) · [Türkçe](README.tr.md) · [العربية](README.ar.md) · [简体中文](README.zh.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [हिन्दी](README.hi.md) · [Bahasa Indonesia](README.id.md)

> Dit is de korte versie. De volledige lijst met functies, alle opdrachten en het zelf bouwen staan in de Engelse README. [English README](../../README.md)

> Deze vertaling is nog niet door een moedertaalspreker nagekeken. Klinkt er iets niet goed, laat het me weten op GitHub.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../site/img/home-nl-dark.webp">
  <img src="../../site/img/home-nl-light.webp" alt="Startpagina van Odysync: drie updates staan klaar en er kan 7 GB worden vrijgemaakt" width="900">
</picture>

<sub>De startpagina vertelt hoe het met de computer gaat en wat er op je wacht. Hier met voorbeeldgegevens.</sub>

## Waar het voor zorgt

- **Programma’s**: Vindt nieuwe versies en installeert ze. Is een programma open, dan vraagt Odysync het om te sluiten of wacht het tot je klaar bent. Verwijderen kan hier ook.
- **Stuurprogramma’s**: Via Windows Update of rechtstreeks van NVIDIA. Het huidige stuurprogramma wordt eerst bewaard, en er wordt niets geïnstalleerd zonder jouw akkoord.
- **Overbodige bestanden**: Tijdelijke bestanden, caches, grote en dubbele bestanden. Je ziet eerst de grootte en kiest dan wat weg mag.
- **Alles vanzelf**: Dagelijks of wekelijks, als er niemand achter de computer zit. Niet op de accu en niet tijdens een spel, film of presentatie.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../site/img/updates-nl-dark.webp">
  <img src="../../site/img/updates-nl-light.webp" alt="Lijst met updates met bron, oude en nieuwe versie" width="900">
</picture>

<sub>Bij elke update staan de bron en beide versies.</sub>

## Voordat een installatiebestand mag starten

Odysync controleert elk installatiebestand dat het downloadt. Klopt een van deze punten niet, dan stopt het.

1. **De versie**: Het is precies de versie waarmee je akkoord ging, niet een andere die intussen is uitgekomen.
2. **Het adres**: Het bestand komt van de maker, de hele weg via een versleutelde verbinding.
3. **Het bestand**: Het is tijdens de controle vergrendeld, zodat niemand het kan verwisselen.
4. **De controlesom**: Die klopt met die van de maker, als die er een publiceert.
5. **De handtekening**: Die is geldig en hoort bij de maker die Odysync verwacht. Een geldige handtekening van iemand anders is niet genoeg.

## 71 programma’s, rechtstreeks van de maker

Op Windows kent Odysync deze programma’s zonder pakketbeheerder. Gebruik je winget, Chocolatey of Scoop, dan kan het ook hun programma’s bijwerken. Op macOS en Linux werkt het met Homebrew, apt, dnf, pacman, Flatpak en andere.

.NET Desktop Runtime, Anki, Arduino IDE, Audacity, Bambu Studio, Beekeeper Studio, Bruno, calibre, CMake, Cryptomator, DBeaver Community, draw.io, GIMP, Git for Windows, Git LFS, GitHub CLI, Go, Google Chrome, Greenshot, HandBrake, HeidiSQL, Joplin, KeePassXC, Krita, LibreOffice, LocalSend, Mattermost, Microsoft Azure CLI, Microsoft Azure Storage Explorer, Microsoft Visual C++ v14 Redistributable, MongoDB Compass, Moonlight, Mozilla Firefox, Mozilla Firefox ESR, Mozilla Thunderbird, Mozilla Thunderbird ESR, MuseScore Studio, Nextcloud Desktop, Node.js, Notepad++, Notion, OBS Studio, Obsidian, Ollama, ONLYOFFICE Desktop Editors, OpenShot Video Editor, OrcaSlicer, PDFsam Basic, Podman Desktop, PowerShell 7, PowerToys, Proton VPN, PuTTY, Raspberry Pi Imager, Rocket.Chat, RustDesk, Shotcut, Signal, Slack, Telegram Desktop, Trezor Suite, Visual Studio Code, Vivaldi, VLC media player, WinDirStat, WinMerge, Wireshark, Yubico Authenticator, Zed, Zoom Workplace, Zotero

[Ontbreekt er een programma? Laat het me weten op GitHub.](https://github.com/SenseiIssei/Odysync/issues/new/choose)

## Waar het van afblijft

- Geen registeropschoner. Die levert niets meetbaars op en kan Windows beschadigen.
- Geen RAM-versneller. Geheugen leegmaken maakt een computer langzamer, niet sneller.
- Geen stuurprogramma’s uit verzamelingen van derden.
- Je geschiedenis en cookies blijven staan. Alleen caches worden geleegd.

## Windows en macOS geven een waarschuwing

Odysync zelf is nog niet ondertekend, daarom waarschuwen beide systemen bij het installeren. Kies op Windows ‘Meer informatie’ en dan ‘Toch uitvoeren’. Sta het op macOS toe bij ‘Privacy en beveiliging’. GitHub bouwt elk bestand uit de openbare broncode. Dat kun je nagaan met de opdrachtregel van GitHub:

```sh
gh attestation verify <file> -R SenseiIssei/Odysync
```

## Goed om te weten

**Zijn er beheerdersrechten nodig?**<br>
De app werkt zonder. Windows vraagt erom als een update voor alle gebruikers van de computer wordt geïnstalleerd.

**Wat verstuurt Odysync?**<br>
Naar mij niets. Om updates te vinden vraagt het de makers van je programma’s, en die zien je IP-adres, zoals bij elke website.

**Kan ik eerst kijken zonder iets te veranderen?**<br>
Ja. De opdrachtregel hoef je niet te installeren: ‘odysync scan’ toont updates en ‘odysync clean’ meet de overbodige bestanden. Geen van beide verandert iets.

**Welk systeem is het best getest?**<br>
Windows. Vóór elke versie draaien er echte installaties op testmachines. Op macOS en Linux is minder uitgeprobeerd.

---

[Privacy](../PRIVACY.md) · [MIT](../../LICENSE) · [Ko-fi](https://ko-fi.com/senseiissei)

<sub>Programmanamen zijn van hun makers.</sub>

</div>
