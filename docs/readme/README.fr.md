<!-- Written by site/build.py from site/fr.json. Change it there. -->
<div>

# Odysync

**Garde vos programmes à jour. Et vérifie d’où vient la mise à jour.**

Odysync met à jour vos programmes et pilotes et supprime les fichiers inutiles, tout seul si vous le souhaitez. Les mises à jour viennent directement des éditeurs.

Gratuit et open source. Pas de publicité, pas de compte, pas de télémétrie.

**[Télécharger pour Windows](https://github.com/SenseiIssei/Odysync/releases/latest)** · [macOS, Linux et ligne de commande](https://github.com/SenseiIssei/Odysync/releases/latest) · [Nouveautés](https://github.com/SenseiIssei/Odysync/releases/latest) · [Website](https://senseiissei.github.io/Odysync/fr/)

```sh
winget install SenseiIssei.Odysync
```

<sub>[English](../../README.md) · [Deutsch](README.de.md) · [Español](README.es.md) · **Français** · [Português](README.pt.md) · [Italiano](README.it.md) · [Nederlands](README.nl.md) · [Polski](README.pl.md) · [Čeština](README.cs.md) · [Русский](README.ru.md) · [Українська](README.uk.md) · [Türkçe](README.tr.md) · [العربية](README.ar.md) · [简体中文](README.zh.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [हिन्दी](README.hi.md) · [Bahasa Indonesia](README.id.md)</sub>

<picture>
  <source media="(prefers-reduced-motion: reduce) and (prefers-color-scheme: dark)" srcset="../../site/img/home-fr-dark.webp">
  <source media="(prefers-reduced-motion: reduce) and (prefers-color-scheme: light)" srcset="../../site/img/home-fr-light.webp">
  <source media="(prefers-color-scheme: dark)" srcset="../../site/img/care-fr-dark.webp">
  <img src="../../site/img/care-fr-light.webp" alt="Odysync s’en occupe : un clic, quatre mises à jour sont installées et 7 Go de fichiers inutiles supprimés" width="900">
</picture>

<sub>La page d’accueil dit comment va l’ordinateur et ce qui vous attend. Ici avec des données d’exemple.</sub>

## Ce dont il s’occupe

**Programmes**<br>
Trouve les nouvelles versions et les installe. Si un programme est ouvert, Odysync lui demande de se fermer ou attend que vous ayez fini. Vous pouvez aussi installer et désinstaller des programmes ici.

**Pilotes**<br>
Depuis Windows Update ou directement chez NVIDIA. Le pilote actuel est d’abord sauvegardé, et rien n’est installé sans votre accord.

**Fichiers inutiles**<br>
Fichiers temporaires, caches, gros fichiers, doublons, anciens fichiers d’installation et restes de programmes désinstallés. Vous voyez d’abord la taille, puis vous choisissez ce qui part.

**Le tout sans vous**<br>
Chaque jour ou chaque semaine, quand personne n’utilise l’ordinateur. Jamais sur batterie, ni pendant un jeu, un film ou une présentation.

**Une vue d’ensemble**<br>
Quels périphériques se trouvent dans l’ordinateur et quel pilote ils utilisent, quels dossiers prennent de la place, quel programme utilise un fichier et ce qui démarre avec Windows.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../site/img/updates-fr-dark.webp">
  <img src="../../site/img/updates-fr-light.webp" alt="Liste des mises à jour avec la source, l’ancienne et la nouvelle version" width="900">
</picture>

<sub>Chaque mise à jour indique sa source et les deux versions.</sub>

## Avant qu’un installeur puisse démarrer

Les deux fichiers ont une signature valide. Un seul vient de Mozilla.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../site/img/signatures-fr-dark.svg">
  <img src="../../site/img/signatures-fr-light.svg" alt="Les deux fichiers ont une signature valide. Un seul vient de Mozilla." width="900">
</picture>

Odysync vérifie chaque installeur qu’il télécharge. Si un seul de ces points ne va pas, il s’arrête.

1. **La version**: C’est exactement celle que vous avez acceptée, pas une autre sortie entre-temps.
2. **L’adresse**: Le fichier vient de l’éditeur, toujours par une connexion chiffrée.
3. **Le fichier**: Il est verrouillé pendant la vérification, pour que personne ne puisse le remplacer.
4. **La somme de contrôle**: Elle correspond à celle de l’éditeur, s’il en publie une.
5. **La signature**: Elle est valide et appartient à l’éditeur attendu. Une signature valide de quelqu’un d’autre ne suffit pas.

## 113 programmes, directement de l’éditeur

Sous Windows, Odysync connaît ces programmes sans aucun gestionnaire de paquets. Si vous utilisez winget, Chocolatey ou Scoop, il peut aussi mettre à jour les leurs. Sous macOS et Linux, il fonctionne avec Homebrew, apt, dnf, pacman, Flatpak et d’autres.

<details>
<summary>Afficher tous les programmes</summary>

.NET Desktop Runtime, Anki, Anytype, AppFlowy, Audacity, AusweisApp, Bambu Studio, Beekeeper Studio, Beeper, Bruno, calibre, Canva, CMake, CPU-Z, Cryptomator, Cyberduck, DBeaver Community, draw.io, ElegooSlicer, Ente Photos, FastStone Image Viewer, FastStone Photo Resizer, GIMP, Git for Windows, Git LFS, GitHub CLI, Go, Google Chrome, Greenshot, HandBrake, HeidiSQL, HWMonitor, Jan, Joplin, Kdenlive, KeePassXC, KopiaUI, Krita, LibreOffice, LocalSend, Logseq, Mattermost, MediaInfo, Microsoft Azure CLI, Microsoft Azure Storage Explorer, Microsoft Visual C++ v14 Redistributable, Modrinth App, MongoDB Compass, Moonlight, Mozilla Firefox, Mozilla Firefox ESR, Mozilla Thunderbird, Mozilla Thunderbird ESR, Mp3tag, MuseScore Studio, MusicBrainz Picard, NAPS2, Nextcloud Desktop, Node.js, Notepad++, Notion, Notion Calendar, OBS Studio, Obsidian, Ollama, ONLYOFFICE Desktop Editors, OpenShot Video Editor, OrcaSlicer, Pale Moon, PDF-XChange Editor, PDFgear, PDFsam Basic, PicPick, Plex, Podman Desktop, Portfolio Performance, PowerShell 7, PowerToys, Proton VPN, PrusaSlicer, PuTTY, Revo Uninstaller, Rocket.Chat, RustDesk, Session, Shotcut, Signal, Simplenote, Slack, Standard Notes, Streamlabs Desktop, TeamSpeak 3 Client, Telegram Desktop, Thorium Reader, Todoist, Trezor Suite, Tuta Mail, Visual Studio Code, Vivaldi, VLC media player, Vortex, WinDirStat, WinMerge, Wireshark, WizTree, XMedia Recode, XnConvert, XnView MP, Yaak, Yubico Authenticator, Zed, Zoom Workplace, Zotero

</details>

[Il manque un programme ? Dites-le-moi sur GitHub.](https://github.com/SenseiIssei/Odysync/issues/new/choose)

## Ce qu’il laisse tranquille

- Pas de nettoyeur de registre. Il n’apporte rien de mesurable et peut endommager Windows.
- Pas d’accélérateur de mémoire. Vider la mémoire ralentit l’ordinateur au lieu de l’accélérer.
- Pas de pilotes issus de collections tierces.
- Votre historique et vos cookies restent. Seuls les caches sont vidés.

## Windows et macOS afficheront un avertissement

Odysync n’est pas encore signé, c’est pourquoi les deux systèmes affichent un avertissement à l’installation. Sous Windows, choisissez « Informations complémentaires » puis « Exécuter quand même ». Sous macOS, autorisez-le dans « Confidentialité et sécurité ». GitHub construit chaque fichier à partir du code source public. Vous pouvez le vérifier avec la ligne de commande de GitHub :

```sh
gh attestation verify <file> -R SenseiIssei/Odysync
```

## Bon à savoir

**Faut-il des droits d’administrateur ?**<br>
L’application s’en passe. Windows pose la question quand une mise à jour est installée pour tous les utilisateurs de l’ordinateur.

**Qu’envoie Odysync ?**<br>
À moi, rien. Pour trouver les mises à jour, il interroge les éditeurs de vos programmes, qui voient votre adresse IP, comme pour n’importe quel site web.

**Puis-je d’abord regarder sans rien changer ?**<br>
Oui. La ligne de commande ne demande aucune installation : « odysync scan » liste les mises à jour et « odysync clean » mesure les fichiers inutiles. Aucune des deux ne change quoi que ce soit.

**Quel système est le mieux testé ?**<br>
Windows. Avant chaque version, de vraies installations ont lieu sur des machines de test. Sous macOS et Linux, les tests sont moins poussés.

## Plus de détails, en anglais

[Toutes les fonctions](../../docs/features.md) · [Toutes les commandes](../../docs/command-line.md) · [Le compiler soi-même](../../docs/building.md) · [Confidentialité](../../docs/PRIVACY.md) · [MIT](../../LICENSE) · [GitHub Sponsors](https://github.com/sponsors/SenseiIssei) · [PayPal](https://paypal.me/DevMercySF) · [Ko-fi](https://ko-fi.com/senseiissei)

<sub>Aucun locuteur natif n’a encore relu cette traduction. Si une phrase sonne faux, dites-le-moi sur GitHub.</sub>

<sub>Les noms des programmes appartiennent à leurs éditeurs.</sub>

</div>
