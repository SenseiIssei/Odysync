# Build it yourself

[Back to the README](../README.md)

Requirements: Rust 1.92+, Node.js 22+, and on Linux the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).

```sh
cargo build --release -p odysync-cli          # the CLI, in target/release/
cd apps/gui && npm ci && npx tauri dev        # the app, with hot reload
npm run dev                                   # the UI alone in a browser, on demo data
```

Tests and lints, as CI runs them:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --lib --bins
cd apps/gui && npx tsc -b && npx oxlint && npm test
```

CI runs all of this on Windows, macOS and Linux, builds and starts the CLI and the packaged app on all three, and adds `cargo audit`, `cargo deny`, `npm audit` and a CycloneDX SBOM. Once a week it resolves every catalog entry against its publisher and builds with the oldest supported Rust.

## How the code is split

```mermaid
flowchart TB
    cli[odysync-cli] --> backends[odysync-backends]
    gui[apps/gui] --> backends
    backends --> verify[odysync-verify]
    backends --> core[odysync-core]
    verify --> core
    cli --> core
    gui --> core
```

| Crate | What it does |
|---|---|
| `odysync-core` | Domain model, version rules, safety policy, planner, runner |
| `odysync-verify` | SHA-256 and platform code-signature checks (Authenticode, `codesign`) |
| `odysync-backends` | Every update source, cleanup, drivers, runtimes, startup, system info |
| `odysync-cli` | The `odysync` command |
| `apps/gui` | The desktop app: Tauri 2, React 19, TypeScript 7, Tailwind 4 |

Every safety decision lives in `odysync-core`, which is unit-tested on all three systems and knows no package manager. The CLI and the app are thin shells over the same engine and cannot disagree about what is safe. Adding an update source means implementing one five-method trait. See [ARCHITECTURE.md](../ARCHITECTURE.md).

## Code signing policy

Releases are not signed yet. Who may approve a signature, what is signed and how releases are built is written down in the [code signing policy](CODE_SIGNING_POLICY.md). Odysync has no telemetry; what it asks whom, and how to turn that off, is in the [privacy policy](PRIVACY.md).
