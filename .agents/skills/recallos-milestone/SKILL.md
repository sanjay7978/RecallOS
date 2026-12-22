---
name: recallos-milestone
description: Deliver one assigned RecallOS roadmap milestone on a branch with two or three meaningful commits and a pull request against main.
---

# Deliver a RecallOS milestone

Read `AGENTS.md`, `PROGRESS.md`, `HANDOFF.md`, and the assigned row in `ROADMAP.md`. Use its acceptance checks as the scope. Preserve unrelated work in the checkout.

1. Branch from current `main` using the naming convention in `CONTRIBUTING.md`. Keep separate milestone PRs even when the next task is closely related.
2. Group changes into two or three reviewable commits. Include targeted tests and milestone documentation in the groups that make sense. Avoid empty commits or unrelated edits.
3. Run the relevant checks, fix regressions, and update `PROGRESS.md` and `HANDOFF.md` with verified results. If a check is blocked, record the reason and leave the milestone status accurate.
4. Push the milestone branch and open a PR against `main` using the repository template. Report the PR link and check results. Preserve the individual commits when merging.
