//! `tune_journal`: a journal and coordinator for an Ableton project vault.
//!
//! All logic lives in this library; `main.rs` is a thin binary on top of it. Layers (S2): [`domain`]
//! is pure, [`store`] and [`vault`] are the adapters that touch disk, [`app`] is the controller and
//! [`ui`] draws it with egui.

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

pub mod ableton;
pub mod app;
pub mod audio;
pub mod clock;
pub mod desktop;
pub mod domain;
pub mod durations;
pub mod startup;
pub mod store;
#[cfg(test)]
mod testing;
pub mod ui;
pub mod vault;

/// Name shown by the binary; taken from the package name so it cannot drift.
pub const APP_NAME: &str = env!("CARGO_PKG_NAME");
