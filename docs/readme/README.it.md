<!-- Written by site/build.py from site/it.json. Change it there. -->
<div>

# Odysync

**Tiene aggiornati i tuoi programmi. E controlla da chi arriva l’aggiornamento.**

Odysync aggiorna programmi e driver ed elimina i file inutili, anche da solo se vuoi. Prende gli aggiornamenti direttamente dai produttori.

Gratis e open source. Niente pubblicità, niente account, niente telemetria.

**[Scarica per Windows](https://github.com/SenseiIssei/Odysync/releases/latest)** · [macOS, Linux e riga di comando](https://github.com/SenseiIssei/Odysync/releases/latest) · [Novità](https://github.com/SenseiIssei/Odysync/releases/latest) · [Website](https://senseiissei.github.io/Odysync/it/)

```sh
winget install SenseiIssei.Odysync
```

<sub>[English](../../README.md) · [Deutsch](README.de.md) · [Español](README.es.md) · [Français](README.fr.md) · [Português](README.pt.md) · **Italiano** · [Nederlands](README.nl.md) · [Polski](README.pl.md) · [Čeština](README.cs.md) · [Русский](README.ru.md) · [Українська](README.uk.md) · [Türkçe](README.tr.md) · [العربية](README.ar.md) · [简体中文](README.zh.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [हिन्दी](README.hi.md) · [Bahasa Indonesia](README.id.md)</sub>

<picture>
  <source media="(prefers-reduced-motion: reduce) and (prefers-color-scheme: dark)" srcset="../../site/img/home-it-dark.webp">
  <source media="(prefers-reduced-motion: reduce) and (prefers-color-scheme: light)" srcset="../../site/img/home-it-light.webp">
  <source media="(prefers-color-scheme: dark)" srcset="../../site/img/care-it-dark.webp">
  <img src="../../site/img/care-it-light.webp" alt="Odysync se ne occupa: un clic, quattro aggiornamenti vengono installati e 7 GB di file inutili eliminati" width="900">
</picture>

<sub>La pagina iniziale dice come sta il computer e cosa ti aspetta. Qui con dati di esempio.</sub>

## Di cosa si occupa

**Programmi**<br>
Trova le nuove versioni e le installa. Se un programma è aperto, Odysync gli chiede di chiudersi o aspetta che tu abbia finito. Da qui puoi anche installare e disinstallare programmi.

**Driver**<br>
Da Windows Update o direttamente da NVIDIA. Prima viene salvato il driver attuale, e niente si installa finché non lo dici tu.

**File inutili**<br>
File temporanei, cache, file grandi e duplicati, vecchi file di installazione e ciò che lasciano i programmi disinstallati. Prima vedi quanto occupano, poi scegli cosa eliminare.

**Tutto da solo**<br>
Ogni giorno o ogni settimana, quando nessuno è al computer. Non a batteria, e non durante un gioco, un film o una presentazione.

**Una panoramica**<br>
Quali dispositivi ci sono nel computer e quale driver usano, quali cartelle occupano spazio, quale programma sta usando un file e che cosa si avvia con Windows.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../site/img/updates-it-dark.webp">
  <img src="../../site/img/updates-it-light.webp" alt="Elenco degli aggiornamenti con origine, versione vecchia e nuova" width="900">
</picture>

<sub>Ogni aggiornamento mostra l’origine e le due versioni.</sub>

## Prima che un’installazione possa partire

Entrambi i file hanno una firma valida. Solo uno arriva da Mozilla.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../site/img/signatures-it-dark.svg">
  <img src="../../site/img/signatures-it-light.svg" alt="Entrambi i file hanno una firma valida. Solo uno arriva da Mozilla." width="900">
</picture>

Odysync controlla ogni programma di installazione che scarica. Se uno di questi punti non torna, si ferma.

1. **La versione**: È esattamente quella che hai approvato, non un’altra uscita nel frattempo.
2. **L’indirizzo**: Il file arriva dal produttore, sempre su una connessione cifrata.
3. **Il file**: Resta bloccato durante il controllo, così nessuno può sostituirlo.
4. **Il checksum**: Corrisponde a quello del produttore, se ne pubblica uno.
5. **La firma**: È valida e appartiene al produttore che Odysync si aspetta. Una firma valida di qualcun altro non basta.

## 113 programmi, direttamente dal produttore

Su Windows, Odysync conosce questi programmi senza alcun gestore di pacchetti. Se usi winget, Chocolatey o Scoop, può aggiornare anche i loro. Su macOS e Linux funziona con Homebrew, apt, dnf, pacman, Flatpak e altri.

<details>
<summary>Mostra tutti i programmi</summary>

.NET Desktop Runtime, Anki, Anytype, AppFlowy, Audacity, AusweisApp, Bambu Studio, Beekeeper Studio, Beeper, Bruno, calibre, Canva, CMake, CPU-Z, Cryptomator, Cyberduck, DBeaver Community, draw.io, ElegooSlicer, Ente Photos, FastStone Image Viewer, FastStone Photo Resizer, GIMP, Git for Windows, Git LFS, GitHub CLI, Go, Google Chrome, Greenshot, HandBrake, HeidiSQL, HWMonitor, Jan, Joplin, Kdenlive, KeePassXC, KopiaUI, Krita, LibreOffice, LocalSend, Logseq, Mattermost, MediaInfo, Microsoft Azure CLI, Microsoft Azure Storage Explorer, Microsoft Visual C++ v14 Redistributable, Modrinth App, MongoDB Compass, Moonlight, Mozilla Firefox, Mozilla Firefox ESR, Mozilla Thunderbird, Mozilla Thunderbird ESR, Mp3tag, MuseScore Studio, MusicBrainz Picard, NAPS2, Nextcloud Desktop, Node.js, Notepad++, Notion, Notion Calendar, OBS Studio, Obsidian, Ollama, ONLYOFFICE Desktop Editors, OpenShot Video Editor, OrcaSlicer, Pale Moon, PDF-XChange Editor, PDFgear, PDFsam Basic, PicPick, Plex, Podman Desktop, Portfolio Performance, PowerShell 7, PowerToys, Proton VPN, PrusaSlicer, PuTTY, Revo Uninstaller, Rocket.Chat, RustDesk, Session, Shotcut, Signal, Simplenote, Slack, Standard Notes, Streamlabs Desktop, TeamSpeak 3 Client, Telegram Desktop, Thorium Reader, Todoist, Trezor Suite, Tuta Mail, Visual Studio Code, Vivaldi, VLC media player, Vortex, WinDirStat, WinMerge, Wireshark, WizTree, XMedia Recode, XnConvert, XnView MP, Yaak, Yubico Authenticator, Zed, Zoom Workplace, Zotero

</details>

[Manca un programma? Scrivimelo su GitHub.](https://github.com/SenseiIssei/Odysync/issues/new/choose)

## Cosa lascia stare

- Nessuna pulizia del registro. Non porta nulla di misurabile e può danneggiare Windows.
- Nessun acceleratore di RAM. Svuotare la memoria rende il computer più lento, non più veloce.
- Nessun driver da raccolte di terzi.
- Cronologia e cookie restano. Si svuotano solo le cache.

## Windows e macOS mostreranno un avviso

Odysync non è ancora firmato, perciò entrambi i sistemi mostrano un avviso durante l’installazione. Su Windows scegli «Ulteriori informazioni» e poi «Esegui comunque». Su macOS consentilo in «Privacy e sicurezza». GitHub crea ogni file dal codice sorgente pubblico. Puoi verificarlo con la riga di comando di GitHub:

```sh
gh attestation verify <file> -R SenseiIssei/Odysync
```

## Buono a sapersi

**Servono i diritti di amministratore?**<br>
L’app funziona senza. Windows chiede conferma quando un aggiornamento viene installato per tutti gli utenti del computer.

**Cosa invia Odysync?**<br>
A me, niente. Per trovare gli aggiornamenti interroga i produttori dei tuoi programmi, che vedono il tuo indirizzo IP, come con qualsiasi sito web.

**Posso prima guardare senza cambiare nulla?**<br>
Sì. La riga di comando non richiede installazione: «odysync scan» elenca gli aggiornamenti e «odysync clean» misura i file inutili. Nessuno dei due modifica nulla.

**Quale sistema è testato meglio?**<br>
Windows. Prima di ogni versione si fanno installazioni reali su macchine di prova. Su macOS e Linux è stato provato meno.

## Altro, in inglese

[Tutte le funzioni](../../docs/features.md) · [Tutti i comandi](../../docs/command-line.md) · [Compilarlo da sé](../../docs/building.md) · [Privacy](../../docs/PRIVACY.md) · [MIT](../../LICENSE) · [GitHub Sponsors](https://github.com/sponsors/SenseiIssei) · [PayPal](https://paypal.me/DevMercySF) · [Ko-fi](https://ko-fi.com/senseiissei)

<sub>Nessun madrelingua ha ancora controllato questa traduzione. Se qualcosa suona male, scrivimelo su GitHub.</sub>

<sub>I nomi dei programmi appartengono ai rispettivi produttori.</sub>

</div>
