# Releasing

What it takes to publish a version, in order. A tag `v<version>` starts
`release.yml`, which builds, attests and **publishes at once**: there is no
draft in between, so everything above the tag has to be done before it.

## Where the version is written

| File | What |
|---|---|
| `Cargo.toml` | `[workspace.package] version`; every crate inherits it |
| `Cargo.lock` | the five `odysync*` packages; follows from `cargo check` |
| `apps/gui/src-tauri/tauri.conf.json` | names the installers and the installed program |
| `apps/gui/package.json` | the front-end |
| `apps/gui/package-lock.json` | twice, at the top; follows from `npm install --package-lock-only` |
| `apps/gui/src/demo/demo.ts` | what the browser demo shows |

Nothing else repeats it. The HTTP user agent, `odysync --version` and the
version details of `odysync.exe` (`crates/odysync-cli/build.rs`) read it from
Cargo, the winget manifests from the tag. To check that none was missed, search
for the old version; only the changelog, `docs/` and `NEXT.md` may still have
it:

```sh
git grep -nF "<old version>" -- ':!CHANGELOG.md' ':!docs' ':!NEXT.md'
```

`lang_backends.rs` contains `greenlet 3.1.1` in a test; that is another
program.

## Before the tag

- [ ] Everything that belongs in the version is merged, and nothing half-done.
- [ ] `CHANGELOG.md`: `[Unreleased]` becomes `[<version>] - <date>`, with an
      empty `[Unreleased]` above it.
- [ ] `docs/release-notes/v<version>.md` exists. Without it the release page
      says only the version number.
- [ ] The version is raised in the places above.
- [ ] No text is missing in any language that is offered, in the app, the
      notifications, the command line and the installer. A language that is not
      complete is left out of the choice, not shipped with gaps.
- [ ] README and screenshots show what the version looks like.
- [ ] "Rust CI" is green on exactly the commit that gets the tag, all three
      systems, `audit` and `deny` included.
- [ ] "Install paths" is green on the same commit, started by hand so that it
      covers every app and not just one per installer kind.
- [ ] `odysync.exe` and `odysync-gui.exe` from that run both say product
      "Odysync" and the new version: `(Get-Item <file>).VersionInfo`.
- [ ] The installer from the CI run (artifact `odysync-app-windows-latest`)
      installed over the previous version on a real machine: settings, holds,
      history and the schedule are still there, a scan runs, the app closes.

For 3.2.0 also:

- [ ] `odysync/signierung` (241845a) is merged: the code signing policy, the
      privacy policy and the SignPath route. Texts only. `release.yml` is
      changed for SignPath after they have said yes, not before.
- [ ] The installer speaks every language the app does. Tauri brings its own
      texts for 21 of the 30: English, German, French, Spanish, Italian,
      Portuguese (both), Dutch, Swedish, Norwegian, Polish, Turkish, Russian,
      Ukrainian, Arabic, Hebrew, Vietnamese, Japanese, Korean, Chinese (both).
      Danish, Finnish, Czech, Hungarian, Romanian, Greek, Hindi, Thai and
      Indonesian exist in NSIS itself but not in Tauri: each needs a file under
      `nsis.customLanguageFiles` with the strings of Tauri's `English.nsh`.
      Checked against Tauri CLI 2.13.1. `tauri.conf.json` lists only English
      and German so far.

## The tag

```sh
git tag -a v<version> -m "Odysync <version>" <commit>
git push origin v<version>
```

## After it

- [ ] All files are on the release page, each with its `.sha256`: the Windows
      installer and zip, two macOS archives and the `.dmg`, `.deb`, `.rpm`,
      AppImage and the Linux archive.
- [ ] `gh attestation verify <file> -R SenseiIssei/Odysync` passes for the
      Windows installer.
- [ ] An installed older version reports the new one (`odysync self-check`).
- [ ] The winget manifests are in the run's artifact `winget-manifests`.
      Submitting them is a decision of its own.

If a build fails, fix it on `main` and start `release.yml` by hand with the
existing tag; it takes the code from the tag and only the workflow from the
branch. If the code itself is wrong, publish the next patch version. A
published tag is never moved: attestations and other people's hashes point at
it.
