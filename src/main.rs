//! `tune_journal` binary: parses arguments, starts the app and reports errors (S1).

use std::path::PathBuf;

use anyhow::{Context, bail};
use jiff::tz::TimeZone;
use tune_journal::startup::{AppPaths, start};
use tune_journal::ui;

const USAGE: &str = "usage: tune_journal [--config <path>]";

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

/// `--config <path>` is the only option.
fn parse_args(mut args: impl Iterator<Item = String>) -> anyhow::Result<Option<PathBuf>> {
    match (args.next(), args.next(), args.next()) {
        (None, _, _) => Ok(None),
        (Some(flag), Some(path), None) if flag == "--config" => Ok(Some(PathBuf::from(path))),
        (Some(_), _, _) => bail!(USAGE),
    }
}
