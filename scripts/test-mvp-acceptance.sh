#!/bin/sh
set -eu

cd "$(dirname "$0")/.."
recallos_fixture_dir=$(mktemp -d "${TMPDIR:-/tmp}/recallos-mvp.XXXXXX")
export RECALLOS_ACCEPTANCE_EXPORT="$recallos_fixture_dir/history.json"

cleanup() {
  rm -f "$RECALLOS_ACCEPTANCE_EXPORT"
  rmdir "$recallos_fixture_dir"
}
trap cleanup EXIT

pnpm --filter @recallos/extension test:browser
test -s "$RECALLOS_ACCEPTANCE_EXPORT"
cargo test --locked --release --manifest-path apps/desktop/src-tauri/Cargo.toml \
  browser_download_acceptance -- --ignored --nocapture
