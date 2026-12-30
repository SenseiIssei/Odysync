# Privacy

Odysync has no account, no telemetry, no advertising and no server of its own.
Nothing about you or your computer is sent to the author of Odysync.

To find and install updates it has to ask the people who publish them. Like
every web request, these show the other side your IP address. Odysync's own
requests also carry the name and version of Odysync.

## Who is asked, and when

| Who | What for | What they learn |
|---|---|---|
| GitHub, and the publishers named in the built-in catalogue | newest version and installer of programs you have installed | which program is asked about |
| NVIDIA | newest graphics driver, when an NVIDIA card is present | the model of the card and the Windows version |
| Microsoft | .NET, Visual C++ and DirectX runtimes; Windows Update and Defender through Windows itself | which runtime is asked about; for Windows Update, whatever Windows sends |
| Package managers you have installed, such as winget, Homebrew, apt, pip, npm or cargo | their own update check | depends on the tool; usually the names of the packages you installed with it |
| App update feeds (macOS) | newest version of apps that use Sparkle | which app is asked about |

The services behind these have privacy policies of their own.

A scan runs when the app opens, at the interval in Settings while it stays in
the tray (24 hours unless changed), when you start one, and on a schedule you
set up. On Windows, the installer downloads Microsoft's WebView2 runtime if the
computer does not have it.

## How to turn it off

- **Settings, scan interval:** 0 means no scans in the background.
- **Sources** can be switched off one by one.
- **Schedules** exist only if you create them, and can be removed in the app.

## What stays on your computer

Settings, update history, logs, scan results and driver backups. The security
page reads its information locally and sends none of it anywhere. A diagnostics
report is written to a file for you and goes nowhere unless you share it.

## Links

Links in the app, for example to a release page, PayPal or Ko-fi, open in your
browser only when you click them.
