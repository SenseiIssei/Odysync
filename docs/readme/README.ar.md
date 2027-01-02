<!-- Written by site/build.py from site/ar.json. Change it there. -->
<div dir="rtl">

# Odysync

**يبقي برامجك محدّثة. ويتحقق من مصدر كل تحديث.**

يحدّث Odysync البرامج وبرامج التشغيل ويحذف الملفات غير الضرورية، ومن تلقاء نفسه إن أردت. ويجلب التحديثات مباشرة من الشركات المنتجة.

مجاني ومفتوح المصدر. بلا إعلانات، بلا حساب، بلا جمع لبيانات الاستخدام.

**[تنزيل لنظام Windows](https://github.com/SenseiIssei/Odysync/releases/latest)** · [macOS وLinux وسطر الأوامر](https://github.com/SenseiIssei/Odysync/releases/latest) · [ما الجديد](https://github.com/SenseiIssei/Odysync/releases/latest) · [Website](https://senseiissei.github.io/Odysync/ar/)

```sh
winget install SenseiIssei.Odysync
```

<sub>[English](../../README.md) · [Deutsch](README.de.md) · [Español](README.es.md) · [Français](README.fr.md) · [Português](README.pt.md) · [Italiano](README.it.md) · [Nederlands](README.nl.md) · [Polski](README.pl.md) · [Čeština](README.cs.md) · [Русский](README.ru.md) · [Українська](README.uk.md) · [Türkçe](README.tr.md) · **العربية** · [简体中文](README.zh.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [हिन्दी](README.hi.md) · [Bahasa Indonesia](README.id.md)</sub>

<picture>
  <source media="(prefers-reduced-motion: reduce) and (prefers-color-scheme: dark)" srcset="../../site/img/home-ar-dark.webp">
  <source media="(prefers-reduced-motion: reduce) and (prefers-color-scheme: light)" srcset="../../site/img/home-ar-light.webp">
  <source media="(prefers-color-scheme: dark)" srcset="../../site/img/care-ar-dark.webp">
  <img src="../../site/img/care-ar-light.webp" alt="يتولى Odysync الأمر: بنقرة واحدة تُثبَّت أربعة تحديثات ويُحذف 7 غيغابايت من الملفات غير الضرورية" width="900">
</picture>

<sub>تخبرك الصفحة الرئيسية بحال الحاسوب وبما ينتظرك. هنا ببيانات تجريبية.</sub>

## ما الذي يتولاه

**البرامج**<br>
يعثر على الإصدارات الجديدة ويثبّتها. إذا كان البرنامج مفتوحًا، يطلب منه Odysync أن يُغلق أو ينتظر حتى تنتهي. ويمكنك أيضًا تثبيت البرامج وإلغاء تثبيتها من هنا.

**برامج التشغيل**<br>
من Windows Update أو مباشرة من NVIDIA. يُحفظ برنامج التشغيل الحالي أولًا، ولا يُثبَّت شيء قبل موافقتك.

**الملفات غير الضرورية**<br>
الملفات المؤقتة وذاكرة التخزين المؤقت والملفات الكبيرة والمكررة وملفات التثبيت القديمة، وما تتركه البرامج بعد إلغاء تثبيتها. ترى الحجم أولًا، ثم تختار ما يُحذف.

**كل ذلك تلقائيًا**<br>
يوميًا أو أسبوعيًا حين لا يكون أحد أمام الحاسوب. ليس عند العمل على البطارية، ولا أثناء لعبة أو فيلم أو عرض تقديمي.

**نظرة عامة**<br>
ما الأجهزة الموجودة في الكمبيوتر وما برامج التشغيل التي تستخدمها، وما المجلدات التي تشغل المساحة، وما البرنامج الذي يستخدم ملفًا، وما الذي يبدأ مع Windows.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../site/img/updates-ar-dark.webp">
  <img src="../../site/img/updates-ar-light.webp" alt="قائمة التحديثات مع المصدر والإصدار القديم والجديد" width="900">
</picture>

<sub>يظهر مع كل تحديث مصدره وكلا الإصدارين.</sub>

## قبل أن يُسمح لملف تثبيت بالعمل

كلا الملفين يحمل توقيعًا صالحًا، لكن واحدًا منهما فقط من Mozilla.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../site/img/signatures-ar-dark.svg">
  <img src="../../site/img/signatures-ar-light.svg" alt="كلا الملفين يحمل توقيعًا صالحًا، لكن واحدًا منهما فقط من Mozilla." width="900">
</picture>

يتحقق Odysync من كل ملف تثبيت ينزّله. وإذا لم تصحّ إحدى هذه النقاط، يتوقف.

1. **الإصدار**: هو بالضبط الإصدار الذي وافقت عليه، لا إصدار آخر صدر في هذه الأثناء.
2. **العنوان**: يأتي الملف من الشركة المنتجة عبر اتصال مشفّر في جميع المراحل.
3. **الملف**: يبقى مقفلًا أثناء الفحص كي لا يستطيع أحد استبداله.
4. **المجموع الاختباري**: يطابق ما تنشره الشركة المنتجة، إن كانت تنشره.
5. **التوقيع**: صالح ويعود إلى الشركة التي يتوقعها Odysync. ولا يكفي توقيع صالح من جهة أخرى.

## برامج مباشرة من الشركة المنتجة: 113

على Windows يعرف Odysync هذه البرامج دون أي مدير حزم. وإذا كنت تستخدم winget أو Chocolatey أو Scoop، فيمكنه تحديث برامجها أيضًا. وعلى macOS وLinux يعمل مع Homebrew وapt وdnf وpacman وFlatpak وغيرها.

<details>
<summary>عرض كل البرامج</summary>

<bdi dir="ltr">.NET Desktop Runtime</bdi>، <bdi dir="ltr">Anki</bdi>، <bdi dir="ltr">Anytype</bdi>، <bdi dir="ltr">AppFlowy</bdi>، <bdi dir="ltr">Audacity</bdi>، <bdi dir="ltr">AusweisApp</bdi>، <bdi dir="ltr">Bambu Studio</bdi>، <bdi dir="ltr">Beekeeper Studio</bdi>، <bdi dir="ltr">Beeper</bdi>، <bdi dir="ltr">Bruno</bdi>، <bdi dir="ltr">calibre</bdi>، <bdi dir="ltr">Canva</bdi>، <bdi dir="ltr">CMake</bdi>، <bdi dir="ltr">CPU-Z</bdi>، <bdi dir="ltr">Cryptomator</bdi>، <bdi dir="ltr">Cyberduck</bdi>، <bdi dir="ltr">DBeaver Community</bdi>، <bdi dir="ltr">draw.io</bdi>، <bdi dir="ltr">ElegooSlicer</bdi>، <bdi dir="ltr">Ente Photos</bdi>، <bdi dir="ltr">FastStone Image Viewer</bdi>، <bdi dir="ltr">FastStone Photo Resizer</bdi>، <bdi dir="ltr">GIMP</bdi>، <bdi dir="ltr">Git for Windows</bdi>، <bdi dir="ltr">Git LFS</bdi>، <bdi dir="ltr">GitHub CLI</bdi>، <bdi dir="ltr">Go</bdi>، <bdi dir="ltr">Google Chrome</bdi>، <bdi dir="ltr">Greenshot</bdi>، <bdi dir="ltr">HandBrake</bdi>، <bdi dir="ltr">HeidiSQL</bdi>، <bdi dir="ltr">HWMonitor</bdi>، <bdi dir="ltr">Jan</bdi>، <bdi dir="ltr">Joplin</bdi>، <bdi dir="ltr">Kdenlive</bdi>، <bdi dir="ltr">KeePassXC</bdi>، <bdi dir="ltr">KopiaUI</bdi>، <bdi dir="ltr">Krita</bdi>، <bdi dir="ltr">LibreOffice</bdi>، <bdi dir="ltr">LocalSend</bdi>، <bdi dir="ltr">Logseq</bdi>، <bdi dir="ltr">Mattermost</bdi>، <bdi dir="ltr">MediaInfo</bdi>، <bdi dir="ltr">Microsoft Azure CLI</bdi>، <bdi dir="ltr">Microsoft Azure Storage Explorer</bdi>، <bdi dir="ltr">Microsoft Visual C++ v14 Redistributable</bdi>، <bdi dir="ltr">Modrinth App</bdi>، <bdi dir="ltr">MongoDB Compass</bdi>، <bdi dir="ltr">Moonlight</bdi>، <bdi dir="ltr">Mozilla Firefox</bdi>، <bdi dir="ltr">Mozilla Firefox ESR</bdi>، <bdi dir="ltr">Mozilla Thunderbird</bdi>، <bdi dir="ltr">Mozilla Thunderbird ESR</bdi>، <bdi dir="ltr">Mp3tag</bdi>، <bdi dir="ltr">MuseScore Studio</bdi>، <bdi dir="ltr">MusicBrainz Picard</bdi>، <bdi dir="ltr">NAPS2</bdi>، <bdi dir="ltr">Nextcloud Desktop</bdi>، <bdi dir="ltr">Node.js</bdi>، <bdi dir="ltr">Notepad++</bdi>، <bdi dir="ltr">Notion</bdi>، <bdi dir="ltr">Notion Calendar</bdi>، <bdi dir="ltr">OBS Studio</bdi>، <bdi dir="ltr">Obsidian</bdi>، <bdi dir="ltr">Ollama</bdi>، <bdi dir="ltr">ONLYOFFICE Desktop Editors</bdi>، <bdi dir="ltr">OpenShot Video Editor</bdi>، <bdi dir="ltr">OrcaSlicer</bdi>، <bdi dir="ltr">Pale Moon</bdi>، <bdi dir="ltr">PDF-XChange Editor</bdi>، <bdi dir="ltr">PDFgear</bdi>، <bdi dir="ltr">PDFsam Basic</bdi>، <bdi dir="ltr">PicPick</bdi>، <bdi dir="ltr">Plex</bdi>، <bdi dir="ltr">Podman Desktop</bdi>، <bdi dir="ltr">Portfolio Performance</bdi>، <bdi dir="ltr">PowerShell 7</bdi>، <bdi dir="ltr">PowerToys</bdi>، <bdi dir="ltr">Proton VPN</bdi>، <bdi dir="ltr">PrusaSlicer</bdi>، <bdi dir="ltr">PuTTY</bdi>، <bdi dir="ltr">Revo Uninstaller</bdi>، <bdi dir="ltr">Rocket.Chat</bdi>، <bdi dir="ltr">RustDesk</bdi>، <bdi dir="ltr">Session</bdi>، <bdi dir="ltr">Shotcut</bdi>، <bdi dir="ltr">Signal</bdi>، <bdi dir="ltr">Simplenote</bdi>، <bdi dir="ltr">Slack</bdi>، <bdi dir="ltr">Standard Notes</bdi>، <bdi dir="ltr">Streamlabs Desktop</bdi>، <bdi dir="ltr">TeamSpeak 3 Client</bdi>، <bdi dir="ltr">Telegram Desktop</bdi>، <bdi dir="ltr">Thorium Reader</bdi>، <bdi dir="ltr">Todoist</bdi>، <bdi dir="ltr">Trezor Suite</bdi>، <bdi dir="ltr">Tuta Mail</bdi>، <bdi dir="ltr">Visual Studio Code</bdi>، <bdi dir="ltr">Vivaldi</bdi>، <bdi dir="ltr">VLC media player</bdi>، <bdi dir="ltr">Vortex</bdi>، <bdi dir="ltr">WinDirStat</bdi>، <bdi dir="ltr">WinMerge</bdi>، <bdi dir="ltr">Wireshark</bdi>، <bdi dir="ltr">WizTree</bdi>، <bdi dir="ltr">XMedia Recode</bdi>، <bdi dir="ltr">XnConvert</bdi>، <bdi dir="ltr">XnView MP</bdi>، <bdi dir="ltr">Yaak</bdi>، <bdi dir="ltr">Yubico Authenticator</bdi>، <bdi dir="ltr">Zed</bdi>، <bdi dir="ltr">Zoom Workplace</bdi>، <bdi dir="ltr">Zotero</bdi>

</details>

[هل ينقص برنامج؟ أخبرني على GitHub.](https://github.com/SenseiIssei/Odysync/issues/new/choose)

## ما الذي لا يمسّه

- لا منظّف للسجل. لا فائدة ملموسة منه، وقد يُعطب Windows.
- لا مسرّع للذاكرة. تفريغ الذاكرة يبطئ الحاسوب ولا يسرّعه.
- لا برامج تشغيل من مجموعات أطراف أخرى.
- يبقى سجل المتصفح وملفات تعريف الارتباط. ولا تُفرَّغ إلا ذاكرة التخزين المؤقت.

## سيعرض Windows وmacOS تحذيرًا

لم يُوقَّع Odysync نفسه بعد، لذلك يعرض كلا النظامين تحذيرًا عند التثبيت. على Windows اختر «مزيد من المعلومات» ثم «تشغيل على أي حال» (Run anyway). وعلى macOS اسمح به في «الخصوصية والأمن». يبني GitHub كل ملف من الشيفرة المصدرية العلنية، ويمكنك التحقق من ذلك بسطر أوامر GitHub:

```sh
gh attestation verify <file> -R SenseiIssei/Odysync
```

## من المفيد أن تعرف

**هل يحتاج إلى صلاحيات المسؤول؟**<br>
يعمل التطبيق من دونها. ويسألك Windows عندما يُثبَّت تحديث لكل مستخدمي الحاسوب.

**ماذا يرسل Odysync؟**<br>
لا شيء إليّ. للعثور على التحديثات يسأل الشركات المنتجة لبرامجك، وهي ترى عنوان IP الخاص بك كما في أي موقع.

**هل يمكنني أن أنظر أولًا دون تغيير شيء؟**<br>
نعم. لا يحتاج سطر الأوامر إلى تثبيت: يعرض «odysync scan» التحديثات، ويقيس «odysync clean» الملفات غير الضرورية. ولا يغيّر أي منهما شيئًا.

**ما النظام الأكثر اختبارًا؟**<br>
Windows. قبل كل إصدار تُجرى عمليات تثبيت حقيقية على أجهزة اختبار. أما على macOS وLinux فالاختبارات أقل.

## المزيد بالإنجليزية

[كل الوظائف](../../docs/features.md) · [كل الأوامر](../../docs/command-line.md) · [البناء من المصدر](../../docs/building.md) · [الخصوصية](../../docs/PRIVACY.md) · [MIT](../../LICENSE) · [GitHub Sponsors](https://github.com/sponsors/SenseiIssei) · [PayPal](https://paypal.me/DevMercySF) · [Ko-fi](https://ko-fi.com/senseiissei)

<sub>لم يراجع هذه الترجمة أي متحدث أصلي بعد. إذا بدا شيء غير سليم، فأخبرني على GitHub.</sub>

<sub>أسماء البرامج ملك لأصحابها.</sub>

</div>
