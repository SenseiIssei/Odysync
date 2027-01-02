<!-- Written by site/build.py from site/pl.json. Change it there. -->
<div>

# Odysync

**Dba o aktualność twoich programów. I sprawdza, od kogo jest aktualizacja.**

Odysync aktualizuje programy i sterowniki oraz usuwa zbędne pliki, a jeśli chcesz, robi to sam. Aktualizacje pobiera prosto od producentów.

Za darmo i open source. Bez reklam, bez konta, bez telemetrii.

**[Pobierz dla Windows](https://github.com/SenseiIssei/Odysync/releases/latest)** · [macOS, Linux i wiersz poleceń](https://github.com/SenseiIssei/Odysync/releases/latest) · [Co nowego](https://github.com/SenseiIssei/Odysync/releases/latest) · [Website](https://senseiissei.github.io/Odysync/pl/)

```sh
winget install SenseiIssei.Odysync
```

<sub>[English](../../README.md) · [Deutsch](README.de.md) · [Español](README.es.md) · [Français](README.fr.md) · [Português](README.pt.md) · [Italiano](README.it.md) · [Nederlands](README.nl.md) · **Polski** · [Čeština](README.cs.md) · [Русский](README.ru.md) · [Українська](README.uk.md) · [Türkçe](README.tr.md) · [العربية](README.ar.md) · [简体中文](README.zh.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [हिन्दी](README.hi.md) · [Bahasa Indonesia](README.id.md)</sub>

<picture>
  <source media="(prefers-reduced-motion: reduce) and (prefers-color-scheme: dark)" srcset="../../site/img/home-pl-dark.webp">
  <source media="(prefers-reduced-motion: reduce) and (prefers-color-scheme: light)" srcset="../../site/img/home-pl-light.webp">
  <source media="(prefers-color-scheme: dark)" srcset="../../site/img/care-pl-dark.webp">
  <img src="../../site/img/care-pl-light.webp" alt="Odysync zajmuje się komputerem: jedno kliknięcie, cztery aktualizacje zostają zainstalowane, a 7 GB zbędnych plików usunięte" width="900">
</picture>

<sub>Strona główna mówi, w jakim stanie jest komputer i co na ciebie czeka. Tu z przykładowymi danymi.</sub>

## Czym się zajmuje

**Programy**<br>
Znajduje nowe wersje i je instaluje. Jeśli program jest otwarty, Odysync prosi go o zamknięcie albo czeka, aż skończysz. Tutaj możesz też instalować i odinstalowywać programy.

**Sterowniki**<br>
Z Windows Update albo prosto od NVIDII. Najpierw zapisywany jest obecny sterownik, a bez twojej zgody nic się nie instaluje.

**Zbędne pliki**<br>
Pliki tymczasowe, pamięć podręczna, duże i powtarzające się pliki, stare instalatory oraz to, co zostało po odinstalowanych programach. Najpierw widzisz rozmiar, potem wybierasz, co usunąć.

**Wszystko automatycznie**<br>
Codziennie albo co tydzień, gdy nikogo nie ma przy komputerze. Nie na baterii i nie podczas gry, filmu ani prezentacji.

**Przegląd**<br>
Jakie urządzenia są w komputerze i jakich sterowników używają, które foldery zajmują miejsce, który program używa danego pliku i co uruchamia się razem z Windows.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../site/img/updates-pl-dark.webp">
  <img src="../../site/img/updates-pl-light.webp" alt="Lista aktualizacji ze źródłem, starą i nową wersją" width="900">
</picture>

<sub>Każda aktualizacja pokazuje źródło i obie wersje.</sub>

## Zanim instalator może się uruchomić

Oba pliki mają ważny podpis. Tylko jeden pochodzi od Mozilli.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../site/img/signatures-pl-dark.svg">
  <img src="../../site/img/signatures-pl-light.svg" alt="Oba pliki mają ważny podpis. Tylko jeden pochodzi od Mozilli." width="900">
</picture>

Odysync sprawdza każdy instalator, który pobiera. Jeśli coś z tej listy się nie zgadza, przerywa.

1. **Wersja**: To dokładnie ta, na którą się zgadzasz, a nie inna, która wyszła w międzyczasie.
2. **Adres**: Plik pochodzi od producenta i przez całą drogę idzie szyfrowanym połączeniem.
3. **Plik**: Na czas sprawdzania jest zablokowany, żeby nikt nie mógł go podmienić.
4. **Suma kontrolna**: Zgadza się z sumą producenta, jeśli ją publikuje.
5. **Podpis**: Jest ważny i należy do oczekiwanego producenta. Ważny podpis kogoś innego nie wystarczy.

## Programy prosto od producenta: 113

W systemie Windows Odysync zna te programy bez żadnego menedżera pakietów. Jeśli używasz winget, Chocolatey lub Scoop, może aktualizować także ich programy. W macOS i Linuksie współpracuje z Homebrew, apt, dnf, pacman, Flatpak i innymi.

<details>
<summary>Pokaż wszystkie programy</summary>

.NET Desktop Runtime, Anki, Anytype, AppFlowy, Audacity, AusweisApp, Bambu Studio, Beekeeper Studio, Beeper, Bruno, calibre, Canva, CMake, CPU-Z, Cryptomator, Cyberduck, DBeaver Community, draw.io, ElegooSlicer, Ente Photos, FastStone Image Viewer, FastStone Photo Resizer, GIMP, Git for Windows, Git LFS, GitHub CLI, Go, Google Chrome, Greenshot, HandBrake, HeidiSQL, HWMonitor, Jan, Joplin, Kdenlive, KeePassXC, KopiaUI, Krita, LibreOffice, LocalSend, Logseq, Mattermost, MediaInfo, Microsoft Azure CLI, Microsoft Azure Storage Explorer, Microsoft Visual C++ v14 Redistributable, Modrinth App, MongoDB Compass, Moonlight, Mozilla Firefox, Mozilla Firefox ESR, Mozilla Thunderbird, Mozilla Thunderbird ESR, Mp3tag, MuseScore Studio, MusicBrainz Picard, NAPS2, Nextcloud Desktop, Node.js, Notepad++, Notion, Notion Calendar, OBS Studio, Obsidian, Ollama, ONLYOFFICE Desktop Editors, OpenShot Video Editor, OrcaSlicer, Pale Moon, PDF-XChange Editor, PDFgear, PDFsam Basic, PicPick, Plex, Podman Desktop, Portfolio Performance, PowerShell 7, PowerToys, Proton VPN, PrusaSlicer, PuTTY, Revo Uninstaller, Rocket.Chat, RustDesk, Session, Shotcut, Signal, Simplenote, Slack, Standard Notes, Streamlabs Desktop, TeamSpeak 3 Client, Telegram Desktop, Thorium Reader, Todoist, Trezor Suite, Tuta Mail, Visual Studio Code, Vivaldi, VLC media player, Vortex, WinDirStat, WinMerge, Wireshark, WizTree, XMedia Recode, XnConvert, XnView MP, Yaak, Yubico Authenticator, Zed, Zoom Workplace, Zotero

</details>

[Brakuje programu? Napisz do mnie na GitHubie.](https://github.com/SenseiIssei/Odysync/issues/new/choose)

## Czego nie rusza

- Żadnego czyszczenia rejestru. Nie daje nic mierzalnego, a może uszkodzić Windows.
- Żadnego przyspieszania RAM. Opróżnianie pamięci spowalnia komputer, zamiast go przyspieszać.
- Żadnych sterowników z kolekcji innych firm.
- Historia przeglądarki i ciasteczka zostają. Czyszczona jest tylko pamięć podręczna.

## Windows i macOS pokażą ostrzeżenie

Sam Odysync nie jest jeszcze podpisany, dlatego oba systemy ostrzegają przy instalacji. W Windows wybierz „Więcej informacji”, a potem „Uruchom mimo to”. W macOS zezwól na to w ustawieniach „Prywatność i ochrona”. GitHub buduje każdy plik z publicznego kodu źródłowego. Możesz to sprawdzić wierszem poleceń GitHuba:

```sh
gh attestation verify <file> -R SenseiIssei/Odysync
```

## Warto wiedzieć

**Czy potrzebne są uprawnienia administratora?**<br>
Aplikacja działa bez nich. Windows pyta, gdy aktualizacja jest instalowana dla wszystkich użytkowników komputera.

**Co wysyła Odysync?**<br>
Do mnie nic. Żeby znaleźć aktualizacje, pyta producentów twoich programów, a oni widzą twój adres IP, jak przy każdej stronie internetowej.

**Czy mogę najpierw tylko popatrzeć?**<br>
Tak. Wiersz poleceń nie wymaga instalacji: „odysync scan” pokazuje aktualizacje, a „odysync clean” mierzy zbędne pliki. Żadne z nich niczego nie zmienia.

**Który system jest najlepiej przetestowany?**<br>
Windows. Przed każdą wersją na maszynach testowych odbywają się prawdziwe instalacje. W macOS i Linuksie sprawdzono mniej.

## Więcej po angielsku

[Wszystkie funkcje](../../docs/features.md) · [Wszystkie polecenia](../../docs/command-line.md) · [Samodzielna kompilacja](../../docs/building.md) · [Prywatność](../../docs/PRIVACY.md) · [MIT](../../LICENSE) · [GitHub Sponsors](https://github.com/sponsors/SenseiIssei) · [PayPal](https://paypal.me/DevMercySF) · [Ko-fi](https://ko-fi.com/senseiissei)

<sub>Tego tłumaczenia nie sprawdził jeszcze nikt, dla kogo polski jest językiem ojczystym. Jeśli coś brzmi źle, napisz do mnie na GitHubie.</sub>

<sub>Nazwy programów należą do ich producentów.</sub>

</div>
