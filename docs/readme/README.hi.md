<!-- Written by site/build.py from site/hi.json. Change it there. -->
<div>

# Odysync

**आपके प्रोग्राम अपडेट रखता है। और जाँचता है कि अपडेट किसका है।**

Odysync प्रोग्राम और ड्राइवर अपडेट करता है और जंक फ़ाइलें हटाता है, आप चाहें तो अपने आप। अपडेट सीधे निर्माताओं से आते हैं।

मुफ़्त और ओपन सोर्स। न विज्ञापन, न खाता, न टेलीमेट्री।

**[Windows के लिए डाउनलोड करें](https://github.com/SenseiIssei/Odysync/releases/latest)** · [macOS, Linux और कमांड लाइन](https://github.com/SenseiIssei/Odysync/releases/latest) · [नया क्या है](https://github.com/SenseiIssei/Odysync/releases/latest) · [Website](https://senseiissei.github.io/Odysync/hi/)

```sh
winget install SenseiIssei.Odysync
```

<sub>[English](../../README.md) · [Deutsch](README.de.md) · [Español](README.es.md) · [Français](README.fr.md) · [Português](README.pt.md) · [Italiano](README.it.md) · [Nederlands](README.nl.md) · [Polski](README.pl.md) · [Čeština](README.cs.md) · [Русский](README.ru.md) · [Українська](README.uk.md) · [Türkçe](README.tr.md) · [العربية](README.ar.md) · [简体中文](README.zh.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · **हिन्दी** · [Bahasa Indonesia](README.id.md)</sub>

<picture>
  <source media="(prefers-reduced-motion: reduce) and (prefers-color-scheme: dark)" srcset="../../site/img/home-hi-dark.webp">
  <source media="(prefers-reduced-motion: reduce) and (prefers-color-scheme: light)" srcset="../../site/img/home-hi-light.webp">
  <source media="(prefers-color-scheme: dark)" srcset="../../site/img/care-hi-dark.webp">
  <img src="../../site/img/care-hi-light.webp" alt="Odysync सब संभालता है: एक क्लिक, चार अपडेट इंस्टॉल होते हैं और 7 GB बेकार फ़ाइलें हटती हैं" width="900">
</picture>

<sub>होम पेज बताता है कि कंप्यूटर कैसा चल रहा है और क्या बाकी है। यहाँ नमूना डेटा दिखाया गया है।</sub>

## यह क्या सँभालता है

**प्रोग्राम**<br>
नए वर्शन ढूँढकर इंस्टॉल करता है। प्रोग्राम खुला हो तो Odysync उसे बंद होने को कहता है या आपका काम पूरा होने तक रुकता है। यहाँ से नए प्रोग्राम इंस्टॉल और पुराने हटाए भी जा सकते हैं।

**ड्राइवर**<br>
Windows Update से या सीधे NVIDIA से। पहले मौजूदा ड्राइवर सहेजा जाता है, और आपकी हाँ के बिना कुछ इंस्टॉल नहीं होता।

**जंक फ़ाइलें**<br>
अस्थायी फ़ाइलें, कैश, बड़ी और डुप्लिकेट फ़ाइलें, पुराने इंस्टॉलर, और हटाए गए प्रोग्राम जो पीछे छोड़ गए। पहले आकार देखिए, फिर चुनिए कि क्या हटाना है।

**सब कुछ अपने आप**<br>
हर दिन या हर हफ़्ते, जब कंप्यूटर पर कोई न हो। बैटरी पर नहीं, और गेम, फ़िल्म या प्रेज़ेंटेशन के दौरान भी नहीं।

**एक नज़र में**<br>
कंप्यूटर में कौन से डिवाइस हैं और वे कौन सा ड्राइवर इस्तेमाल करते हैं, कौन से फ़ोल्डर जगह घेरते हैं, कौन सा प्रोग्राम किसी फ़ाइल का इस्तेमाल कर रहा है, और Windows के साथ क्या शुरू होता है।

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../site/img/updates-hi-dark.webp">
  <img src="../../site/img/updates-hi-light.webp" alt="स्रोत, पुराने और नए वर्शन के साथ अपडेट की सूची" width="900">
</picture>

<sub>हर अपडेट के साथ उसका स्रोत और दोनों वर्शन दिखते हैं।</sub>

## इंस्टॉलर चलने से पहले

दोनों फ़ाइलों के हस्ताक्षर मान्य हैं। लेकिन Mozilla की सिर्फ़ एक है।

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../site/img/signatures-hi-dark.svg">
  <img src="../../site/img/signatures-hi-light.svg" alt="दोनों फ़ाइलों के हस्ताक्षर मान्य हैं। लेकिन Mozilla की सिर्फ़ एक है।" width="900">
</picture>

Odysync अपने डाउनलोड किए हर इंस्टॉलर को जाँचता है। इनमें से एक भी बात ग़लत हो तो रुक जाता है।

1. **वर्शन**: ठीक वही है जिस पर आपने हाँ कही थी, बीच में आया कोई दूसरा नहीं।
2. **पता**: फ़ाइल निर्माता से आती है, और पूरे रास्ते कनेक्शन एन्क्रिप्टेड रहता है।
3. **फ़ाइल**: जाँच के दौरान लॉक रहती है, ताकि कोई उसे बदल न सके।
4. **चेकसम**: निर्माता ने प्रकाशित किया हो तो उससे मेल खाता है।
5. **हस्ताक्षर**: मान्य है और उसी निर्माता का है जिसकी Odysync को उम्मीद है। किसी और का मान्य हस्ताक्षर काफ़ी नहीं है।

## 113 प्रोग्राम, सीधे निर्माता से

Windows पर Odysync इन प्रोग्रामों को बिना किसी पैकेज मैनेजर के पहचानता है। आप winget, Chocolatey या Scoop इस्तेमाल करते हैं तो यह उनके प्रोग्राम भी अपडेट कर सकता है। macOS और Linux पर यह Homebrew, apt, dnf, pacman, Flatpak और दूसरों के साथ काम करता है।

<details>
<summary>सभी प्रोग्राम दिखाएँ</summary>

.NET Desktop Runtime, Anki, Anytype, AppFlowy, Audacity, AusweisApp, Bambu Studio, Beekeeper Studio, Beeper, Bruno, calibre, Canva, CMake, CPU-Z, Cryptomator, Cyberduck, DBeaver Community, draw.io, ElegooSlicer, Ente Photos, FastStone Image Viewer, FastStone Photo Resizer, GIMP, Git for Windows, Git LFS, GitHub CLI, Go, Google Chrome, Greenshot, HandBrake, HeidiSQL, HWMonitor, Jan, Joplin, Kdenlive, KeePassXC, KopiaUI, Krita, LibreOffice, LocalSend, Logseq, Mattermost, MediaInfo, Microsoft Azure CLI, Microsoft Azure Storage Explorer, Microsoft Visual C++ v14 Redistributable, Modrinth App, MongoDB Compass, Moonlight, Mozilla Firefox, Mozilla Firefox ESR, Mozilla Thunderbird, Mozilla Thunderbird ESR, Mp3tag, MuseScore Studio, MusicBrainz Picard, NAPS2, Nextcloud Desktop, Node.js, Notepad++, Notion, Notion Calendar, OBS Studio, Obsidian, Ollama, ONLYOFFICE Desktop Editors, OpenShot Video Editor, OrcaSlicer, Pale Moon, PDF-XChange Editor, PDFgear, PDFsam Basic, PicPick, Plex, Podman Desktop, Portfolio Performance, PowerShell 7, PowerToys, Proton VPN, PrusaSlicer, PuTTY, Revo Uninstaller, Rocket.Chat, RustDesk, Session, Shotcut, Signal, Simplenote, Slack, Standard Notes, Streamlabs Desktop, TeamSpeak 3 Client, Telegram Desktop, Thorium Reader, Todoist, Trezor Suite, Tuta Mail, Visual Studio Code, Vivaldi, VLC media player, Vortex, WinDirStat, WinMerge, Wireshark, WizTree, XMedia Recode, XnConvert, XnView MP, Yaak, Yubico Authenticator, Zed, Zoom Workplace, Zotero

</details>

[कोई प्रोग्राम छूट गया? मुझे GitHub पर बताइए।](https://github.com/SenseiIssei/Odysync/issues/new/choose)

## यह किन चीज़ों को नहीं छूता

- रजिस्ट्री क्लीनर नहीं। उससे कोई मापने लायक फ़ायदा नहीं होता और Windows ख़राब हो सकता है।
- RAM बूस्टर नहीं। मेमोरी खाली करने से कंप्यूटर तेज़ नहीं, धीमा होता है।
- तीसरे पक्ष के संग्रहों से ड्राइवर नहीं।
- ब्राउज़र का इतिहास और कुकी बने रहते हैं। सिर्फ़ कैश हटाया जाता है।

## Windows और macOS चेतावनी दिखाएँगे

Odysync पर अभी हस्ताक्षर नहीं हैं, इसलिए दोनों सिस्टम इंस्टॉल करते समय चेतावनी दिखाते हैं। Windows पर “अधिक जानकारी” और फिर “फिर भी चलाएँ” (Run anyway) चुनिए। macOS पर “गोपनीयता और सुरक्षा” में अनुमति दीजिए। हर फ़ाइल GitHub सार्वजनिक सोर्स कोड से बनाता है। इसे GitHub की कमांड लाइन से जाँचा जा सकता है:

```sh
gh attestation verify <file> -R SenseiIssei/Odysync
```

## जानना अच्छा है

**क्या एडमिनिस्ट्रेटर अधिकार चाहिए?**<br>
ऐप उनके बिना चलता है। जब कोई अपडेट कंप्यूटर के सभी उपयोगकर्ताओं के लिए इंस्टॉल होता है, तब Windows पूछता है।

**Odysync क्या भेजता है?**<br>
मुझे कुछ नहीं। अपडेट ढूँढने के लिए यह आपके प्रोग्रामों के निर्माताओं से पूछता है, और उन्हें आपका IP पता दिखता है, जैसे किसी भी वेबसाइट पर।

**क्या बिना कुछ बदले पहले सिर्फ़ देखा जा सकता है?**<br>
हाँ। कमांड लाइन को इंस्टॉल करने की ज़रूरत नहीं: “odysync scan” अपडेट दिखाता है और “odysync clean” जंक फ़ाइलों का आकार मापता है। दोनों में से कोई भी कुछ नहीं बदलता।

**सबसे ज़्यादा जाँचा हुआ सिस्टम कौन-सा है?**<br>
Windows। हर वर्शन से पहले टेस्ट मशीनों पर असली इंस्टॉलेशन चलते हैं। macOS और Linux पर कम आज़माया गया है।

## और जानकारी (अंग्रेज़ी में)

[सभी सुविधाएँ](../../docs/features.md) · [सभी कमांड](../../docs/command-line.md) · [खुद बिल्ड करें](../../docs/building.md) · [गोपनीयता](../../docs/PRIVACY.md) · [MIT](../../LICENSE) · [GitHub Sponsors](https://github.com/sponsors/SenseiIssei) · [PayPal](https://paypal.me/DevMercySF) · [Ko-fi](https://ko-fi.com/senseiissei)

<sub>इस अनुवाद को अभी किसी हिंदी मातृभाषी ने नहीं जाँचा है। कुछ अटपटा लगे तो मुझे GitHub पर बताइए।</sub>

<sub>प्रोग्रामों के नाम उनके निर्माताओं के हैं।</sub>

</div>
