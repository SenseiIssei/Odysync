# Code signing policy

> **Status: not signed yet.** Current releases carry no code signature. This page
> describes the rules that apply once a certificate has been granted.
> The project intends to apply to the SignPath Foundation. When it is accepted,
> this note is replaced by the attribution the foundation asks for.

## What is signed

Only files built from this repository: `odysync.exe`, `odysync-gui.exe`,
`odysync-background.exe` and the
Windows installer. Files made by other projects are never signed as Odysync.
Every signed file names the product "Odysync" and the version of the release.

## How a release is built

1. The version is tagged in this repository.
2. [The release workflow](../.github/workflows/release.yml) builds the tag on
   machines provided by GitHub. Nothing built on a private computer is signed.
3. The approver checks the tag, the commit and the workflow run, and approves
   each signing request by hand. No release is signed automatically.
4. Every file is published with a SHA-256 checksum and a build attestation:
   `gh attestation verify <file> -R SenseiIssei/Odysync`.

## Who does what

| Role | Who |
|---|---|
| Author, may change the source | [SenseiIssei](https://github.com/SenseiIssei) |
| Reviewer, checks every change by others | [SenseiIssei](https://github.com/SenseiIssei) |
| Approver, releases each signing request | [SenseiIssei](https://github.com/SenseiIssei) |

Multi-factor authentication is required for all of them, on GitHub and with the
signing service. Changes by others arrive as pull requests and are reviewed
before they are merged.

## Privacy

See the [privacy policy](PRIVACY.md).

## Changes to your system

Odysync installs updates, removes files and changes settings. It says what it is
about to do first. Automatic care runs only after you have set it up. The
installer registers an uninstaller: Settings, Apps, Installed apps, Odysync.

## Reporting a problem

If a file signed as Odysync looks wrong, please
[open an issue](https://github.com/SenseiIssei/Odysync/issues) with its SHA-256
and where you got it.
