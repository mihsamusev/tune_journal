//! `tune_journal` binary: parses arguments, starts the app and reports errors (S1).

use anyhow::Context;
use jiff::tz::TimeZone;
use tune_journal::startup::{AppPaths, Started, open, parse_args, start};
use tune_journal::ui;

fn main() -> anyhow::Result<()> {
    let config = parse_args(std::env::args().skip(1))?;
    let paths = AppPaths::resolve(config)?;
    let result = match start(&paths) {
        // The lock is held until the window closes, so a second copy is refused all that time.
        Ok(Started { launch, lock }) => {
            // Runs when the settings form saves on first run (or fixes the config).
            let open = |config| {
                open(&paths, config).map_err(|error| format!("{:#}", anyhow::Error::from(error)))
            };
            let result = ui::run(launch, Box::new(open), TimeZone::system());
            drop(lock);
            result
        }
        Err(error) => ui::run_error(format!("{:#}", anyhow::Error::from(error))),
    };
    result
        .map_err(|error| anyhow::anyhow!("{error}"))
        .context("window failed")
}
