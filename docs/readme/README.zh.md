<!-- Written by site/build.py from site/zh.json. Change it there. -->
<div>

# Odysync

**让你的软件保持最新。 并确认更新来自谁。**

Odysync 更新软件和驱动，清理垃圾文件，也可以全部自动完成。更新直接来自厂商。

免费开源。没有广告，不用账号，不收集使用数据。

**[下载 Windows 版](https://github.com/SenseiIssei/Odysync/releases/latest)** · [macOS、Linux 和命令行](https://github.com/SenseiIssei/Odysync/releases/latest) · [更新内容](https://github.com/SenseiIssei/Odysync/releases/latest) · [Website](https://senseiissei.github.io/Odysync/zh/)

```sh
winget install SenseiIssei.Odysync
```

<sub>[English](../../README.md) · [Deutsch](README.de.md) · [Español](README.es.md) · [Français](README.fr.md) · [Português](README.pt.md) · [Italiano](README.it.md) · [Nederlands](README.nl.md) · [Polski](README.pl.md) · [Čeština](README.cs.md) · [Русский](README.ru.md) · [Українська](README.uk.md) · [Türkçe](README.tr.md) · [العربية](README.ar.md) · **简体中文** · [日本語](README.ja.md) · [한국어](README.ko.md) · [हिन्दी](README.hi.md) · [Bahasa Indonesia](README.id.md)</sub>

<picture>
  <source media="(prefers-reduced-motion: reduce) and (prefers-color-scheme: dark)" srcset="../../site/img/home-zh-dark.webp">
  <source media="(prefers-reduced-motion: reduce) and (prefers-color-scheme: light)" srcset="../../site/img/home-zh-light.webp">
  <source media="(prefers-color-scheme: dark)" srcset="../../site/img/care-zh-dark.webp">
  <img src="../../site/img/care-zh-light.webp" alt="Odysync 来处理：点击一次，安装四个更新并清理 7 GB 垃圾文件" width="900">
</picture>

<sub>首页会告诉你电脑的状况和待处理的事项。图中为示例数据。</sub>

## 它负责什么

**软件**<br>
查找并安装新版本。如果软件正在运行，Odysync 会请它关闭，或者等你用完。也可以在这里安装新软件和卸载软件。

**驱动**<br>
来自 Windows Update，或直接来自 NVIDIA。会先保存当前驱动，未经你同意不会安装任何东西。

**垃圾文件**<br>
临时文件、缓存、大文件、重复文件、旧安装程序，以及已卸载软件留下的内容。先看大小，再决定删除什么。

**全部自动**<br>
每天或每周，在没人使用电脑时进行。使用电池时不运行，玩游戏、看电影或演示时也不运行。

**概览**<br>
电脑里有哪些设备、它们使用什么驱动程序，哪些文件夹占用空间，哪个软件正在使用某个文件，以及哪些程序随 Windows 启动。

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../site/img/updates-zh-dark.webp">
  <img src="../../site/img/updates-zh-light.webp" alt="更新列表，显示来源、旧版本和新版本" width="900">
</picture>

<sub>每个更新都会显示来源和新旧两个版本。</sub>

## 安装程序运行之前

两个文件的签名都有效，但只有一个来自 Mozilla。

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../site/img/signatures-zh-dark.svg">
  <img src="../../site/img/signatures-zh-light.svg" alt="两个文件的签名都有效，但只有一个来自 Mozilla。" width="900">
</picture>

Odysync 会检查它下载的每个安装程序。只要有一项不符，就会停止。

1. **版本**: 正是你同意安装的那个版本，而不是这期间新发布的其他版本。
2. **地址**: 文件来自厂商，全程使用加密连接。
3. **文件**: 检查期间会被锁定，谁也无法替换。
4. **校验和**: 如果厂商公布了校验和，必须与之一致。
5. **签名**: 签名有效，并且属于 Odysync 预期的厂商。其他人的有效签名不算数。

## 113 款软件，直接来自厂商

在 Windows 上，Odysync 无需任何包管理器就能更新这些软件。如果你使用 winget、Chocolatey 或 Scoop，它也能更新其中的软件。在 macOS 和 Linux 上，它支持 Homebrew、apt、dnf、pacman、Flatpak 等。

<details>
<summary>显示所有软件</summary>

.NET Desktop Runtime, Anki, Anytype, AppFlowy, Audacity, AusweisApp, Bambu Studio, Beekeeper Studio, Beeper, Bruno, calibre, Canva, CMake, CPU-Z, Cryptomator, Cyberduck, DBeaver Community, draw.io, ElegooSlicer, Ente Photos, FastStone Image Viewer, FastStone Photo Resizer, GIMP, Git for Windows, Git LFS, GitHub CLI, Go, Google Chrome, Greenshot, HandBrake, HeidiSQL, HWMonitor, Jan, Joplin, Kdenlive, KeePassXC, KopiaUI, Krita, LibreOffice, LocalSend, Logseq, Mattermost, MediaInfo, Microsoft Azure CLI, Microsoft Azure Storage Explorer, Microsoft Visual C++ v14 Redistributable, Modrinth App, MongoDB Compass, Moonlight, Mozilla Firefox, Mozilla Firefox ESR, Mozilla Thunderbird, Mozilla Thunderbird ESR, Mp3tag, MuseScore Studio, MusicBrainz Picard, NAPS2, Nextcloud Desktop, Node.js, Notepad++, Notion, Notion Calendar, OBS Studio, Obsidian, Ollama, ONLYOFFICE Desktop Editors, OpenShot Video Editor, OrcaSlicer, Pale Moon, PDF-XChange Editor, PDFgear, PDFsam Basic, PicPick, Plex, Podman Desktop, Portfolio Performance, PowerShell 7, PowerToys, Proton VPN, PrusaSlicer, PuTTY, Revo Uninstaller, Rocket.Chat, RustDesk, Session, Shotcut, Signal, Simplenote, Slack, Standard Notes, Streamlabs Desktop, TeamSpeak 3 Client, Telegram Desktop, Thorium Reader, Todoist, Trezor Suite, Tuta Mail, Visual Studio Code, Vivaldi, VLC media player, Vortex, WinDirStat, WinMerge, Wireshark, WizTree, XMedia Recode, XnConvert, XnView MP, Yaak, Yubico Authenticator, Zed, Zoom Workplace, Zotero

</details>

[缺少某款软件？请在 GitHub 上告诉我。](https://github.com/SenseiIssei/Odysync/issues/new/choose)

## 它不会做的事

- 不清理注册表。没有可测量的好处，还可能损坏 Windows。
- 不做内存加速。清空内存只会让电脑变慢，不会变快。
- 不使用第三方驱动合集。
- 保留浏览记录和 Cookie，只清理缓存。

## Windows 和 macOS 会显示警告

Odysync 本身还没有签名，所以两个系统在安装时都会显示警告。在 Windows 上，点击“更多信息”，再点“仍要运行”。在 macOS 上，请在“隐私与安全性”中允许。每个文件都由 GitHub 从公开的源代码构建，你可以用 GitHub 命令行核实：

```sh
gh attestation verify <file> -R SenseiIssei/Odysync
```

## 你可能想知道

**需要管理员权限吗？**<br>
应用本身不需要。如果某个更新要为电脑上的所有用户安装，Windows 会询问你。

**Odysync 会发送什么？**<br>
不会向我发送任何内容。为了查找更新，它会访问你所用软件的厂商，对方会看到你的 IP 地址，和访问任何网站一样。

**可以先看看、不做任何更改吗？**<br>
可以。命令行版无需安装：“odysync scan”列出更新，“odysync clean”统计垃圾文件的大小，两者都不会更改任何东西。

**哪个系统测试得最充分？**<br>
Windows。每次发布前都会在测试机上进行真实安装。macOS 和 Linux 上测试得较少。

## 更多内容（英文）

[所有功能](../../docs/features.md) · [所有命令](../../docs/command-line.md) · [自行构建](../../docs/building.md) · [隐私](../../docs/PRIVACY.md) · [MIT](../../LICENSE) · [GitHub Sponsors](https://github.com/sponsors/SenseiIssei) · [PayPal](https://paypal.me/DevMercySF) · [Ko-fi](https://ko-fi.com/senseiissei)

<sub>此翻译尚未经母语者校对。如有不通顺之处，请在 GitHub 上告诉我。</sub>

<sub>软件名称归各自厂商所有。</sub>

</div>
