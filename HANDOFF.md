# Next session

**M1 is complete. Start M2 when assigned.** Implement and test the local SQLite schema for sources, imports, visits and FTS5.

Read [working rules](AGENTS.md), [verified tooling and commands](PROGRESS.md), the M2 row in [roadmap](ROADMAP.md), D03 in [decisions](DECISIONS.md) and the SQLite model in [architecture](ARCHITECTURE.md). Start from `apps/desktop/src-tauri/src/storage.rs`.

1. Use Node and Rust versions pinned in `.nvmrc` and `rust-toolchain.toml`. The M1 Rust installation used a temporary tool directory. Keep the existing in-memory probe and IPC behavior.
2. Add transactional schema migrations for the M2 tables and FTS5 triggers. Verify foreign keys on connection open and reject databases created by an unsupported newer schema.
3. Use synthetic fixtures and test-owned temporary files. Verify migration from empty, reopen, deduplication with genuine revisits, rollback, FTS rebuild and deletion. Run the Rust regression tests and update progress and handoff with the results.

Keep M2 within the storage layer. The importer, search UI, notes and extension have separate milestones.
