//! `tune_journal` binary: parses arguments, starts the app and reports errors (S1).

use anyhow::Context;
use jiff::tz::TimeZone;
use tune_journal::startup::{AppPaths, parse_args, start};
use tune_journal::ui;

fn main() -> anyhow::Result<()> {
    let config = parse_args(std::env::args().skip(1))?;
    let paths = AppPaths::resolve(config)?;
    let result = match start(&paths) {
        Ok(app) => ui::run(app, TimeZone::system()),
        Err(error) => ui::run_error(format!("{:#}", anyhow::Error::from(error))),
    };
    result
        .map_err(|error| anyhow::anyhow!("{error}"))
        .context("window failed")
}
