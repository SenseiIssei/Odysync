# All commands

[Back to the README](../README.md)

```sh
odysync care --dry-run               # what one-click care would do: safe updates + junk files
odysync care                         # do it (drivers, firmware and pip/npm are left for you)
odysync health                       # disk and battery health

odysync scan                         # what can be updated, and what is held back and why
odysync apply                        # install everything that passes the safety rules
odysync apply --only vscode --yes    # one package, no prompt
odysync apply --yes --unattended     # for scripts: leaves drivers, firmware and pip/npm to you
odysync scan --backend direct        # ask one source only (naming an opt-in source enables it for this run)

odysync programs                     # what is installed, and what Odysync can install (Windows)
odysync install vlc firefox          # new programs, straight from their publishers
odysync programs export list.json    # the installed programs, to take along to another PC
odysync programs import list.json    # show what is missing here, ask, install it

odysync clean                        # measure reclaimable space; deletes nothing
odysync clean --apply                # remove the safe-by-default categories
odysync large-files --min-mb 500     # the biggest files in your home folder
odysync large-files --installers     # old installers in the download folder; deletes nothing
odysync full-drives                  # drives that are almost full (Windows)
odysync duplicates                   # files with the same content; deletes nothing
odysync leftovers                    # broken shortcuts and entries of programs that are gone (Windows)

odysync drivers backup               # export the driver store (Windows, as administrator)
odysync components                   # Visual C++, DirectX and .NET status (Windows)
odysync devices                      # devices Windows reports as not working
odysync hardware                     # maker, model and driver of every device
odysync drivers optional             # drivers Windows Update has but does not install (Windows)
odysync folders --folder <path>      # which folders take up the space
odysync background                   # tasks and services that start with Windows
odysync startup                      # programs that start at sign-in
odysync changes                      # what Odysync switched there; `changes undo` puts it back
odysync sysinfo                      # processor, memory, graphics, disks

odysync hold vscode                  # never update this one
odysync schedule --frequency daily --care   # automatic care
odysync backends                     # every source, and who verifies what it installs
```

`odysync --help` and `odysync <command> --help` list everything; `--json` prints exactly one document on stdout. Exit codes: 0 fine, 1 something failed, 2 nothing could be checked or done. Ctrl-C during an install finishes the package in progress and skips the rest.

## Files to download

Download the package for your system from the [**latest release**](https://github.com/SenseiIssei/Odysync/releases/latest). Every file has a `.sha256` next to it.

| System | App | CLI |
|---|---|---|
| Windows 10/11 (x64) | `Odysync_<version>_x64-setup.exe` | `odysync-windows-x86_64.zip` |
| macOS 11+ | `Odysync_<version>_aarch64.dmg` (Apple Silicon) | `odysync-macos-arm64.tar.gz`, `odysync-macos-x86_64.tar.gz` |
| Linux (x64) | `.deb`, `.rpm` or `.AppImage` | `odysync-linux-x86_64.tar.gz` |

## The warning when you install it

The releases are **not code-signed yet**. A certificate costs money or needs an application, and Odysync does not have one so far. That is an odd thing to read from a program that refuses unsigned installers itself, so here is what you can do:

- **Windows** shows "Windows protected your PC". Choose *More info*, then *Run anyway*.
- **macOS** blocks the first start. Allow it under *System Settings → Privacy & Security → Open Anyway*; before macOS 15, right-click the app and choose *Open*. If neither works, run `xattr -dr com.apple.quarantine /Applications/Odysync.app`.
- **Check the file first.** Every release is built by GitHub from the public source and carries a proof of that. With the [GitHub CLI](https://cli.github.com/):

  ```sh
  gh attestation verify <file> -R SenseiIssei/Odysync
  ```

- **Or do not install it.** You can [build it yourself](building.md), or wait for a signed version.

The plan for signing is in [docs/SIGNING.md](SIGNING.md).

The app installs the CLI next to itself; scheduled runs use it.
