<!-- Written by site/build.py from site/cs.json. Change it there. -->
<div>

# Odysync

**Udržuje vaše programy aktuální. A kontroluje, od koho aktualizace pochází.**

Odysync aktualizuje programy a ovladače a maže nepotřebné soubory, když chcete, tak úplně sám. Aktualizace bere přímo od výrobců.<br>
Zdarma a open source. Žádné reklamy, žádný účet, žádná telemetrie.

### [⬇ Stáhnout pro Windows](https://github.com/SenseiIssei/Odysync/releases/latest)

[macOS, Linux a příkazový řádek](https://github.com/SenseiIssei/Odysync/releases/latest) · [Website](https://senseiissei.github.io/Odysync/cs/) · [Co je nového](https://github.com/SenseiIssei/Odysync/releases/latest)

[English](../../README.md) · [Deutsch](README.de.md) · [Español](README.es.md) · [Français](README.fr.md) · [Português](README.pt.md) · [Italiano](README.it.md) · [Nederlands](README.nl.md) · [Polski](README.pl.md) · **Čeština** · [Русский](README.ru.md) · [Українська](README.uk.md) · [Türkçe](README.tr.md) · [العربية](README.ar.md) · [简体中文](README.zh.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [हिन्दी](README.hi.md) · [Bahasa Indonesia](README.id.md)

> Toto je krátká verze. Úplný seznam funkcí, všechny příkazy a postup sestavení najdete v anglickém README. [English README](../../README.md)

> Tento překlad zatím nezkontroloval žádný rodilý mluvčí. Pokud něco zní divně, napište mi na GitHubu.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../site/img/home-cs-dark.webp">
  <img src="../../site/img/home-cs-light.webp" alt="Úvodní stránka Odysync: tři aktualizace jsou připravené a lze uvolnit 7 GB" width="900">
</picture>

<sub>Úvodní stránka říká, jak je na tom počítač a co na vás čeká. Zde s ukázkovými daty.</sub>

## O co se postará

- **Programy**: Najde nové verze a nainstaluje je. Je-li program otevřený, Odysync ho požádá o zavření, nebo počká, až skončíte. Programy tu můžete i odinstalovat.
- **Ovladače**: Z Windows Update nebo přímo od NVIDIE. Současný ovladač se nejdřív uloží a bez vašeho souhlasu se nic neinstaluje.
- **Nepotřebné soubory**: Dočasné soubory, mezipaměti, velké a duplicitní soubory. Nejdřív vidíte velikost, pak vyberete, co zmizí.
- **Všechno samo**: Denně nebo týdně, když u počítače nikdo není. Ne na baterii a ne při hře, filmu nebo prezentaci.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../site/img/updates-cs-dark.webp">
  <img src="../../site/img/updates-cs-light.webp" alt="Seznam aktualizací se zdrojem, starou a novou verzí" width="900">
</picture>

<sub>U každé aktualizace je zdroj a obě verze.</sub>

## Než se smí spustit instalátor

Odysync kontroluje každý instalátor, který stáhne. Pokud některý z těchto bodů nesedí, instalaci zastaví.

1. **Verze**: Je to přesně ta, se kterou jste souhlasili, ne jiná, která mezitím vyšla.
2. **Adresa**: Soubor je od výrobce a celou cestu jde šifrovaným spojením.
3. **Soubor**: Během kontroly je uzamčený, aby ho nikdo nemohl vyměnit.
4. **Kontrolní součet**: Odpovídá součtu od výrobce, pokud ho zveřejňuje.
5. **Podpis**: Je platný a patří výrobci, kterého Odysync očekává. Platný podpis někoho jiného nestačí.

## Programy přímo od výrobce: 71

Ve Windows zná Odysync tyto programy bez jakéhokoli správce balíčků. Pokud používáte winget, Chocolatey nebo Scoop, umí aktualizovat i jejich programy. V macOS a Linuxu pracuje s Homebrew, apt, dnf, pacman, Flatpak a dalšími.

.NET Desktop Runtime, Anki, Arduino IDE, Audacity, Bambu Studio, Beekeeper Studio, Bruno, calibre, CMake, Cryptomator, DBeaver Community, draw.io, GIMP, Git for Windows, Git LFS, GitHub CLI, Go, Google Chrome, Greenshot, HandBrake, HeidiSQL, Joplin, KeePassXC, Krita, LibreOffice, LocalSend, Mattermost, Microsoft Azure CLI, Microsoft Azure Storage Explorer, Microsoft Visual C++ v14 Redistributable, MongoDB Compass, Moonlight, Mozilla Firefox, Mozilla Firefox ESR, Mozilla Thunderbird, Mozilla Thunderbird ESR, MuseScore Studio, Nextcloud Desktop, Node.js, Notepad++, Notion, OBS Studio, Obsidian, Ollama, ONLYOFFICE Desktop Editors, OpenShot Video Editor, OrcaSlicer, PDFsam Basic, Podman Desktop, PowerShell 7, PowerToys, Proton VPN, PuTTY, Raspberry Pi Imager, Rocket.Chat, RustDesk, Shotcut, Signal, Slack, Telegram Desktop, Trezor Suite, Visual Studio Code, Vivaldi, VLC media player, WinDirStat, WinMerge, Wireshark, Yubico Authenticator, Zed, Zoom Workplace, Zotero

[Chybí nějaký program? Napište mi na GitHubu.](https://github.com/SenseiIssei/Odysync/issues/new/choose)

## Čeho se nedotkne

- Žádný čistič registru. Nepřináší nic měřitelného a může poškodit Windows.
- Žádný zrychlovač RAM. Vyprazdňování paměti počítač zpomaluje, ne zrychluje.
- Žádné ovladače z cizích sbírek.
- Historie prohlížeče a cookies zůstanou. Mažou se jen mezipaměti.

## Windows a macOS zobrazí varování

Samotný Odysync zatím není podepsaný, proto oba systémy při instalaci varují. Ve Windows zvolte „Další informace“ a pak „Přesto spustit“. V macOS ho povolte v části „Soukromí a zabezpečení“. GitHub sestavuje každý soubor z veřejného zdrojového kódu. Ověřit si to můžete příkazovým řádkem GitHubu:

```sh
gh attestation verify <file> -R SenseiIssei/Odysync
```

## Dobré vědět

**Potřebuje práva správce?**<br>
Aplikace běží bez nich. Windows se zeptají, když se aktualizace instaluje pro všechny uživatele počítače.

**Co Odysync odesílá?**<br>
Mně nic. Aby našel aktualizace, ptá se výrobců vašich programů a ti vidí vaši IP adresu jako u každé webové stránky.

**Můžu se nejdřív jen podívat?**<br>
Ano. Příkazový řádek není třeba instalovat: „odysync scan“ vypíše aktualizace a „odysync clean“ změří nepotřebné soubory. Ani jeden nic nezmění.

**Který systém je nejlépe vyzkoušený?**<br>
Windows. Před každou verzí probíhají skutečné instalace na testovacích strojích. Na macOS a Linuxu je vyzkoušeno méně.

---

[Soukromí](../PRIVACY.md) · [MIT](../../LICENSE) · [Ko-fi](https://ko-fi.com/senseiissei)

<sub>Názvy programů patří jejich výrobcům.</sub>

</div>
