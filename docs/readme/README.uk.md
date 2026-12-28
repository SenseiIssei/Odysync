<!-- Written by site/build.py from site/uk.json. Change it there. -->
<div>

# Odysync

**Тримає ваші програми оновленими. І перевіряє, від кого надійшло оновлення.**

Odysync оновлює програми й драйвери та видаляє непотрібні файли, за бажання цілком самостійно. Оновлення він бере безпосередньо у виробників.<br>
Безкоштовно, з відкритим кодом. Без реклами, без облікового запису, без телеметрії.

### [⬇ Завантажити для Windows](https://github.com/SenseiIssei/Odysync/releases/latest)

[macOS, Linux і командний рядок](https://github.com/SenseiIssei/Odysync/releases/latest) · [Website](https://senseiissei.github.io/Odysync/uk/) · [Що нового](https://github.com/SenseiIssei/Odysync/releases/latest)

[English](../../README.md) · [Deutsch](README.de.md) · [Español](README.es.md) · [Français](README.fr.md) · [Português](README.pt.md) · [Italiano](README.it.md) · [Nederlands](README.nl.md) · [Polski](README.pl.md) · [Čeština](README.cs.md) · [Русский](README.ru.md) · **Українська** · [Türkçe](README.tr.md) · [العربية](README.ar.md) · [简体中文](README.zh.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [हिन्दी](README.hi.md) · [Bahasa Indonesia](README.id.md)

> Це коротка версія. Повний список функцій, усі команди та опис збирання є в README англійською. [English README](../../README.md)

> Цей переклад ще не перевіряв носій мови. Якщо щось звучить неправильно, напишіть мені на GitHub.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../site/img/home-uk-dark.webp">
  <img src="../../site/img/home-uk-light.webp" alt="Головна сторінка Odysync: три оновлення готові, можна звільнити 7 ГБ" width="900">
</picture>

<sub>Головна сторінка показує, як справи в комп’ютера і що на вас чекає. Тут із прикладами даних.</sub>

## Про що він дбає

- **Програми**: Знаходить нові версії та встановлює їх. Якщо програма відкрита, Odysync просить її закритися або чекає, доки ви закінчите. Тут програми можна й видалити.
- **Драйвери**: З Windows Update або безпосередньо від NVIDIA. Спершу зберігається поточний драйвер, і без вашої згоди нічого не встановлюється.
- **Непотрібні файли**: Тимчасові файли, кеш, великі файли та дублікати. Спершу ви бачите розмір, а потім вирішуєте, що видалити.
- **Усе автоматично**: Щодня або щотижня, коли за комп’ютером нікого немає. Не під час роботи від акумулятора та не під час гри, фільму чи презентації.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../site/img/updates-uk-dark.webp">
  <img src="../../site/img/updates-uk-light.webp" alt="Список оновлень із джерелом, старою та новою версією" width="900">
</picture>

<sub>Біля кожного оновлення вказано джерело й обидві версії.</sub>

## Перш ніж інсталятор запуститься

Odysync перевіряє кожен інсталятор, який завантажує. Якщо хоч один пункт не збігається, він зупиняється.

1. **Версія**: Саме та, на яку ви погодилися, а не інша, що вийшла тим часом.
2. **Адреса**: Файл надійшов від виробника, на всьому шляху через зашифроване з’єднання.
3. **Файл**: Під час перевірки він заблокований, щоб ніхто не міг його підмінити.
4. **Контрольна сума**: Збігається із сумою виробника, якщо він її публікує.
5. **Підпис**: Дійсний і належить очікуваному виробнику. Дійсного підпису когось іншого недостатньо.

## Програми безпосередньо від виробника: 41

У Windows Odysync знає ці програми без жодного менеджера пакетів. Якщо ви користуєтеся winget, Chocolatey або Scoop, він може оновлювати і їхні програми. У macOS та Linux він працює з Homebrew, apt, dnf, pacman, Flatpak та іншими.

.NET Desktop Runtime, Arduino IDE, Audacity, calibre, CMake, Cryptomator, DBeaver Community, draw.io, Git for Windows, GitHub CLI, Google Chrome, Greenshot, HandBrake, Joplin, KeePassXC, LocalSend, Microsoft Visual C++ v14 Redistributable, Mozilla Firefox, Mozilla Firefox ESR, Mozilla Thunderbird, Mozilla Thunderbird ESR, MuseScore Studio, Nextcloud Desktop, Node.js, Notepad++, OBS Studio, Obsidian, Ollama, ONLYOFFICE Desktop Editors, PDFsam Basic, PowerShell 7, PowerToys, Proton VPN, Raspberry Pi Imager, RustDesk, Shotcut, Slack, Telegram Desktop, Visual Studio Code, WinDirStat, WinMerge

[Бракує програми? Напишіть мені на GitHub.](https://github.com/SenseiIssei/Odysync/issues/new/choose)

## Чого він не чіпає

- Жодного чищення реєстру. Вимірної користі від нього немає, а Windows воно може зламати.
- Жодного прискорення пам’яті. Очищення пам’яті сповільнює комп’ютер, а не прискорює.
- Жодних драйверів зі сторонніх збірок.
- Історія браузера й файли cookie залишаються. Очищується лише кеш.

## Windows і macOS покажуть попередження

Сам Odysync поки не підписаний, тому обидві системи попереджають під час встановлення. У Windows виберіть «Докладніше», а потім «Все одно запустити». У macOS дозвольте запуск у розділі «Приватність і безпека». GitHub збирає кожен файл із відкритого вихідного коду. Це можна перевірити через командний рядок GitHub:

```sh
gh attestation verify <file> -R SenseiIssei/Odysync
```

## Варто знати

**Чи потрібні права адміністратора?**<br>
Застосунок працює без них. Windows запитає, якщо оновлення встановлюється для всіх користувачів комп’ютера.

**Що надсилає Odysync?**<br>
Мені нічого. Щоб знайти оновлення, він звертається до виробників ваших програм, і вони бачать вашу IP-адресу, як під час відвідування будь-якого сайту.

**Чи можна спершу просто подивитися?**<br>
Так. Командний рядок не потребує встановлення: «odysync scan» показує оновлення, а «odysync clean» підраховує розмір непотрібних файлів. Жодна з команд нічого не змінює.

**Яку систему перевірено найкраще?**<br>
Windows. Перед випуском кожної версії на тестових машинах виконуються справжні встановлення. У macOS та Linux перевірено менше.

---

[Приватність](../PRIVACY.md) · [MIT](../../LICENSE) · [Ko-fi](https://ko-fi.com/senseiissei)

<sub>Назви програм належать їхнім виробникам.</sub>

</div>
