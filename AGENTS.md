# Working on RecallOS

## Start small

- Read `HANDOFF.md` for the current task and `PROGRESS.md` for verified state. Read only the relevant milestone in `ROADMAP.md` and the sections of `PRODUCT.md`, `ARCHITECTURE.md` or `DECISIONS.md` that govern the change.
- Work on one assigned milestone at a time. If the user requests a narrower task, stay inside it. Stop at its acceptance criteria.
- Inspect specific paths, symbols and short line ranges. Avoid repository-wide scans, lockfile dumps, large logs and unrelated refactoring. Do not spawn subagents unless the user requests it.
- Maintain accepted architectural decisions. Explain a proposed change, its privacy impact and trade-offs before superseding a decision. Keep boundaries small and dependencies justified.
- For each implementation milestone, use the [milestone skill](.agents/skills/recallos-milestone/SKILL.md). Open one PR against `main` with two or three meaningful commits.

## Protect the user

- Never collect sensitive credentials or private browsing data. Never inspect personal browser profiles, history, cookies, passwords, real conversation exports or keychains to develop or test. Use synthetic fixtures and isolated disposable browser profiles only.
- Product imports require explicit authorization and positive scope checks. Fail closed on unknown provenance. Exclude private contexts and sensitive fields before persistence, including logs, indexes and temporary artifacts.
- Keep personal content local. No telemetry, external AI calls, remote assets or automatic URL fetching. Never paste private content into tickets, commits, prompts or these files.

## Finish with evidence

- Run targeted tests after changes. Use the narrowest relevant checks in `ROADMAP.md`. Verify migrations, deletion and denial paths whenever affected. For documentation, check references and consistency. Never invent commands, functionality, results or verification.
- After each milestone update `PROGRESS.md` with evidence, limitations and blockers. Replace stale guidance in `HANDOFF.md` with the next small task, prerequisites and acceptance checks. Update a design document only when its contract changes.
- Keep responses concise. Report what changed, what passed, what remains unverified and the next step. Never mark a milestone complete on the strength of a plan alone.
