# RecallOS

[![Desktop CI](https://github.com/sanjay7978/RecallOS/actions/workflows/ci.yml/badge.svg)](https://github.com/sanjay7978/RecallOS/actions/workflows/ci.yml)

RecallOS is a local-first desktop project for recovering context from past research. Its planned **Resume Anything** workflow will help people revisit resources, decisions, and open questions with links to the underlying evidence.

## Current status

The Apple Silicon app runs an in-memory SQLite FTS5 check and confirms that its webview blocks a restricted command. The storage layer has a tested schema for sources, imports, visits and FTS5. The app will start using that schema when the import workflow is implemented.

## Build locally

Use an Apple Silicon Mac with Xcode Command Line Tools, Node.js 24.24.0, and Rust installed through rustup. The repository pins Rust in [rust-toolchain.toml](rust-toolchain.toml) and pnpm in [package.json](package.json).

```sh
rustup show
npm install --global pnpm@11.25.0
pnpm install --frozen-lockfile
pnpm --filter @recallos/desktop typecheck
pnpm --filter @recallos/desktop build
cargo test --locked --release --manifest-path apps/desktop/src-tauri/Cargo.toml
pnpm --filter @recallos/desktop tauri build -- --locked
```

The bundle is built at `apps/desktop/src-tauri/target/release/bundle/macos/RecallOS.app`. Sign the local test bundle ad hoc before opening it.

```sh
codesign --force --sign - apps/desktop/src-tauri/target/release/bundle/macos/RecallOS.app
open apps/desktop/src-tauri/target/release/bundle/macos/RecallOS.app
```

Expect a SQLite FTS5 match and confirmation that the restricted command was blocked.

## Contributing

Read the [contribution guide](CONTRIBUTING.md) for the pull request workflow and the [security policy](SECURITY.md) for private vulnerability reporting.

## Copyright

All rights reserved. The source is publicly viewable on GitHub. See [LICENSE](LICENSE).
