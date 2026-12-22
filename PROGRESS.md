# RecallOS progress

**2026-12-22 · M0–M2 complete on the M2 branch · M3 pending.**

## M2 SQLite schema

- Added version 1 for sources, imports, immutable visits and FTS5. The storage opener enables foreign keys, applies pending migrations atomically and rejects unsupported versions and unversioned nonempty databases. The existing desktop diagnostic still uses an in-memory database.
- Added seven tests using temporary files and synthetic visits. They cover migration and reopen, schema rejection, foreign keys across sources and imports, immutable visits, deduplication and revisits, rollback, FTS rebuild, and deletion across reopen.
- `cargo test --offline --locked --release --manifest-path apps/desktop/src-tauri/Cargo.toml` passed all nine tests, including the two M1 regressions. `cargo fmt --manifest-path apps/desktop/src-tauri/Cargo.toml -- --check` and `git diff --check` passed.
- `cargo build --offline --locked --release --features tauri/custom-protocol --manifest-path apps/desktop/src-tauri/Cargo.toml` built an arm64 desktop executable.
- Library creation at the application level, import validation, preview, and the search UI await their assigned milestones.

## M1 desktop foundation

- Added a pnpm workspace with one React, TypeScript and Vite package and a single Tauri 2 Rust crate. The window loads bundled assets and permits only the in-memory FTS5 command. A harmless restricted IPC call checks the allowlist. The app creates no user library.
- Verified Node 24.24.0, pnpm 11.25.0, Rust 1.100.1 and the macOS 26.5 SDK on Apple M3. Both dependency lockfiles are present. The Rust toolchain was installed in a temporary directory without changing the login shell. Its stable toolchain reported exactly the version in `rust-toolchain.toml`.
- From a temporary clean workspace and empty pnpm store, `pnpm install --frozen-lockfile`, `pnpm --filter @recallos/desktop typecheck` and `pnpm --filter @recallos/desktop build` passed. Used `npm exec --yes --package=pnpm@11.25.0 -- pnpm` to bootstrap pnpm independently of the Codex fallback.
- `cargo test --offline --locked --release --manifest-path apps/desktop/src-tauri/Cargo.toml` passed both tests. They exercise a successful synthetic FTS5 match and the fixed error returned when SQLite refuses writes.
- `pnpm --filter @recallos/desktop tauri build -- --offline --locked` produced an arm64 `RecallOS.app` under `apps/desktop/src-tauri/target/release/bundle/macos/`. Tauri's file watcher needed execution outside the command sandbox. The generated app was ad-hoc signed for local launch with `codesign --force --sign -` and passed `codesign --verify`.
- Launched the signed bundle executable under `sandbox-exec -p '(version 1) (allow default) (deny network-outbound (remote ip))'`. A loopback probe verified connection denial under that profile. The native window showed a match from bundled SQLite 3.55.0 and confirmed that Tauri blocked the restricted command. This was a launch smoke test. Distribution signing, notarization and performance are pending their release milestones.

## M0 environment snapshot

| Check | Result |
| --- | --- |
| Workspace | Empty at inspection. Git 2.50.1 available. No enclosing Git repository. |
| Host | macOS 27.2.1, arm64, Apple M3, 16 GiB RAM. Exact chassis unverified. |
| Native tools | Xcode Command Line Tools selected, macOS SDK 26.5, Apple Clang 21.0.0. [Tauri desktop prerequisites](https://v2.tauri.app/start/prerequisites/) allow Command Line Tools for macOS desktop. Build compatibility still needs testing. |
| Rust | rustup, rustc and cargo unavailable on PATH and absent as executables in the usual user Cargo bin directory. |
| JavaScript | Active Node 25.2.1, npm 11.21.0. Node 24.24.0 also installed under nvm. [Node release status](https://nodejs.org/en/about/previous-releases) supports choosing 24 LTS over EOL 25. |
| Package manager | pnpm 11.25.0 from a Codex fallback path returned its version with both Node versions. A reproducible project install remains unverified. |
| SQLite | System CLI 3.54.0 reported FTS5 enabled. This says nothing about the future Rust-linked build. |

## M0 evidence and limits

- In-memory system SQLite created an [FTS5](https://www.sqlite.org/fts5.html) table and matched one synthetic record. A second probe used insert/delete triggers and a unique source plus visit key. Two revisits and one duplicate produced two hits. Deletion yielded zero, rollback restored two, and committed deletion left zero.
- Reviewed official platform references linked in [architecture](ARCHITECTURE.md) and [decisions](DECISIONS.md). Chrome export completeness, permission cleanup and sanitization await the exporter milestone.
- Documentation checks passed for the seven expected files, 14 local links, HTTPS URL syntax and consistent milestone and decision IDs.
- The [roadmap](ROADMAP.md) tracks remaining work.
