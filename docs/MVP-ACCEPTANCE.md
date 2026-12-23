# RecallOS MVP acceptance

## Repeat the connected test

From the repository root with the pinned tools installed, build the frontend assets and the production Chrome extension.

```sh
pnpm install --frozen-lockfile
pnpm --filter @recallos/desktop build
pnpm --filter @recallos/extension build
pnpm --filter @recallos/extension exec playwright install chromium --no-shell
./scripts/test-mvp-acceptance.sh
```

The test loads the unpacked extension in a disposable Chromium profile, reviews a synthetic history export, and hands the exact downloaded bytes to the Rust acceptance test. The Rust test imports the download twice, reopens its temporary library, searches for an earlier session, and saves a rejection and an open question. It reopens the library again, resolves each citation to its original visit, checks that the later session stays free of notes, and verifies that host deletion removes both visits and dependent notes while preserving other hosts. Ubuntu CI runs the same script.

## Run the synthetic benchmark

```sh
cargo test --locked --release --lib --manifest-path apps/desktop/src-tauri/Cargo.toml \
  synthetic_library_performance -- --ignored --nocapture
```

The benchmark writes 50,000 synthetic visits in ten 5,000-visit imports. It measures commit latency, the first search after reopening SQLite, warm p95 over 100 mixed searches, and the first session list and detail pages. Search returns 25 backend rows per page. OS file caches can stay warm. These timings exclude frontend rendering and are observations rather than CI thresholds.

## Local results

Measured against release code on an Apple M3 with 16 GiB of RAM and macOS 27.2.1.

| Check | Observation |
| --- | ---: |
| Preview and commit of the four downloaded visits | 6.64 ms |
| First search after reopening the four-visit library | 0.64 ms |
| First session page in the four-visit library | 0.31 ms |
| Cited-note retrieval after reopening | 0.54 ms |
| Host deletion and verification after reopening | 1.65 ms |
| 5,000-visit commits in the instrumented benchmark | 260–457 ms |
| First backend search on the reopened 50,000-visit library | 21.0 ms |
| Warm search p95 over 100 mixed queries | 16.1 ms |
| First session list and detail pages | 96.9 ms and 85.1 ms |
| Peak resident memory of the benchmark process | 20.2 MiB |
| Resident memory of the isolated app process at three seconds | 57.5 MiB |

A separate benchmark run recorded a 6.65-second first commit, above the provisional five-second target. That outlier did not recur in the other local runs. Measure it again under representative conditions before pilot sign-off.

## Privacy checks and release limits

- Chromium's page-level observer intercepted zero HTTP(S) requests during the smoke test. The browser used simulated Chrome history and permission responses. The extension manifest and its real storage and incognito settings were checked in the disposable browser.
- An ad-hoc signed arm64 bundle with a separate identifier and a temporary app-data path started under a macOS profile that denied outbound IP connections. A loopback probe confirmed the restriction. One socket sample of the app process listed no IP sockets, and startup created no library database. This was a launch check. Browser and WebKit helper traffic and the full desktop interaction sequence were outside its coverage.
- Before a pilot, run the exercise in the native desktop UI with a disposable Chrome profile. Exercise the genuine optional history prompt, import the download, restart twice, revisit citations, and repeat host deletion while observing browser, desktop and WebKit traffic. Measure rendered search latency and UI responsiveness on the M3. This acceptance record does not establish those as passed.
- Export files and SQLite data are plaintext. Logical deletion does not erase old exports, backups, or possible storage remnants. A local app cannot attest that an import file came from the claimed browser profile. URL filtering and title screening reduce exposure. Review remains necessary before export and import.
