# tune_journal

Rust rewrite (and successor) of `ableton-timer`, a Go CLI that times work sessions on Ableton Live projects.
The design doc lives in `docs/design.md` once written.

## Rules
- Toolchain is pinned in `rust-toolchain.toml`; don't bump it casually.
- Code must pass `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings`. CI enforces both, plus `cargo test`.
- No `unwrap()` / `expect()` outside tests. Propagate errors with `anyhow` (`?`, `.context(...)`).
- Keep logic testable: pure functions and data types separate from I/O and the UI.
- Add or update tests alongside behaviour changes.

## Harness
- `.claude/hooks/rust-check.sh` runs after every Write/Edit of a `.rs` file: `cargo fmt`, then clippy with `-D warnings`. If clippy fails, its output comes back to you; fix it before moving on.
- The `rust-analyzer-lsp` plugin provides the LSP tool (hover, go to definition, references). Prefer it over grep for navigating Rust code.

## Before committing
`cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`
