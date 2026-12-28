<!-- Written by site/build.py from site/ja.json. Change it there. -->
<div>

# Odysync

**ソフトをいつも最新に。 誰からの更新かも確かめます。**

Odysync はソフトとドライバーを更新し、不要なファイルを片付けます。すべて自動に任せることもできます。更新は開発元から直接受け取ります。<br>
無料のオープンソース。広告なし、アカウントなし、利用状況の収集なし。

### [⬇ Windows 版をダウンロード](https://github.com/SenseiIssei/Odysync/releases/latest)

[macOS、Linux、コマンドライン](https://github.com/SenseiIssei/Odysync/releases/latest) · [Website](https://senseiissei.github.io/Odysync/ja/) · [新しくなった点](https://github.com/SenseiIssei/Odysync/releases/latest)

[English](../../README.md) · [Deutsch](README.de.md) · [Español](README.es.md) · [Français](README.fr.md) · [Português](README.pt.md) · [Italiano](README.it.md) · [Nederlands](README.nl.md) · [Polski](README.pl.md) · [Čeština](README.cs.md) · [Русский](README.ru.md) · [Українська](README.uk.md) · [Türkçe](README.tr.md) · [العربية](README.ar.md) · [简体中文](README.zh.md) · **日本語** · [한국어](README.ko.md) · [हिन्दी](README.hi.md) · [Bahasa Indonesia](README.id.md)

> これは要約版です。全機能の一覧、すべてのコマンド、ビルド方法は英語の README にあります。 [English README](../../README.md)

> この翻訳は、まだ日本語を母語とする人の確認を受けていません。おかしなところがあれば、GitHub で教えてください。

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../site/img/home-ja-dark.webp">
  <img src="../../site/img/home-ja-light.webp" alt="Odysync のホーム画面：更新が 3 件あり、7 GB を空けられます" width="900">
</picture>

<sub>ホーム画面では、パソコンの状態と今できることがわかります。画像はサンプルデータです。</sub>

## できること

- **ソフト**: 新しいバージョンを見つけてインストールします。ソフトが開いているときは、閉じるように求めるか、使い終わるまで待ちます。ここからアンインストールもできます。
- **ドライバー**: Windows Update または NVIDIA から直接。先に今のドライバーを保存し、あなたが同意するまで何もインストールしません。
- **不要なファイル**: 一時ファイル、キャッシュ、大きなファイル、重複ファイル。まず容量を確かめ、それから消すものを選べます。
- **すべて自動で**: 毎日または毎週、誰もパソコンを使っていない間に。バッテリー駆動中や、ゲーム、映画、プレゼンの最中には動きません。

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../site/img/updates-ja-dark.webp">
  <img src="../../site/img/updates-ja-light.webp" alt="提供元と新旧バージョンが並ぶ更新の一覧" width="900">
</picture>

<sub>どの更新にも、提供元と新旧のバージョンが表示されます。</sub>

## インストーラーを動かす前に

Odysync はダウンロードしたインストーラーをすべて調べます。一つでも合わなければ、そこで止まります。

1. **バージョン**: あなたが同意したバージョンそのものです。その間に出た別のものではありません。
2. **アドレス**: ファイルは開発元から、最後まで暗号化された接続で届きます。
3. **ファイル**: 確認中はロックされ、誰も差し替えられません。
4. **チェックサム**: 開発元が公開している場合は、それと一致します。
5. **署名**: 有効で、想定した開発元のものです。ほかの誰かの有効な署名では通りません。

## 開発元から直接届く 71 本のソフト

Windows では、パッケージマネージャーがなくても、Odysync はこれらのソフトを扱えます。winget、Chocolatey、Scoop を使っていれば、そのソフトも更新できます。macOS と Linux では Homebrew、apt、dnf、pacman、Flatpak などに対応しています。

.NET Desktop Runtime, Anki, Arduino IDE, Audacity, Bambu Studio, Beekeeper Studio, Bruno, calibre, CMake, Cryptomator, DBeaver Community, draw.io, GIMP, Git for Windows, Git LFS, GitHub CLI, Go, Google Chrome, Greenshot, HandBrake, HeidiSQL, Joplin, KeePassXC, Krita, LibreOffice, LocalSend, Mattermost, Microsoft Azure CLI, Microsoft Azure Storage Explorer, Microsoft Visual C++ v14 Redistributable, MongoDB Compass, Moonlight, Mozilla Firefox, Mozilla Firefox ESR, Mozilla Thunderbird, Mozilla Thunderbird ESR, MuseScore Studio, Nextcloud Desktop, Node.js, Notepad++, Notion, OBS Studio, Obsidian, Ollama, ONLYOFFICE Desktop Editors, OpenShot Video Editor, OrcaSlicer, PDFsam Basic, Podman Desktop, PowerShell 7, PowerToys, Proton VPN, PuTTY, Raspberry Pi Imager, Rocket.Chat, RustDesk, Shotcut, Signal, Slack, Telegram Desktop, Trezor Suite, Visual Studio Code, Vivaldi, VLC media player, WinDirStat, WinMerge, Wireshark, Yubico Authenticator, Zed, Zoom Workplace, Zotero

[足りないソフトがあれば、GitHub で教えてください。](https://github.com/SenseiIssei/Odysync/issues/new/choose)

## しないこと

- レジストリの掃除はしません。測れるほどの効果はなく、Windows を壊すおそれがあります。
- メモリの高速化はしません。メモリを空にすると、パソコンは速くならず遅くなります。
- 第三者が集めたドライバーは使いません。
- 閲覧履歴と Cookie は残します。消すのはキャッシュだけです。

## Windows と macOS は警告を表示します

Odysync 自体はまだ署名されていないため、どちらのシステムもインストール時に警告を表示します。Windows では「詳細情報」、続いて「実行」を選びます。macOS では「プライバシーとセキュリティ」で許可します。どのファイルも GitHub が公開ソースコードからビルドしています。GitHub のコマンドラインで確認できます：

```sh
gh attestation verify <file> -R SenseiIssei/Odysync
```

## 知っておきたいこと

**管理者権限は必要ですか？**<br>
アプリは管理者権限なしで動きます。パソコンの全ユーザー向けに更新をインストールするときは、Windows が確認します。

**Odysync は何を送信しますか？**<br>
私には何も送りません。更新を探すためにソフトの開発元へ問い合わせるので、ほかのウェブサイトと同じように、相手には IP アドレスが見えます。

**何も変えずに、まず見るだけはできますか？**<br>
はい。コマンドライン版はインストール不要です。「odysync scan」は更新を一覧にし、「odysync clean」は不要なファイルの容量を測ります。どちらも何も変えません。

**いちばんよくテストされているのは？**<br>
Windows です。リリースのたびに、事前にテスト機で実際のインストールを行っています。macOS と Linux で試したことは、それより少なめです。

---

[プライバシー](../PRIVACY.md) · [MIT](../../LICENSE) · [Ko-fi](https://ko-fi.com/senseiissei)

<sub>ソフトの名称は各開発元のものです。</sub>

</div>
