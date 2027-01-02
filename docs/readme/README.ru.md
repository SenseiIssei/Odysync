<!-- Written by site/build.py from site/ru.json. Change it there. -->
<div>

# Odysync

**Поддерживает программы в актуальном состоянии. И проверяет, от кого пришло обновление.**

Odysync обновляет программы и драйверы и удаляет ненужные файлы, при желании полностью сам. Обновления он берёт напрямую у производителей.

Бесплатно, с открытым кодом. Без рекламы, без аккаунта, без телеметрии.

**[Скачать для Windows](https://github.com/SenseiIssei/Odysync/releases/latest)** · [macOS, Linux и командная строка](https://github.com/SenseiIssei/Odysync/releases/latest) · [Что нового](https://github.com/SenseiIssei/Odysync/releases/latest) · [Website](https://senseiissei.github.io/Odysync/ru/)

```sh
winget install SenseiIssei.Odysync
```

<sub>[English](../../README.md) · [Deutsch](README.de.md) · [Español](README.es.md) · [Français](README.fr.md) · [Português](README.pt.md) · [Italiano](README.it.md) · [Nederlands](README.nl.md) · [Polski](README.pl.md) · [Čeština](README.cs.md) · **Русский** · [Українська](README.uk.md) · [Türkçe](README.tr.md) · [العربية](README.ar.md) · [简体中文](README.zh.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [हिन्दी](README.hi.md) · [Bahasa Indonesia](README.id.md)</sub>

<picture>
  <source media="(prefers-reduced-motion: reduce) and (prefers-color-scheme: dark)" srcset="../../site/img/home-ru-dark.webp">
  <source media="(prefers-reduced-motion: reduce) and (prefers-color-scheme: light)" srcset="../../site/img/home-ru-light.webp">
  <source media="(prefers-color-scheme: dark)" srcset="../../site/img/care-ru-dark.webp">
  <img src="../../site/img/care-ru-light.webp" alt="Odysync всё делает сам: один щелчок, и четыре обновления установлены, а 7 ГБ ненужных файлов удалены" width="900">
</picture>

<sub>Главная страница показывает, как дела у компьютера и что вас ждёт. Здесь с примерными данными.</sub>

## О чём он заботится

**Программы**<br>
Находит новые версии и устанавливает их. Если программа открыта, Odysync просит её закрыться или ждёт, пока вы закончите. Здесь же можно установить новые программы и удалить старые.

**Драйверы**<br>
Из Windows Update или напрямую от NVIDIA. Сначала сохраняется текущий драйвер, и без вашего согласия ничего не устанавливается.

**Ненужные файлы**<br>
Временные файлы, кэш, большие файлы, дубликаты, старые установщики и то, что осталось от удалённых программ. Сначала вы видите размер, а потом решаете, что удалить.

**Всё само**<br>
Каждый день или каждую неделю, пока за компьютером никого нет. Не при питании от батареи и не во время игры, фильма или презентации.

**Обзор**<br>
Какие устройства есть в компьютере и какие драйверы они используют, какие папки занимают место, какая программа использует файл и что запускается вместе с Windows.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../site/img/updates-ru-dark.webp">
  <img src="../../site/img/updates-ru-light.webp" alt="Список обновлений с источником, старой и новой версией" width="900">
</picture>

<sub>У каждого обновления указаны источник и обе версии.</sub>

## Прежде чем установщик запустится

У обоих файлов действительная подпись. Но от Mozilla только один.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../site/img/signatures-ru-dark.svg">
  <img src="../../site/img/signatures-ru-light.svg" alt="У обоих файлов действительная подпись. Но от Mozilla только один." width="900">
</picture>

Odysync проверяет каждый установщик, который скачивает. Если хоть один пункт не сходится, он останавливается.

1. **Версия**: Именно та, на которую вы согласились, а не другая, вышедшая за это время.
2. **Адрес**: Файл пришёл от производителя, на всём пути по зашифрованному соединению.
3. **Файл**: На время проверки он заблокирован, чтобы никто не мог его подменить.
4. **Контрольная сумма**: Совпадает с суммой производителя, если он её публикует.
5. **Подпись**: Действительна и принадлежит ожидаемому производителю. Действительной подписи кого-то другого недостаточно.

## Программы напрямую от производителя: 113

В Windows Odysync знает эти программы без всякого менеджера пакетов. Если вы пользуетесь winget, Chocolatey или Scoop, он может обновлять и их программы. В macOS и Linux он работает с Homebrew, apt, dnf, pacman, Flatpak и другими.

<details>
<summary>Показать все программы</summary>

.NET Desktop Runtime, Anki, Anytype, AppFlowy, Audacity, AusweisApp, Bambu Studio, Beekeeper Studio, Beeper, Bruno, calibre, Canva, CMake, CPU-Z, Cryptomator, Cyberduck, DBeaver Community, draw.io, ElegooSlicer, Ente Photos, FastStone Image Viewer, FastStone Photo Resizer, GIMP, Git for Windows, Git LFS, GitHub CLI, Go, Google Chrome, Greenshot, HandBrake, HeidiSQL, HWMonitor, Jan, Joplin, Kdenlive, KeePassXC, KopiaUI, Krita, LibreOffice, LocalSend, Logseq, Mattermost, MediaInfo, Microsoft Azure CLI, Microsoft Azure Storage Explorer, Microsoft Visual C++ v14 Redistributable, Modrinth App, MongoDB Compass, Moonlight, Mozilla Firefox, Mozilla Firefox ESR, Mozilla Thunderbird, Mozilla Thunderbird ESR, Mp3tag, MuseScore Studio, MusicBrainz Picard, NAPS2, Nextcloud Desktop, Node.js, Notepad++, Notion, Notion Calendar, OBS Studio, Obsidian, Ollama, ONLYOFFICE Desktop Editors, OpenShot Video Editor, OrcaSlicer, Pale Moon, PDF-XChange Editor, PDFgear, PDFsam Basic, PicPick, Plex, Podman Desktop, Portfolio Performance, PowerShell 7, PowerToys, Proton VPN, PrusaSlicer, PuTTY, Revo Uninstaller, Rocket.Chat, RustDesk, Session, Shotcut, Signal, Simplenote, Slack, Standard Notes, Streamlabs Desktop, TeamSpeak 3 Client, Telegram Desktop, Thorium Reader, Todoist, Trezor Suite, Tuta Mail, Visual Studio Code, Vivaldi, VLC media player, Vortex, WinDirStat, WinMerge, Wireshark, WizTree, XMedia Recode, XnConvert, XnView MP, Yaak, Yubico Authenticator, Zed, Zoom Workplace, Zotero

</details>

[Не хватает программы? Напишите мне на GitHub.](https://github.com/SenseiIssei/Odysync/issues/new/choose)

## Чего он не трогает

- Никакой чистки реестра. Измеримой пользы от неё нет, а Windows она может сломать.
- Никакого ускорения памяти. Очистка памяти замедляет компьютер, а не ускоряет.
- Никаких драйверов из сторонних сборников.
- История браузера и cookie остаются. Очищается только кэш.

## Windows и macOS покажут предупреждение

Сам Odysync пока не подписан, поэтому обе системы предупреждают при установке. В Windows выберите «Подробнее», затем «Выполнить в любом случае». В macOS разрешите запуск в разделе «Конфиденциальность и безопасность». GitHub собирает каждый файл из открытого исходного кода. Это можно проверить через командную строку GitHub:

```sh
gh attestation verify <file> -R SenseiIssei/Odysync
```

## Полезно знать

**Нужны ли права администратора?**<br>
Приложение работает без них. Windows спросит, если обновление устанавливается для всех пользователей компьютера.

**Что отправляет Odysync?**<br>
Мне ничего. Чтобы найти обновления, он обращается к производителям ваших программ, и они видят ваш IP-адрес, как при посещении любого сайта.

**Можно сначала просто посмотреть?**<br>
Да. Командную строку не нужно устанавливать: «odysync scan» показывает обновления, а «odysync clean» подсчитывает размер ненужных файлов. Ни та, ни другая команда ничего не меняет.

**Какая система проверена лучше всего?**<br>
Windows. Перед выпуском каждой версии на тестовых машинах проходят настоящие установки. В macOS и Linux проверено меньше.

## Подробнее на английском

[Все функции](../../docs/features.md) · [Все команды](../../docs/command-line.md) · [Собрать самому](../../docs/building.md) · [Конфиденциальность](../../docs/PRIVACY.md) · [MIT](../../LICENSE) · [GitHub Sponsors](https://github.com/sponsors/SenseiIssei) · [PayPal](https://paypal.me/DevMercySF) · [Ko-fi](https://ko-fi.com/senseiissei)

<sub>Этот перевод ещё не проверял носитель языка. Если что-то звучит неправильно, напишите мне на GitHub.</sub>

<sub>Названия программ принадлежат их производителям.</sub>

</div>
