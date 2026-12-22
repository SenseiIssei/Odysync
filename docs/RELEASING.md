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

Nothing else repeats it. The HTTP user agent and `odysync --version` read it
from Cargo, the winget manifests from the tag. To check that none was missed,
search for the old version; only the changelog, `docs/` and `NEXT.md` may still
have it:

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
- [ ] README and screenshots show what the version looks like.
- [ ] "Rust CI" is green on exactly the commit that gets the tag, all three
      systems, `audit` and `deny` included.
- [ ] "Install paths" is green on the same commit, started by hand so that it
      covers every app and not just one per installer kind.
- [ ] The installer from the CI run (artifact `odysync-app-windows-latest`)
      installed over the previous version on a real machine: settings, holds,
      history and the schedule are still there, a scan runs, the app closes.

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
