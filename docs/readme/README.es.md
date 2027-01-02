<!-- Written by site/build.py from site/es.json. Change it there. -->
<div>

# Odysync

**Mantiene tus programas al día. Y comprueba de quién viene la actualización.**

Odysync actualiza programas y controladores y limpia archivos basura, por su cuenta si quieres. Obtiene las actualizaciones directamente de los fabricantes.

Gratis y de código abierto. Sin anuncios, sin cuenta, sin telemetría.

**[Descargar para Windows](https://github.com/SenseiIssei/Odysync/releases/latest)** · [macOS, Linux y línea de comandos](https://github.com/SenseiIssei/Odysync/releases/latest) · [Novedades](https://github.com/SenseiIssei/Odysync/releases/latest) · [Website](https://senseiissei.github.io/Odysync/es/)

```sh
winget install SenseiIssei.Odysync
```

<sub>[English](../../README.md) · [Deutsch](README.de.md) · **Español** · [Français](README.fr.md) · [Português](README.pt.md) · [Italiano](README.it.md) · [Nederlands](README.nl.md) · [Polski](README.pl.md) · [Čeština](README.cs.md) · [Русский](README.ru.md) · [Українська](README.uk.md) · [Türkçe](README.tr.md) · [العربية](README.ar.md) · [简体中文](README.zh.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [हिन्दी](README.hi.md) · [Bahasa Indonesia](README.id.md)</sub>

<picture>
  <source media="(prefers-reduced-motion: reduce) and (prefers-color-scheme: dark)" srcset="../../site/img/home-es-dark.webp">
  <source media="(prefers-reduced-motion: reduce) and (prefers-color-scheme: light)" srcset="../../site/img/home-es-light.webp">
  <source media="(prefers-color-scheme: dark)" srcset="../../site/img/care-es-dark.webp">
  <img src="../../site/img/care-es-light.webp" alt="Odysync se encarga: un clic, se instalan cuatro actualizaciones y se borran 7 GB de archivos basura" width="900">
</picture>

<sub>La página de inicio dice cómo está el equipo y qué tienes pendiente. Aquí con datos de ejemplo.</sub>

## De qué se encarga

**Programas**<br>
Busca versiones nuevas y las instala. Si un programa está abierto, Odysync le pide que se cierre o espera a que termines. Aquí también puedes instalar y desinstalar programas.

**Controladores**<br>
Desde Windows Update o directamente de NVIDIA. Antes se guarda el controlador actual, y no se instala nada hasta que lo apruebes.

**Archivos basura**<br>
Archivos temporales, cachés, archivos grandes y duplicados, instaladores antiguos y lo que dejan los programas desinstalados. Primero ves cuánto ocupan y luego decides qué se borra.

**Todo por sí solo**<br>
Cada día o cada semana, cuando no hay nadie delante del equipo. No con batería, ni durante un juego, una película o una presentación.

**Una vista general**<br>
Qué dispositivos tiene el equipo y qué controlador usan, qué carpetas ocupan el espacio, qué programa está usando un archivo y qué se inicia con Windows.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../site/img/updates-es-dark.webp">
  <img src="../../site/img/updates-es-light.webp" alt="Lista de actualizaciones con origen, versión antigua y versión nueva" width="900">
</picture>

<sub>Cada actualización muestra su origen y las dos versiones.</sub>

## Antes de que se ejecute un instalador

Los dos archivos tienen una firma válida. Solo uno viene de Mozilla.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../site/img/signatures-es-dark.svg">
  <img src="../../site/img/signatures-es-light.svg" alt="Los dos archivos tienen una firma válida. Solo uno viene de Mozilla." width="900">
</picture>

Odysync comprueba cada instalador que descarga. Si falla uno de estos puntos, se detiene.

1. **La versión**: Es exactamente la que aprobaste, no otra que haya salido entretanto.
2. **La dirección**: El archivo viene del fabricante, siempre por una conexión cifrada.
3. **El archivo**: Queda bloqueado mientras se comprueba, para que nadie pueda cambiarlo.
4. **La suma de comprobación**: Coincide con la que publica el fabricante, si publica una.
5. **La firma**: Es válida y pertenece al fabricante que Odysync espera. Una firma válida de cualquier otro no basta.

## 113 programas, directos del fabricante

En Windows, Odysync conoce estos programas sin necesidad de un gestor de paquetes. Si usas winget, Chocolatey o Scoop, también puede actualizar los suyos. En macOS y Linux trabaja con Homebrew, apt, dnf, pacman, Flatpak y otros.

<details>
<summary>Mostrar todos los programas</summary>

.NET Desktop Runtime, Anki, Anytype, AppFlowy, Audacity, AusweisApp, Bambu Studio, Beekeeper Studio, Beeper, Bruno, calibre, Canva, CMake, CPU-Z, Cryptomator, Cyberduck, DBeaver Community, draw.io, ElegooSlicer, Ente Photos, FastStone Image Viewer, FastStone Photo Resizer, GIMP, Git for Windows, Git LFS, GitHub CLI, Go, Google Chrome, Greenshot, HandBrake, HeidiSQL, HWMonitor, Jan, Joplin, Kdenlive, KeePassXC, KopiaUI, Krita, LibreOffice, LocalSend, Logseq, Mattermost, MediaInfo, Microsoft Azure CLI, Microsoft Azure Storage Explorer, Microsoft Visual C++ v14 Redistributable, Modrinth App, MongoDB Compass, Moonlight, Mozilla Firefox, Mozilla Firefox ESR, Mozilla Thunderbird, Mozilla Thunderbird ESR, Mp3tag, MuseScore Studio, MusicBrainz Picard, NAPS2, Nextcloud Desktop, Node.js, Notepad++, Notion, Notion Calendar, OBS Studio, Obsidian, Ollama, ONLYOFFICE Desktop Editors, OpenShot Video Editor, OrcaSlicer, Pale Moon, PDF-XChange Editor, PDFgear, PDFsam Basic, PicPick, Plex, Podman Desktop, Portfolio Performance, PowerShell 7, PowerToys, Proton VPN, PrusaSlicer, PuTTY, Revo Uninstaller, Rocket.Chat, RustDesk, Session, Shotcut, Signal, Simplenote, Slack, Standard Notes, Streamlabs Desktop, TeamSpeak 3 Client, Telegram Desktop, Thorium Reader, Todoist, Trezor Suite, Tuta Mail, Visual Studio Code, Vivaldi, VLC media player, Vortex, WinDirStat, WinMerge, Wireshark, WizTree, XMedia Recode, XnConvert, XnView MP, Yaak, Yubico Authenticator, Zed, Zoom Workplace, Zotero

</details>

[¿Falta un programa? Dímelo en GitHub.](https://github.com/SenseiIssei/Odysync/issues/new/choose)

## Lo que no toca

- Sin limpiador del registro. No aporta nada medible y puede estropear Windows.
- Sin acelerador de RAM. Vaciar la memoria hace el equipo más lento, no más rápido.
- Sin controladores de colecciones de terceros.
- Tu historial y tus cookies se quedan. Solo se borran las cachés.

## Windows y macOS mostrarán un aviso

Odysync todavía no está firmado, por eso ambos sistemas avisan al instalarlo. En Windows, elige «Más información» y luego «Ejecutar de todas formas». En macOS, permítelo en «Privacidad y seguridad». GitHub genera cada archivo a partir del código fuente público. Puedes comprobarlo con la línea de comandos de GitHub:

```sh
gh attestation verify <file> -R SenseiIssei/Odysync
```

## Conviene saber

**¿Necesita permisos de administrador?**<br>
La aplicación funciona sin ellos. Windows pregunta cuando una actualización se instala para todos los usuarios del equipo.

**¿Qué envía Odysync?**<br>
A mí, nada. Para encontrar actualizaciones pregunta a los fabricantes de tus programas, y ellos ven tu dirección IP, como con cualquier página web.

**¿Puedo mirar primero sin cambiar nada?**<br>
Sí. La línea de comandos no necesita instalación: «odysync scan» muestra las actualizaciones y «odysync clean» mide los archivos basura. Ninguno cambia nada.

**¿Qué sistema está mejor probado?**<br>
Windows. Antes de cada versión se hacen instalaciones reales en equipos de prueba. En macOS y Linux se ha probado menos.

## Más, en inglés

[Todas las funciones](../../docs/features.md) · [Todos los comandos](../../docs/command-line.md) · [Compilarlo tú mismo](../../docs/building.md) · [Privacidad](../../docs/PRIVACY.md) · [MIT](../../LICENSE) · [GitHub Sponsors](https://github.com/sponsors/SenseiIssei) · [PayPal](https://paypal.me/DevMercySF) · [Ko-fi](https://ko-fi.com/senseiissei)

<sub>Ningún hablante nativo ha revisado todavía esta traducción. Si algo suena mal, dímelo en GitHub.</sub>

<sub>Los nombres de los programas pertenecen a sus fabricantes.</sub>

</div>
