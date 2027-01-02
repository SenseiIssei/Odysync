<!-- Written by site/build.py from site/tr.json. Change it there. -->
<div>

# Odysync

**Programlarınızı güncel tutar. Güncellemenin kimden geldiğini de denetler.**

Odysync programları ve sürücüleri günceller, gereksiz dosyaları temizler; isterseniz hepsini kendi başına yapar. Güncellemeleri doğrudan üreticilerden alır.

Ücretsiz ve açık kaynaklı. Reklam yok, hesap yok, telemetri yok.

**[Windows için indir](https://github.com/SenseiIssei/Odysync/releases/latest)** · [macOS, Linux ve komut satırı](https://github.com/SenseiIssei/Odysync/releases/latest) · [Yenilikler](https://github.com/SenseiIssei/Odysync/releases/latest) · [Website](https://senseiissei.github.io/Odysync/tr/)

```sh
winget install SenseiIssei.Odysync
```

<sub>[English](../../README.md) · [Deutsch](README.de.md) · [Español](README.es.md) · [Français](README.fr.md) · [Português](README.pt.md) · [Italiano](README.it.md) · [Nederlands](README.nl.md) · [Polski](README.pl.md) · [Čeština](README.cs.md) · [Русский](README.ru.md) · [Українська](README.uk.md) · **Türkçe** · [العربية](README.ar.md) · [简体中文](README.zh.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [हिन्दी](README.hi.md) · [Bahasa Indonesia](README.id.md)</sub>

<picture>
  <source media="(prefers-reduced-motion: reduce) and (prefers-color-scheme: dark)" srcset="../../site/img/home-tr-dark.webp">
  <source media="(prefers-reduced-motion: reduce) and (prefers-color-scheme: light)" srcset="../../site/img/home-tr-light.webp">
  <source media="(prefers-color-scheme: dark)" srcset="../../site/img/care-tr-dark.webp">
  <img src="../../site/img/care-tr-light.webp" alt="Odysync ilgileniyor: tek tıkla dört güncelleme kurulur ve 7 GB gereksiz dosya silinir" width="900">
</picture>

<sub>Ana sayfa bilgisayarın durumunu ve sizi neyin beklediğini söyler. Burada örnek verilerle.</sub>

## Nelerle ilgilenir

**Programlar**<br>
Yeni sürümleri bulur ve kurar. Program açıksa Odysync kapanmasını ister ya da işinizin bitmesini bekler. Ayrıca buradan program kurabilir ve kaldırabilirsiniz.

**Sürücüler**<br>
Windows Update’ten ya da doğrudan NVIDIA’dan. Önce mevcut sürücü saklanır, siz onaylamadan hiçbir şey kurulmaz.

**Gereksiz dosyalar**<br>
Geçici dosyalar, önbellekler, büyük ve yinelenen dosyalar, eski kurulum dosyaları ile kaldırılan programlardan geriye kalanlar. Önce boyutu görür, sonra neyin silineceğini seçersiniz.

**Hepsi kendiliğinden**<br>
Her gün ya da her hafta, bilgisayarın başında kimse yokken. Pille çalışırken değil; oyun, film ya da sunum sırasında da değil.

**Genel bakış**<br>
Bilgisayarda hangi aygıtların olduğu ve hangi sürücüyü kullandıkları, hangi klasörlerin yer kapladığı, bir dosyayı hangi programın kullandığı ve Windows ile birlikte nelerin başladığı.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../site/img/updates-tr-dark.webp">
  <img src="../../site/img/updates-tr-light.webp" alt="Kaynağı, eski ve yeni sürümüyle güncelleme listesi" width="900">
</picture>

<sub>Her güncellemede kaynak ve iki sürüm de görünür.</sub>

## Bir kurulum dosyası çalışmadan önce

İki dosyanın da imzası geçerli. Ama yalnızca biri Mozilla’dan geliyor.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../site/img/signatures-tr-dark.svg">
  <img src="../../site/img/signatures-tr-light.svg" alt="İki dosyanın da imzası geçerli. Ama yalnızca biri Mozilla’dan geliyor." width="900">
</picture>

Odysync indirdiği her kurulum dosyasını denetler. Bunlardan biri tutmazsa durur.

1. **Sürüm**: Tam olarak onayladığınız sürümdür, o arada çıkan başka bir sürüm değil.
2. **Adres**: Dosya üreticiden gelir ve yol boyunca şifreli bağlantı kullanılır.
3. **Dosya**: Denetim sırasında kilitlidir, böylece kimse onu değiştiremez.
4. **Sağlama toplamı**: Üretici yayımlıyorsa onunkiyle aynıdır.
5. **İmza**: Geçerlidir ve Odysync’in beklediği üreticiye aittir. Başka birinin geçerli imzası yetmez.

## Doğrudan üreticisinden 113 program

Windows’ta Odysync bu programları hiçbir paket yöneticisi olmadan tanır. winget, Chocolatey ya da Scoop kullanıyorsanız onların programlarını da güncelleyebilir. macOS ve Linux’ta Homebrew, apt, dnf, pacman, Flatpak ve diğerleriyle çalışır.

<details>
<summary>Tüm programları göster</summary>

.NET Desktop Runtime, Anki, Anytype, AppFlowy, Audacity, AusweisApp, Bambu Studio, Beekeeper Studio, Beeper, Bruno, calibre, Canva, CMake, CPU-Z, Cryptomator, Cyberduck, DBeaver Community, draw.io, ElegooSlicer, Ente Photos, FastStone Image Viewer, FastStone Photo Resizer, GIMP, Git for Windows, Git LFS, GitHub CLI, Go, Google Chrome, Greenshot, HandBrake, HeidiSQL, HWMonitor, Jan, Joplin, Kdenlive, KeePassXC, KopiaUI, Krita, LibreOffice, LocalSend, Logseq, Mattermost, MediaInfo, Microsoft Azure CLI, Microsoft Azure Storage Explorer, Microsoft Visual C++ v14 Redistributable, Modrinth App, MongoDB Compass, Moonlight, Mozilla Firefox, Mozilla Firefox ESR, Mozilla Thunderbird, Mozilla Thunderbird ESR, Mp3tag, MuseScore Studio, MusicBrainz Picard, NAPS2, Nextcloud Desktop, Node.js, Notepad++, Notion, Notion Calendar, OBS Studio, Obsidian, Ollama, ONLYOFFICE Desktop Editors, OpenShot Video Editor, OrcaSlicer, Pale Moon, PDF-XChange Editor, PDFgear, PDFsam Basic, PicPick, Plex, Podman Desktop, Portfolio Performance, PowerShell 7, PowerToys, Proton VPN, PrusaSlicer, PuTTY, Revo Uninstaller, Rocket.Chat, RustDesk, Session, Shotcut, Signal, Simplenote, Slack, Standard Notes, Streamlabs Desktop, TeamSpeak 3 Client, Telegram Desktop, Thorium Reader, Todoist, Trezor Suite, Tuta Mail, Visual Studio Code, Vivaldi, VLC media player, Vortex, WinDirStat, WinMerge, Wireshark, WizTree, XMedia Recode, XnConvert, XnView MP, Yaak, Yubico Authenticator, Zed, Zoom Workplace, Zotero

</details>

[Eksik bir program mı var? GitHub’da bana yazın.](https://github.com/SenseiIssei/Odysync/issues/new/choose)

## Nelere dokunmaz

- Kayıt defteri temizleyicisi yok. Ölçülebilir bir yararı yoktur ve Windows’u bozabilir.
- RAM hızlandırıcı yok. Belleği boşaltmak bilgisayarı hızlandırmaz, yavaşlatır.
- Üçüncü taraf derlemelerinden sürücü yok.
- Tarayıcı geçmişiniz ve çerezleriniz kalır. Yalnızca önbellekler temizlenir.

## Windows ve macOS uyarı gösterecek

Odysync’in kendisi henüz imzalı değil, bu yüzden iki sistem de kurulum sırasında uyarı gösterir. Windows’ta “Ek bilgi”yi, ardından “Yine de çalıştır”ı seçin. macOS’te “Gizlilik ve Güvenlik” bölümünden izin verin. GitHub her dosyayı herkese açık kaynak kodundan üretir. Bunu GitHub komut satırıyla denetleyebilirsiniz:

```sh
gh attestation verify <file> -R SenseiIssei/Odysync
```

## Bilmekte yarar var

**Yönetici hakları gerekiyor mu?**<br>
Uygulama bunlar olmadan çalışır. Bir güncelleme bilgisayarın tüm kullanıcıları için kuruluyorsa Windows sorar.

**Odysync ne gönderir?**<br>
Bana hiçbir şey. Güncellemeleri bulmak için programlarınızın üreticilerine sorar; onlar da her web sitesinde olduğu gibi IP adresinizi görür.

**Önce hiçbir şeyi değiştirmeden bakabilir miyim?**<br>
Evet. Komut satırı kurulum gerektirmez: “odysync scan” güncellemeleri listeler, “odysync clean” gereksiz dosyaları ölçer. İkisi de hiçbir şeyi değiştirmez.

**En iyi hangi sistemde denendi?**<br>
Windows. Her sürümden önce test makinelerinde gerçek kurulumlar yapılır. macOS ve Linux’ta daha azı denendi.

## Daha fazlası (İngilizce)

[Tüm işlevler](../../docs/features.md) · [Tüm komutlar](../../docs/command-line.md) · [Kendin derle](../../docs/building.md) · [Gizlilik](../../docs/PRIVACY.md) · [MIT](../../LICENSE) · [GitHub Sponsors](https://github.com/sponsors/SenseiIssei) · [PayPal](https://paypal.me/DevMercySF) · [Ko-fi](https://ko-fi.com/senseiissei)

<sub>Bu çeviriyi henüz ana dili Türkçe olan biri gözden geçirmedi. Kulağa yanlış gelen bir şey varsa GitHub’da bana yazın.</sub>

<sub>Program adları üreticilerine aittir.</sub>

</div>
