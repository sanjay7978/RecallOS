# Delivery and verification

Each row is one independently reviewable milestone. Work in order. Use synthetic input throughout development. An accepted design is not a passed test.

| ID | Deliverable | Exit checks |
| --- | --- | --- |
| M0 | Phase 0 assessment and working agreements | Seven linked documents, environment evidence, explicit limits and first build plan. |
| M1 | Reproducible desktop shell and storage probe | From a clean workspace install pinned dependencies, type-check the UI, build and launch an arm64 Tauri window offline. A narrow Rust command reports success from an in-memory bundled FTS5 insert and match. Test the failure path and verify a forbidden IPC operation is denied. No user library. |
| M2 | SQLite schema for sources, imports, visits and FTS | Temporary file migrates from empty, reopens and rejects newer schemas. Verify foreign keys, deduplication, true revisits, rollback, index rebuild and deletion. |
| M3 | Import contract and native preview | Versioned synthetic fixtures exercise valid, conflicting, oversized, truncated and untrusted inputs. Confirm only reviewed records persist. Cancel, stale preview, crash and reimport leave correct counts. |
| M4 | Search and minimal library controls | Match title, host and safe path. Test Unicode, punctuation, filters, stable paging and empty results. Preview and execute deletion at every scope. Reopen and verify no stale hits. |
| M5 | Session timeline and resource recovery | Test gaps just below, at and above 30 minutes, equal timestamps, multiple sources, DST, out-of-order imports and page boundaries. Reconstruct full groups from hits. Open only validated links on explicit action. |
| M6 | Cited notes and Resume Anything | Save and reopen all four note kinds. Reject missing citations. Verify regrouping and multi-citation deletion. Complete the [resume exercise](PRODUCT.md) with fixtures and no invented claims. |
| M7 | User-invoked Chrome exporter | Load unpacked in a disposable Chrome profile. Inspect the built manifest. Test permission denial and release, private-mode exclusion, synced/unknown visits, limits, redaction, duplicates and export compatibility. Verify an interrupted export leaves no stored activity. |
| M8 | Local MVP acceptance | Repeat the exercise end to end on the M3 using a synthetic export and release build. Record timings, memory, network observations, deletion results and remaining privacy limits. Resolve serious failures before a pilot. |

## Testing strategy

- **At each change** run affected Rust unit or integration tests and relevant frontend type and component checks. Use Cargo tests, TypeScript and a small Vitest suite as needed. Add a regression fixture for each bug. Keep exact working commands in the handoff once established.
- **At boundaries** share synthetic contract examples across Rust and TypeScript. Include secret-shaped dummy strings, malicious HTML and URLs, unknown fields and invalid dates. Assert excluded fields never reach stored rows, search, logs or exports. Inspect only test-owned artifacts.
- **Before milestone sign-off** run the exit checks and relevant earlier regressions. Use temporary directories, controlled time and offline release builds. Test cancellation, disk errors and process restart around writes. Separate UI tests from real native webview smoke checks. Record any manual steps and untested cases.
- **Performance targets** on the M3 in release mode with 50,000 synthetic visits across ten imports. Measure first query separately, then p95 over 100 mixed warm searches to first 50 rendered results (goal under 200 ms). Measure first session page (under 500 ms) and 5,000-visit commit (under 5 s). Record peak process memory and UI responsiveness. These are provisional budgets. Profile misses before adding infrastructure.
- **Privacy gate** inspect outbound requests and on-disk test data through import, search, deletion and restart. Offline success alone cannot establish absence of attempted connections. Block a pilot if private contexts, unexpected transfers, unsupported claims or stale searchable evidence remain.

After M8 prioritize from pilot evidence. Public distribution requires signing and notarization, tested recovery and upgrade paths, an explicit retention and encryption decision, and review of extension permissions and disclosures.
