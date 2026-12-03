#!/usr/bin/env bash
# PostToolUse hook: after Claude edits Rust code or Rust config, format and lint the crate.
# Exit 2 sends the output back to Claude so it fixes the problem before moving on.
set -uo pipefail

file=$(jq -r '.tool_response.filePath // .tool_input.file_path // empty')
case "$(basename "$file")" in
  *.rs | Cargo.toml | clippy.toml | rust-toolchain.toml | deny.toml) ;;
  *) exit 0 ;;
esac

root="${CLAUDE_PROJECT_DIR:-$(git -C "$(dirname "$file")" rev-parse --show-toplevel 2>/dev/null)}"
[[ -n "$root" && -f "$root/Cargo.toml" ]] || exit 0
cd "$root" || exit 0

cargo fmt --all >/dev/null 2>&1 || true

if ! out=$(cargo clippy --all-targets --quiet --color never -- -D warnings 2>&1); then
  printf 'cargo clippy failed after editing %s:\n%s\n' "$file" "$out" >&2
  exit 2
fi
if ! out=$(scripts/check-conventions.sh 2>&1); then
  printf 'scripts/check-conventions.sh failed after editing %s (see docs/rust-guidelines.md):\n%s\n' "$file" "$out" >&2
  exit 2
fi
exit 0
