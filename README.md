# RecallOS

[![Desktop CI](https://github.com/sanjay7978/RecallOS/actions/workflows/ci.yml/badge.svg)](https://github.com/sanjay7978/RecallOS/actions/workflows/ci.yml)

RecallOS is a local-first desktop project for recovering context from past research. Its planned **Resume Anything** workflow will help people revisit resources, decisions, and open questions with links to the underlying evidence.

## Current status

The Apple Silicon app can import a RecallOS history export, search and manage local visits, and recover sessions with your cited notes.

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

Open **Diagnostics** to check the SQLite FTS5 match and confirm that the restricted command was blocked.

## Try an import

In RecallOS, select **Choose history export…** and open the [synthetic example](contracts/fixtures/chrome-history-v1.json). The preview shows the source, allowed hosts, date range, coverage and visit counts. Cancel to discard it or confirm to save the reviewed batch. Reimporting the same file should report zero new visits.

Only use the [version 1 export format](contracts/chrome-history-v1.schema.json). RecallOS validates the file and requires source and host confirmation. The export remains a plaintext file outside the app. Use the synthetic example for development and testing.

## Build the Chrome exporter

Use Chrome 115 or later. For development, install the unpacked extension in a disposable regular profile with synthetic history.

```sh
pnpm --filter @recallos/extension build
```

Open **Extensions** → **Manage Extensions**, turn on **Developer mode**, and load `apps/extension/.output/chrome-mv3` using **Load unpacked**. Click the RecallOS toolbar entry, enter a time window and exact host names, and select **Prepare preview**. Chrome prompts for broad history access. The exporter keeps the preview in memory and releases that permission before review. Review the rows, download the JSON file to a local folder, and choose it in the desktop app. Close the exporter to discard an unfinished preview.

Page titles are optional and off by default. Chrome may return incomplete history, especially for a wide range. The exporter excludes synced and unknown visits and strips URL queries and fragments. Review the output before saving it.

Run the automated tests with a dedicated Playwright Chromium build.

```sh
pnpm --filter @recallos/extension test
pnpm --filter @recallos/extension exec playwright install chromium --no-shell
pnpm --filter @recallos/extension test:browser
```

The browser test loads the production build in a temporary profile. It uses synthetic history and simulated permission responses. To exercise Chrome's own prompt, first deny it in the disposable profile, then try again and grant it. Confirm that the preview is filtered and access is released. Close the exporter during another attempt and reopen it to confirm the preview was discarded.

## Search and manage visits

Search for `query planning` to find both visits in the example. Each keyword must appear in the title, host or path. Clear the keywords to browse newest first. An exact host filter excludes subdomains. The date filters include both selected days in your local time zone.

Open **Forget…** on a result to remove that visit, all visits to its host, or all visits from its Chrome source. Apply both dates to enable deletion by date range. **Clear library…** selects every visit. Review the count before confirming. Deletion applies across the selected scope, including visits outside the current results. Chrome history and export files are separate copies.

## Recover a session

Open **Sessions** to browse newest first, or select **View session** on a search hit. RecallOS groups visits from the same Chrome source until a gap of 30 minutes or more. The detail view shows the latest visit, unique resources, and the chronological visit timeline. Select **Show visits** on a resource to see its individual visits. **Open in browser** revalidates the stored address and hands it to your system browser.

## Resume Anything

Open a session and choose **Add cited note**. Record a decision, rejected alternative, open question, or next step. Use **Cite visit** in the timeline to attach at least one recorded visit before saving. Open a citation to return to its recorded visit. Citations stay attached to visits when session grouping changes.

Resume Anything shows the recorded visits and your own statements. The deletion preview tells you how many notes will be removed with the selected visits. A note is removed in full when any of its citations is deleted.

## Contributing

Read the [contribution guide](CONTRIBUTING.md) for the pull request workflow, [MVP acceptance](docs/MVP-ACCEPTANCE.md) for the browser-to-desktop test, and the [security policy](SECURITY.md) for private vulnerability reporting.

## Copyright

All rights reserved. The source is publicly viewable on GitHub. See [LICENSE](LICENSE).
