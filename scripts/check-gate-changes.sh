#!/usr/bin/env bash
# CI: fail if a PR changes the quality gate without the `gate-change` label.
# Usage: check-gate-changes.sh <base-ref>   (env PR_LABELS: JSON array of label names)
# Cargo.toml only counts when its [lints] tables change, so dependency bumps pass freely.
set -euo pipefail
cd "$(dirname "$0")/.."
base=$1

lints() { sed -n '/^\[lints/,/^\[[^l]/p' | grep -vE '^\[[^l]|^[[:space:]]*$' || true; }

gate=(); while IFS= read -r g; do gate+=("$g"); done < <(grep -vE '^[[:space:]]*(#|$)' scripts/check-gate-paths.txt)
hits=()
while IFS= read -r f; do
  for g in "${gate[@]}"; do
    if [[ $f == "$g" || ( $g == */ && $f == "$g"* ) ]]; then
      if [[ $f == Cargo.toml ]] && \
         diff -q <(git show "$base:Cargo.toml" 2>/dev/null | lints) <(git show "HEAD:Cargo.toml" | lints) >/dev/null; then
        continue
      fi
      hits+=("$f"); break
    fi
  done
done < <(git diff --name-only "$base"...HEAD)

if (( ${#hits[@]:-0} == 0 )); then echo "No quality-gate files changed."; exit 0; fi

printf 'Quality-gate files changed:\n'; printf '  %s\n' "${hits[@]}"
if jq -e 'index("gate-change")' <<<"${PR_LABELS:-[]}" >/dev/null; then
  echo "PR has the gate-change label: allowed."
else
  echo "::error::This PR changes the quality gate. Review those diffs, then add the 'gate-change' label to proceed."
  exit 1
fi
