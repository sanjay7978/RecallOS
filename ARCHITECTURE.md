# RecallOS architecture

Phase 0 design for a local desktop application. No runtime components exist yet. See [decisions](DECISIONS.md) for rationale and [roadmap](ROADMAP.md) for proof gates.

## Boundaries

| Component | Owns | Limits |
| --- | --- | --- |
| `apps/desktop` React, TypeScript, Vite | Library, search, session view, consent and deletion UI | Bundled code only. Render imported text literally. Keep results in memory. No database, filesystem or arbitrary shell access. |
| `apps/desktop/src-tauri` Rust | Native file picker, validation, commands, SQLite, session grouping, evidence and deletion | One application crate with small modules. Validate every IPC argument. No HTTP server, plugins for arbitrary SQL or remote webviews. |
| `apps/extension` WXT, Manifest V3 | Explicit, bounded Chrome history export | No content scripts, scraping, persistent activity queue, native host or listening port. Add this workspace only when needed. |
| Versioned file contract | One JSON schema and shared synthetic valid/invalid examples | Treat files as untrusted. A format tag is no proof of origin. No shared runtime service. |

Expose narrow operations such as preview import, confirm preview, search, load session, save cited note, preview deletion and confirm deletion. Bind preview handles to the current window, reviewed in-memory data and library revision. Expire on cancel, timeout, restart or mutation. Use native selection and bounded reads, never renderer-supplied paths. Return typed errors and counts without offending content. Validate the destination from a stored visit ID before opening it in the system browser.

Restrict Tauri capabilities to the local main window, explicitly scope custom commands and use a restrictive content security policy allowing only bundled assets and required IPC. Test a denied operation. [Tauri documents that registered commands are broadly available by default](https://v2.tauri.app/security/capabilities/).

## History boundary

1. Start with Chrome 115+ as the API floor. Set [incognito to `not_allowed`](https://developer.chrome.com/docs/extensions/reference/manifest/incognito), refuse private or unknown caller contexts and request optional `history` permission only from the export action. Explain that Chrome grants broad history access, even for a narrow selection. Handle denial, revocation and cleanup. Release permission after use and check for interrupted exports on next launch.
2. Require an explicit time window and exact allowed public hosts. Use [history.search and getVisits](https://developer.chrome.com/docs/extensions/reference/api/history) with explicit bounds and result limits. Search yields URL candidates. Fetch individual visits for eligible URLs, require `isLocal === true`, a visit ID and a valid timestamp within the half-open interval. Locality excludes synced entries and does not identify private mode. Reject unknown scope. Do not infer visits from totals or last-visit times.
3. Limit the first version to seven days, 5,000 exported visits and 5 MiB per file. Bound candidate queries, concurrent lookups and elapsed time. A capped or interrupted query can miss work. Flag incomplete coverage, ask for a narrower range and never claim exhaustive history. Recheck Chrome behavior in a disposable profile.
4. Filter immediately in memory. Reject non-HTTPS, userinfo, nonstandard ports, local addresses, sensitive hosts or routes, suspicious encodings and token-like paths. Drop queries and fragments. Retain only approved public path patterns, skipping ambiguous links. Titles are optional, screened and explicitly reviewed. Never read page bodies, forms, cookies or credentials. Chrome may return raw URLs and titles during filtering. Do not log, cache or transmit them. Redaction cannot guarantee that free text is safe.
5. Export only reviewed records. Use a random per-profile source namespace stored locally by the extension, never a profile name or device identifier. Envelope v1 contains format version, source namespace, UTC bounds, coverage status and visits with opaque visit key, UTC epoch milliseconds, safe URL and optional approved title. No raw fallback fields. Warn that the file is plaintext and remains under user control. Recommend a local, unsynced destination and removal after import.
6. Rust independently checks schema, lengths, bounds, allowlist and privacy rules. Reject unknown fields, malformed files and conflicting identities before writing. Require the user to confirm the source and permitted hosts. Only accept the dedicated exporter format. A forged file can misrepresent consent or origin. Do not accept arbitrary browser databases or general history dumps.

## SQLite model

Keep one database in the per-user application data directory. Use a bundled, pinned SQLite build with FTS5, foreign keys enabled on every connection, versioned transactional migrations and a serialized database worker off the UI thread. Start with a single connection. Bound batches and result pages before adding concurrency.

| Relation | Key fields and invariants |
| --- | --- |
| `sources` | Integer ID, unique (kind, namespace), created time. Represents one export lineage. |
| `imports` | ID, source FK, interval, import time, format version, partial flag. Keep only batches that contributed visits. |
| `visits` | Integer ID, source FK, first import FK, visit key, visited time, safe URL, normalized host and path, optional title. Unique (source ID, visit key). Enforce matching source with a composite import FK. Deleted visit IDs are never reassigned to a new visit. |
| `visit_fts` | FTS5 rowid equals visit ID. Approved title, host and path only. Maintain with insert/delete triggers in the same transaction. Immutable visits. Rebuild from visits. |
| `notes` | ID, kind (decision, rejection, question, next step), user text, created and edited times. No machine-authored claims. |
| `note_evidence` | Composite key (note ID, visit ID), indexed reverse lookup. Require at least one surviving citation at creation and edit. |

Store times as UTC milliseconds and render in the selected local zone. Index visits by (source ID, time, ID), (host, time) and (time, ID). A visit is the evidence unit. Keep repeated visits even when stripped URLs coincide. No independent page, project, chunk or graph tables yet.

The schema opener uses SQLite's `user_version` and applies pending migrations in one transaction. It rejects unversioned databases containing an existing schema. FTS5 reads approved title, host and path from `visits` as its external content. The index can be rebuilt from those rows.

**Import.** Within one transaction insert new visits, skip matching keys with the same time and safe URL, preserve original titles and abort on conflicting time or URL. Roll back on cancellation or failure. Remove empty batches. An extension reinstall can reset the namespace. Warn about potential overlap when introducing another source. Do not merge by URL alone.

**Search.** Normalize and quote bounded literal terms for FTS5, bind SQL parameters and apply host and time filters. Use BM25 with stable time and ID tie-breaks. Empty queries browse by time. Handle punctuation and zero-token input explicitly. Page results. No network enrichment.

**Sessions.** Order each source by (time, ID). Start a new group at a gap of at least 30 minutes. Compute on demand across the source, locating boundaries beyond the search page. Return distinct safe links with links back to every visit. Use a visit ID as the navigation anchor. Recompute after late imports and deletion. No durable session IDs. Multitasking can merge topics and reading breaks can split them. Show a note when one of its citations is in the group and identify any citations outside it.

## Privacy and recovery

- Default to manual import and retention until deletion, disclosed before commit. No analytics, remote resources, search history, raw payloads in logs, persistent UI caches or automatic outbound requests. The extension and desktop must both enforce policy.
- Preview deletion counts. In one transaction delete entire notes touching any selected visit, their evidence links, selected visits, empty imports and unused sources. Use cascading link cleanup and protect surviving references. Invalidate previews, result lists and derived groups. Verify FTS parity after restart. Reset clears the whole library. Previously exported files can reintroduce deleted data on explicit import. There is no automatic replay.
- Restrict directory and file permissions to the user, including journals. The initial database and exports are plaintext. Local storage offers no defense against a compromised account, other privileged software or copies in backups. Logical deletion does not guarantee forensic erasure of [SQLite shadow tables](https://www.sqlite.org/pragma.html#pragma_secure_delete), journals or SSD blocks. Review encryption, key recovery, backup exclusions and retention before public distribution.
- Treat all imported strings as hostile. A stored URL can redirect or change after review. Show the destination and require a click. Never embed a remote page. On schema incompatibility or corruption stop writes and present a recovery error. Never silently recreate a populated library.
