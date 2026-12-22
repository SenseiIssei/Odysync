# Working on the catalog

What ships is `src/direct/catalog.json`. Everything in this folder is for the
people who maintain it and never reaches the app.

| File | What |
|---|---|
| `drafts.json` | Proposed entries whose signer nobody has read yet (`UNPROVEN`). |
| `evidence/<id>.json` | What CI read from an entry's real installers. |
| `winget-ids.json` | Catalog id to winget id, for a second opinion on version and hash. `null`: winget does not have it. |

## Adding an app

1. `cargo run -p odysync-backends --example catalog_tool -- draft <winget-id>`
   proposes an entry. It downloads no installer. With `<winget-id>@<version>`
   it does not need GitHub's API either. Look at every note it prints, then put
   the entry into `drafts.json` and its winget id into `winget-ids.json`.
2. CI runs `catalog_tool prove --drafts`. It downloads each installer, compares
   its hash, reads its signature, kind, version and name, and deletes it again.
   Nothing is run. An unsigned installer ends here.
3. A person checks that the signer is the publisher, moves
   `<id>.entry.json` from the CI artifact into `catalog.json`, puts
   `<id>.json` into `evidence/`, and takes the draft out.
4. `cargo test -p odysync-backends --lib catalog` refuses an entry without
   evidence, or with evidence that says something else.

An installer that needs a different switch for one user and for everybody gets
`scope_args`. An empty `hash_confirmed_by` means that nobody publishes a hash
and the signature is the only proof.

`catalog_tool check` resolves every entry and says where winget is ahead.
With `--drafts` it does the same for the drafts.
`catalog_tool inspect <file>` reads a file that is already on the machine.
