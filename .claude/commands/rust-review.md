---
description: Review Rust changes against docs/rust-guidelines.md in an isolated rust-reviewer agent (bugs, practice violations, redundant tests, with fixes)
argument-hint: "[target: empty = uncommitted changes | main..HEAD | branch | paths]"
---

1. Launch the `rust-reviewer` agent (Agent tool, subagent_type `rust-reviewer`) in the **review** phase.
   Target: $ARGUMENTS (empty means uncommitted changes: `git diff HEAD` plus untracked files).
2. Relay its findings to the user, keeping labels, locations and fixes.
3. If there are SUSPECTED findings, list them with their repro plans and ask the user which (if any) to reproduce. Only after the user picks: continue the same agent (SendMessage) in the **reproduce** phase with the chosen findings, and relay the outcome.
4. Do not apply any fix until the user asks.
