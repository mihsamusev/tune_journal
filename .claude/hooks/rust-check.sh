#!/usr/bin/env bash
# PostToolUse hook: after Claude edits a .rs file, format the crate and run clippy.
# Exit 2 sends clippy's output back to Claude so it fixes the warnings.
set -uo pipefail

file=$(jq -r '.tool_response.filePath // .tool_input.file_path // empty')
[[ "$file" == *.rs ]] || exit 0

root="${CLAUDE_PROJECT_DIR:-$(git -C "$(dirname "$file")" rev-parse --show-toplevel 2>/dev/null)}"
[[ -n "$root" && -f "$root/Cargo.toml" ]] || exit 0
cd "$root" || exit 0

cargo fmt --all 2>&1 >/dev/null || true

if ! out=$(cargo clippy --all-targets --quiet --color never -- -D warnings 2>&1); then
  echo "cargo clippy failed after editing $file:" >&2
  echo "$out" >&2
  exit 2
fi
exit 0
