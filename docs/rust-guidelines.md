# Rust guidelines for tune_journal

Single source of truth for how code and tests are written. `CLAUDE.md` imports it; the
`rust-reviewer` agent reviews against it. Every rule says who enforces it:

| Tag | Enforced by | When |
|---|---|---|
| **[lint]** | `Cargo.toml` `[lints]` + `clippy.toml` (clippy) | every edit (Claude hook), pre-commit, CI |
| **[script]** | `scripts/check-conventions.sh` | every edit (Claude hook), pre-commit, CI |
| **[ci]** | `scripts/check.sh` steps (doctests, `cargo doc`, `cargo deny`, `cargo machete`) | pre-commit (deny/machete if installed), CI |
| **[review]** | judgement: the `rust-reviewer` agent (`/rust-review`) and humans | before commit / PR |

Reviewers skip **[lint]**, **[script]** and **[ci]** rules: if the tools pass, those rules hold.
Editing these tools, this file, `CLAUDE.md`, `.cargo/` or Claude settings with Write/Edit needs the user's approval
(Claude `PreToolUse` guard), as do shell commands that switch the gate off (`hooksPath`, `--no-verify`,
`disableAllHooks`). Shell edits of guarded files are not intercepted locally; the backstop is the `Gate`
workflow: a PR that touches any path in `scripts/check-gate-paths.txt` (Cargo.toml: only `[lints]`) fails
until the user adds the `gate-change` label after reviewing those diffs. `check.sh`
fails if rustflags are set in `.cargo/config*` or the environment, so lints can't be overridden there.

**Escape hatch.** A rule may be broken locally with `#[expect(clippy::lint, reason = "...")]`
(prefer `expect` over `allow`; a reason is mandatory **[lint]**). The reason names the rule and why.

## 1. Crate structure
- **S1** Logic lives in the library (`src/lib.rs` + modules). `src/main.rs` only parses args, wires dependencies and reports errors. **[script]** (main.rs ≤ 60 lines) + **[review]**
- **S2** Layers: `domain` (pure types and rules), `store` (persistence), `app`/`ui` (interaction). Domain code does no I/O, never reads the clock or filesystem. **[lint]** (`disallowed_types` `File`/`OpenOptions`/`DirEntry`/`Instant`/`SystemTime`, `disallowed_methods` for `std::fs` functions, `Path` filesystem helpers, `std::env`) + **[review]** for layering beyond std calls and for third-party I/O crates
- **S3** I/O and time sit behind small traits (`Clock`, `Store`, `ProjectScanner`), passed in. Only the adapter module that implements a trait opts out of the ban, with a module-level `#![expect(clippy::disallowed_types, clippy::disallowed_methods, reason = "S3: <adapter>")]`. **[lint]** + **[review]**
- **S4** One concept per module; keep items private unless another module needs them. **[script]** (file ≤ 500 lines) + **[review]**

## 2. Types and API design
- **T1** Newtypes for domain values: `ProjectId(Uuid)`, `Seconds(u64)`, not bare `String` / `u64`. **[review]**
- **T2** Make invalid states unrepresentable: enums over boolean flags and `Option` combos. **[review]** (`clippy::struct_excessive_bools` **[lint]** catches the worst case)
- **T3** Parse, don't validate: turn untrusted input (args, JSON, file names) into domain types at the boundary. **[review]**
- **T4** Borrow in parameters, own in fields; no clones just to please the borrow checker. **[lint]** (`needless_pass_by_value`, `redundant_clone`, `ptr_arg`) + **[review]**
- **T5** Derive `Debug` on every type; `Clone, PartialEq, Eq` where meaningful; `serde` only on persisted types. **[lint]** for public types (`missing_debug_implementations`); **[review]** for private types and the rest
- **T6** Time is `std::time::Duration` / a date-time crate type, never `f32`/`f64`. **[review]** (`cast_precision_loss` **[lint]** catches lossy conversions)
- **T7** No `unsafe` **[lint]**; no global mutable state **[review]** (`static mut` is impossible without `unsafe`).

## 3. Errors
- **E1** No `unwrap`, `expect`, `panic!`, `todo!`, `unimplemented!`, `unreachable!`, `dbg!`, `process::exit`, slice/string indexing, `.get().unwrap()`, panics in `Result` fns in production code. **[lint]** Tests are exempt (except `process::exit`): via `clippy.toml` and the `cfg_attr(test, allow(...))` block in `src/lib.rs`; each file in `tests/` starts with the same `allow` block.
- **E2** Library code returns typed errors (`thiserror`) where the caller may react to the kind; the binary uses `anyhow::Result` + `.context(...)`. **[review]**
- **E3** Every I/O error gets context naming the path or action. **[review]**
- **E4** Never swallow errors: no `let _ = fallible()` **[lint]** (`let_underscore_must_use`), no `_ = fallible();` **[script]**, no `map_err(|_| ...)` **[lint]** (`map_err_ignore`); `.ok()` / `unwrap_or_default()` on a `Result` **[review]**
- **E5** Data writes are atomic (temp file, fsync, rename), and only the store adapter writes. **[lint]** (`File`, `OpenOptions`, `fs::write` banned elsewhere) + **[review]** that the adapter really is atomic. Losing the user's time data is the worst bug this app can have.

## 4. Style
- **Y1** `cargo fmt`; clippy pedantic; every `#[allow]`/`#[expect]` has a `reason`. **[lint]**
- **Y2** Names say what, not how; no abbreviations beyond the common (`id`, `cfg`, `dir`). **[review]**
- **Y3** Doc comments on public items, explaining the contract or *why*. **[lint]** (`missing_docs`) + **[ci]** (broken doc links via `cargo doc -D warnings`; doc examples via doctests). No commented-out code. **[script]**
- **Y4** Iterators and `match` over index loops and nested `if let` when it reads better. **[lint]** (`needless_range_loop`, `manual_*`, `collapsible_*`) + **[review]**
- **Y5** Dependencies earn their place: no unused crates **[ci]** (`cargo machete`), no duplicate versions, known advisories, unknown sources or disallowed licences **[ci]** (`cargo deny`, `deny.toml`). Why the crate is needed goes in the commit message. **[review]**

## 5. Tests
### What to test
- **X1** Unit tests next to the code (`#[cfg(test)] mod tests`); integration tests in `tests/`, the binary via `assert_cmd`. **[review]**
- **X2** Test behaviour through public or module interfaces, not private helpers; a behaviour-preserving refactor must not break tests. **[review]**
- **X3** Filesystem tests use `tempfile` directories only. Tests are not exempt from the I/O ban: a test that writes fixtures says so with `#[expect(clippy::disallowed_types, clippy::disallowed_methods, reason = "X3: fixture in tempdir")]` (keep only the lints it needs). **[lint]** + **[review]** that the path is a tempdir
- **X4** No `sleep` and no real clock in tests; use a fake `Clock`. **[lint]** (banned in tests too)
- **X5** Round-trips and invariants use `proptest`: store save → load is identity; v1 → v2 migration keeps every project's total. **[review]**
- **X6** Terminal/UI output uses `insta` snapshot tests. **[review]**
- **X7** Every bug fix comes with a regression test that fails without the fix. **[review]**

### How tests are written
- **X8** Test names describe behaviour (`pausing_stops_time_accumulating`); no `test_*`, `it_works`, `t1`. **[script]**
- **X9** Arrange / act / assert, one behaviour per test; shared setup in small fixture functions. **[review]**
- **X10** Assert the specific value (`assert_eq!`, `assert!(matches!(..))`), not `assert!(x.is_ok() / is_some() / is_err())`, with or without a message. **[script]**
- **X11** Deterministic: no network, seeded randomness, no reliance on test order. **[review]** (sleep and clock are **[lint]** via X4)

### Redundant tests (flag and remove) **[review]**
- **R1** Two tests exercising the same path with equivalent inputs and assertions: collapse, or make one table-driven test if inputs differ meaningfully.
- **R2** Tests of what the compiler or a derive guarantees (getters, `Default`, `Clone`, plain `serde` derives).
- **R3** Tests of third-party or std behaviour.
- **R4** A unit test fully covered by a property or integration test checking the same invariant more thoroughly.
- **R5** Tests that assert nothing meaningful (no assertion, constants compared to constants, `is_ok()` on infallible code).
- **R6** Tests pinned to implementation details (private call order, exact log text) that duplicate a behaviour test.
