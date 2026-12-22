# Contributing to RecallOS

Use the setup and verification commands in the [README](README.md). Use the assigned milestone's acceptance checks to define the pull request scope.

## GitHub checks

Pull requests run the frontend type-check, production asset build, and Rust tests on Linux. Pushes to `main` and manual **Desktop CI** runs also test and compile the macOS desktop executable.

## Milestone pull requests

1. Start from current `main` on a branch named `milestone/mNN-short-name`.
2. Keep the pull request to one milestone. Make two or three meaningful commits. A typical split is implementation and tests with verification notes. Use a third commit when documentation or a related fix is independently reviewable.
3. Run the milestone's targeted checks. Record actual results and remaining gaps in the PR.
4. Open one PR against `main` and use the milestone ID in its title. Use a merge commit when merging so the individual commits stay visible.

Use only synthetic fixtures. Public issues and pull requests must exclude personal browsing activity, credentials, and private conversation exports.
