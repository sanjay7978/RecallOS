# RecallOS product scope

## The first useful outcome

Someone who stopped researching a technical choice last week can find the relevant session, reopen a useful resource and recover what they explicitly decided or still need to check. The first release targets one person using Chrome on an Apple Silicon Mac. Everything works offline after installation, except opening a chosen website.

**Resume Anything** should make the difference between observation and interpretation visible. A visit shows that a URL was recorded. It cannot establish whether someone read the page, agreed with it or made a decision. A title may have changed since the visit. Links may break. No page snapshots are stored.

## MVP workflow

1. **Choose what to import.** Start with an empty library. In a user-invoked Chrome extension, select a short date range and explicitly allowed public research hosts. Review sanitized records and save a local export. In RecallOS, preview counts, scope, exclusions and any gaps before committing. Cancel without changing the library.
2. **Find the work.** Search approved titles, hosts and safe paths, narrow by date or host, and browse a chronological session list. Show a useful empty state when there are no matches. Reimporting the same visits must preserve genuine revisits without multiplying results.
3. **Resume a session.** Show the time range, ordered visits, most recent resource and distinct links. Mark automatic grouping as an estimate. Let the user record a decision, rejected alternative, open question or next step against one or more visits. Each statement links to its evidence. Show missing context honestly. Open individual approved links only on request.
4. **Stay in control.** Show source, date coverage, retention and counts. Let the user forget a visit, host, date range, source or the entire library. Preview dependent notes that will be lost. Explain the boundary between app data, exports and Chrome history.

## Release exercise

Use a clean offline Mac and a synthetic Chrome profile. Research two options, revisit one, take a break, then return. Import twice, restart and find the earlier session with a remembered term. Attach a rejection and an open question, restart again, and follow each citation to its recorded visit. A second session without notes must display no invented decisions. Forget the cited host and verify the affected results and statements disappear after restart. Confirm no requests leave either component during capture, search or resume, apart from explicit browser navigation.

For a usability pilot, ask whether a person can identify the last useful page and the remaining question within one minute without help. This is a proposed success criterion. Measure it before claiming success.

## Beyond the MVP

| Capability | Condition for taking it on |
| --- | --- |
| Bookmarks, selected documents and cross-AI imports | Add one format at a time with source-specific consent, parser limits, provenance and erasure tests. |
| Projects, richer time machine, forgotten resources and Personal Internet Wrapped | Validate recurring use first. Start from explicit membership and local activity counts. |
| Hybrid semantic search and proactive suggestions | Show measurable retrieval gains over FTS and acceptable memory, battery and deletion behavior. Keep suggestions opt-in. |
| Knowledge graph and visual search | Demonstrate value beyond the timeline. Images require separate permission, storage limits and redaction review. |
| Continuous capture, MCP and optional cloud AI | Each needs separate authorization and a threat review. Begin with narrowly scoped, read-only access and explicit disclosure of any data leaving the app. |

The MVP excludes accounts, sync, autonomous conclusions, background monitoring and automatic tab restoration. Its test is whether people can recover work from a small, trustworthy record.
