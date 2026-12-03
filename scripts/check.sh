#!/usr/bin/env bash
# The full quality gate. Run by the git pre-commit hook and by CI.
# CI sets REQUIRE_ALL=1 so missing optional tools fail instead of being skipped.
set -euo pipefail
cd "$(dirname "$0")/.."

step() { printf '\n== %s\n' "$*"; }

# Lints must come from Cargo.toml/clippy.toml only: rustflags in a cargo config or the
# environment could silently turn them off (e.g. -Aclippy::unwrap_used).
step "no rustflags overrides"
if grep -qs rustflags .cargo/config .cargo/config.toml || [[ -n "${RUSTFLAGS:-}${CARGO_ENCODED_RUSTFLAGS:-}" ]]; then
  echo "rustflags are set in .cargo/config* or the environment; lint settings belong in Cargo.toml [lints]" >&2
  exit 1
fi

step "fmt";          cargo fmt --all --check
step "clippy";       cargo clippy --all-targets --locked --quiet -- -D warnings
step "test";         cargo test --all-targets --locked --quiet
step "doctest";      cargo test --doc --locked --quiet
step "doc";          RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked --quiet
step "conventions";  scripts/check-conventions.sh

for tool in deny machete; do
  if cargo "$tool" --version >/dev/null 2>&1; then
    step "cargo $tool"
    if [[ $tool == deny ]]; then cargo deny --log-level error check; else cargo machete; fi
  elif [[ "${REQUIRE_ALL:-0}" == 1 ]]; then
    echo "cargo-$tool is required but not installed" >&2; exit 1
  else
    echo "(skipping cargo $tool: not installed; CI runs it)"
  fi
done

printf '\nAll checks passed.\n'
