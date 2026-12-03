//! `tune_journal`: time and journal work sessions on music projects.
//!
//! All logic lives in this library; `main.rs` is a thin binary on top of it.

// E1: tests are exempt from the no-panic rules. clippy.toml covers unwrap/expect/panic/dbg/indexing;
// these lints have no clippy.toml switch. The non-test build still enforces them.
#![cfg_attr(
    test,
    allow(
        clippy::panic_in_result_fn,
        clippy::unwrap_in_result,
        clippy::get_unwrap,
        clippy::string_slice,
        clippy::todo,
        clippy::unimplemented,
        clippy::unreachable,
        reason = "E1: tests are exempt"
    )
)]

/// Name shown by the binary; taken from the package name so it cannot drift.
pub const APP_NAME: &str = env!("CARGO_PKG_NAME");
