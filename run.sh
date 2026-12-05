#!/usr/bin/env bash
# Runs tune_journal from source (the released app installs with scripts/install.sh).
#
#   ./run.sh                    your vault, config in ~/Library/Application Support/tune_journal/
#   ./run.sh --config <path>    another config; its journal.json sits next to it (e.g. a trial copy)
#
# Builds in release mode so the window is responsive; the first build takes a few minutes.
set -euo pipefail
cd "$(dirname "$0")"
exec cargo run --release --quiet -- "$@"
