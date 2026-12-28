<!-- Written by site/build.py from site/ru.json. Change it there. -->
<div>

# Odysync

**Поддерживает программы в актуальном состоянии. И проверяет, от кого пришло обновление.**

Odysync обновляет программы и драйверы и удаляет ненужные файлы, при желании полностью сам. Обновления он берёт напрямую у производителей.<br>
Бесплатно, с открытым кодом. Без рекламы, без аккаунта, без телеметрии.

### [⬇ Скачать для Windows](https://github.com/SenseiIssei/Odysync/releases/latest)

[macOS, Linux и командная строка](https://github.com/SenseiIssei/Odysync/releases/latest) · [Website](https://senseiissei.github.io/Odysync/ru/) · [Что нового](https://github.com/SenseiIssei/Odysync/releases/latest)

[English](../../README.md) · [Deutsch](README.de.md) · [Español](README.es.md) · [Français](README.fr.md) · [Português](README.pt.md) · [Italiano](README.it.md) · [Nederlands](README.nl.md) · [Polski](README.pl.md) · [Čeština](README.cs.md) · **Русский** · [Українська](README.uk.md) · [Türkçe](README.tr.md) · [العربية](README.ar.md) · [简体中文](README.zh.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [हिन्दी](README.hi.md) · [Bahasa Indonesia](README.id.md)

> Это краткая версия. Полный список функций, все команды и описание сборки есть в README на английском. [English README](../../README.md)

> Этот перевод ещё не проверял носитель языка. Если что-то звучит неправильно, напишите мне на GitHub.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../site/img/home-ru-dark.webp">
  <img src="../../site/img/home-ru-light.webp" alt="Главная страница Odysync: готовы три обновления, можно освободить 7 ГБ" width="900">
</picture>

<sub>Главная страница показывает, как дела у компьютера и что вас ждёт. Здесь с примерными данными.</sub>

## О чём он заботится

- **Программы**: Находит новые версии и устанавливает их. Если программа открыта, Odysync просит её закрыться или ждёт, пока вы закончите. Здесь же программы можно удалить.
- **Драйверы**: Из Windows Update или напрямую от NVIDIA. Сначала сохраняется текущий драйвер, и без вашего согласия ничего не устанавливается.
- **Ненужные файлы**: Временные файлы, кэш, большие файлы и дубликаты. Сначала вы видите размер, а потом решаете, что удалить.
- **Всё само**: Каждый день или каждую неделю, пока за компьютером никого нет. Не при питании от батареи и не во время игры, фильма или презентации.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../site/img/updates-ru-dark.webp">
  <img src="../../site/img/updates-ru-light.webp" alt="Список обновлений с источником, старой и новой версией" width="900">
</picture>

<sub>У каждого обновления указаны источник и обе версии.</sub>

## Прежде чем установщик запустится

Odysync проверяет каждый установщик, который скачивает. Если хоть один пункт не сходится, он останавливается.

1. **Версия**: Именно та, на которую вы согласились, а не другая, вышедшая за это время.
2. **Адрес**: Файл пришёл от производителя, на всём пути по зашифрованному соединению.
3. **Файл**: На время проверки он заблокирован, чтобы никто не мог его подменить.
4. **Контрольная сумма**: Совпадает с суммой производителя, если он её публикует.
5. **Подпись**: Действительна и принадлежит ожидаемому производителю. Действительной подписи кого-то другого недостаточно.

## Программы напрямую от производителя: 41

В Windows Odysync знает эти программы без всякого менеджера пакетов. Если вы пользуетесь winget, Chocolatey или Scoop, он может обновлять и их программы. В macOS и Linux он работает с Homebrew, apt, dnf, pacman, Flatpak и другими.

.NET Desktop Runtime, Arduino IDE, Audacity, calibre, CMake, Cryptomator, DBeaver Community, draw.io, Git for Windows, GitHub CLI, Google Chrome, Greenshot, HandBrake, Joplin, KeePassXC, LocalSend, Microsoft Visual C++ v14 Redistributable, Mozilla Firefox, Mozilla Firefox ESR, Mozilla Thunderbird, Mozilla Thunderbird ESR, MuseScore Studio, Nextcloud Desktop, Node.js, Notepad++, OBS Studio, Obsidian, Ollama, ONLYOFFICE Desktop Editors, PDFsam Basic, PowerShell 7, PowerToys, Proton VPN, Raspberry Pi Imager, RustDesk, Shotcut, Slack, Telegram Desktop, Visual Studio Code, WinDirStat, WinMerge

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

---

[Конфиденциальность](../PRIVACY.md) · [MIT](../../LICENSE) · [Ko-fi](https://ko-fi.com/senseiissei)

<sub>Названия программ принадлежат их производителям.</sub>

</div>
