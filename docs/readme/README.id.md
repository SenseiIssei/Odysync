<!-- Written by site/build.py from site/id.json. Change it there. -->
<div>

# Odysync

**Menjaga program Anda tetap terbaru. Dan memeriksa dari siapa pembaruannya.**

Odysync memperbarui program dan driver serta membersihkan file sampah, bisa juga otomatis kalau Anda mau. Pembaruan diambil langsung dari pembuatnya.<br>
Gratis dan sumber terbuka. Tanpa iklan, tanpa akun, tanpa telemetri.

### [⬇ Unduh untuk Windows](https://github.com/SenseiIssei/Odysync/releases/latest)

[macOS, Linux, dan baris perintah](https://github.com/SenseiIssei/Odysync/releases/latest) · [Website](https://senseiissei.github.io/Odysync/id/) · [Yang baru](https://github.com/SenseiIssei/Odysync/releases/latest)

[English](../../README.md) · [Deutsch](README.de.md) · [Español](README.es.md) · [Français](README.fr.md) · [Português](README.pt.md) · [Italiano](README.it.md) · [Nederlands](README.nl.md) · [Polski](README.pl.md) · [Čeština](README.cs.md) · [Русский](README.ru.md) · [Українська](README.uk.md) · [Türkçe](README.tr.md) · [العربية](README.ar.md) · [简体中文](README.zh.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [हिन्दी](README.hi.md) · **Bahasa Indonesia**

> Ini versi singkatnya. Daftar fungsi lengkap, semua perintah, dan cara membangunnya ada di README berbahasa Inggris. [English README](../../README.md)

> Terjemahan ini belum diperiksa oleh penutur asli. Kalau ada yang terdengar janggal, beri tahu saya di GitHub.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../site/img/home-id-dark.webp">
  <img src="../../site/img/home-id-light.webp" alt="Halaman awal Odysync: tiga pembaruan siap dan 7 GB bisa dikosongkan" width="900">
</picture>

<sub>Halaman awal memberi tahu keadaan komputer dan apa yang menunggu Anda. Di sini dengan data contoh.</sub>

## Yang diurusnya

- **Program**: Menemukan versi baru dan memasangnya. Kalau programnya sedang terbuka, Odysync meminta program itu ditutup atau menunggu sampai Anda selesai. Program juga bisa dihapus dari sini.
- **Driver**: Dari Windows Update atau langsung dari NVIDIA. Driver yang ada disimpan dulu, dan tidak ada yang dipasang sebelum Anda setuju.
- **File sampah**: File sementara, cache, file besar, dan file ganda. Anda melihat ukurannya dulu, lalu memilih apa yang dihapus.
- **Semuanya otomatis**: Setiap hari atau setiap minggu, saat tidak ada orang di depan komputer. Tidak saat memakai baterai, dan tidak saat ada game, film, atau presentasi.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../site/img/updates-id-dark.webp">
  <img src="../../site/img/updates-id-light.webp" alt="Daftar pembaruan dengan sumber, versi lama, dan versi baru" width="900">
</picture>

<sub>Setiap pembaruan menampilkan sumber dan kedua versinya.</sub>

## Sebelum penginstal boleh berjalan

Odysync memeriksa setiap penginstal yang diunduhnya. Kalau salah satu poin ini tidak cocok, ia berhenti.

1. **Versi**: Persis versi yang Anda setujui, bukan versi lain yang terbit setelahnya.
2. **Alamat**: File berasal dari pembuatnya, selalu lewat koneksi terenkripsi.
3. **File**: Dikunci selama pemeriksaan, supaya tidak ada yang bisa menukarnya.
4. **Checksum**: Cocok dengan yang diterbitkan pembuatnya, kalau ada.
5. **Tanda tangan**: Sah dan milik pembuat yang diharapkan Odysync. Tanda tangan sah dari pihak lain tidak cukup.

## 71 program, langsung dari pembuatnya

Di Windows, Odysync mengenal program-program ini tanpa pengelola paket apa pun. Kalau Anda memakai winget, Chocolatey, atau Scoop, ia juga bisa memperbarui program dari sana. Di macOS dan Linux, ia bekerja dengan Homebrew, apt, dnf, pacman, Flatpak, dan lainnya.

.NET Desktop Runtime, Anki, Arduino IDE, Audacity, Bambu Studio, Beekeeper Studio, Bruno, calibre, CMake, Cryptomator, DBeaver Community, draw.io, GIMP, Git for Windows, Git LFS, GitHub CLI, Go, Google Chrome, Greenshot, HandBrake, HeidiSQL, Joplin, KeePassXC, Krita, LibreOffice, LocalSend, Mattermost, Microsoft Azure CLI, Microsoft Azure Storage Explorer, Microsoft Visual C++ v14 Redistributable, MongoDB Compass, Moonlight, Mozilla Firefox, Mozilla Firefox ESR, Mozilla Thunderbird, Mozilla Thunderbird ESR, MuseScore Studio, Nextcloud Desktop, Node.js, Notepad++, Notion, OBS Studio, Obsidian, Ollama, ONLYOFFICE Desktop Editors, OpenShot Video Editor, OrcaSlicer, PDFsam Basic, Podman Desktop, PowerShell 7, PowerToys, Proton VPN, PuTTY, Raspberry Pi Imager, Rocket.Chat, RustDesk, Shotcut, Signal, Slack, Telegram Desktop, Trezor Suite, Visual Studio Code, Vivaldi, VLC media player, WinDirStat, WinMerge, Wireshark, Yubico Authenticator, Zed, Zoom Workplace, Zotero

[Ada program yang kurang? Beri tahu saya di GitHub.](https://github.com/SenseiIssei/Odysync/issues/new/choose)

## Yang tidak disentuhnya

- Tanpa pembersih registry. Tidak ada manfaat yang terukur dan bisa merusak Windows.
- Tanpa penambah kecepatan RAM. Mengosongkan memori membuat komputer lebih lambat, bukan lebih cepat.
- Tanpa driver dari kumpulan pihak ketiga.
- Riwayat browser dan cookie tetap ada. Hanya cache yang dibersihkan.

## Windows dan macOS akan menampilkan peringatan

Odysync sendiri belum ditandatangani, jadi kedua sistem menampilkan peringatan saat pemasangan. Di Windows, pilih “Info selengkapnya” lalu “Tetap jalankan”. Di macOS, izinkan di “Privasi & Keamanan”. GitHub membuat setiap file dari kode sumber publik. Anda bisa memeriksanya dengan baris perintah GitHub:

```sh
gh attestation verify <file> -R SenseiIssei/Odysync
```

## Perlu diketahui

**Apakah perlu hak administrator?**<br>
Aplikasinya berjalan tanpa itu. Windows akan bertanya kalau pembaruan dipasang untuk semua pengguna komputer.

**Apa yang dikirim Odysync?**<br>
Tidak ada yang dikirim ke saya. Untuk mencari pembaruan, ia bertanya ke pembuat program Anda, dan mereka melihat alamat IP Anda, seperti di situs web mana pun.

**Bisakah saya melihat dulu tanpa mengubah apa pun?**<br>
Bisa. Baris perintahnya tidak perlu dipasang: “odysync scan” menampilkan pembaruan dan “odysync clean” mengukur file sampah. Keduanya tidak mengubah apa pun.

**Sistem mana yang paling teruji?**<br>
Windows. Sebelum setiap versi, pemasangan sungguhan dijalankan di mesin uji. Di macOS dan Linux, yang dicoba lebih sedikit.

---

[Privasi](../PRIVACY.md) · [MIT](../../LICENSE) · [Ko-fi](https://ko-fi.com/senseiissei)

<sub>Nama program adalah milik pembuatnya masing-masing.</sub>

</div>
