# Next session

**M2 implementation and local checks are complete. Start M3 when assigned and after M2 merges.** M3 covers the versioned import contract and native preview.

Read [working rules](AGENTS.md), [verified checks](PROGRESS.md), the M3 row in [roadmap](ROADMAP.md), and the history boundary and import sections in [architecture](ARCHITECTURE.md).

1. Use only versioned, synthetic export fixtures. Establish the schema and limits before wiring the native file picker and review flow.
2. Use `storage::open_library` with a backend-owned path in the user-private application data directory. Use a single transaction for confirmed imports. Store the normalized path separately from the safe URL for FTS5.
3. Validate bounds, consent and exclusions before writing. Test cancel, stale preview, crash, conflicts and reimport using the [M3 acceptance checks](ROADMAP.md). Keep the M2 migration and FTS regression tests passing.

The search UI, notes and extension have separate milestones.
