# tune_journal

Rust successor to `ableton-timer` (a Go CLI timing work sessions on Ableton projects). Design: `docs/design.md`.

- Code and test rules: @docs/rust-guidelines.md. Each rule is tagged with what enforces it; only `[review]` rules rely on you.
- Hooks run `cargo fmt`, clippy and `scripts/check-conventions.sh` after each edit. Fix what they report, never loosen the rules. Changes to lint config, hooks, CI or the guidelines need the user's approval.
- `scripts/check.sh` is the full gate (git pre-commit hook and CI run it).
- `/rust-review [target]` runs the read-only `rust-reviewer` agent. Use it before committing non-trivial changes.
- Navigate Rust with the LSP tool (rust-analyzer) rather than grep.
