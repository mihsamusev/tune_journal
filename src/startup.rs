//! Finds the app's files and wires the real adapters into an [`App`].

use std::path::PathBuf;

use crate::app::{App, StartError};
use crate::store::config_file::{ConfigError, load_or_create};
use crate::store::journal_file::JsonJournalStore;
use crate::store::legacy::read_legacy;
use crate::vault::FsScanner;

/// Where the app keeps its files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    /// The user's home, for `~` in the config.
    pub home: PathBuf,
    /// `config.json`.
    pub config: PathBuf,
    /// `journal.json`.
    pub journal: PathBuf,
}

impl AppPaths {
    /// The standard locations (`~/Library/Application Support/tune_journal/` on macOS). The journal
    /// sits next to the config, so `--config` also moves the journal (useful for trying the app on a
    /// copy of a vault).
    pub fn resolve(config_override: Option<PathBuf>) -> Result<Self, StartupError> {
        let home = dirs::home_dir().ok_or(StartupError::NoHome)?;
        let config = match config_override {
            // Absolute, so the journal next to it and every atomic write have a real parent folder.
            Some(config) => {
                std::path::absolute(&config).map_err(|source| StartupError::ConfigPath {
                    path: config.clone(),
                    source,
                })?
            }
            None => dirs::data_dir()
                .ok_or(StartupError::NoHome)?
                .join(crate::APP_NAME)
                .join("config.json"),
        };
        let journal = config.with_file_name("journal.json");
        Ok(Self {
            home,
            config,
            journal,
        })
    }
}

/// Command-line usage, shown when the arguments are wrong.
pub const USAGE: &str = "usage: tune_journal [--config <path>]";

/// Parses the arguments after the program name: `--config <path>` is the only option.
pub fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Option<PathBuf>, StartupError> {
    match (args.next(), args.next(), args.next()) {
        (None, _, _) => Ok(None),
        (Some(flag), Some(path), None) if flag == "--config" => Ok(Some(PathBuf::from(path))),
        (Some(_), _, _) => Err(StartupError::Usage),
    }
}

/// Loads the config, the journal (importing `ableton-timer` data on first run) and scans the vault.
pub fn start(paths: &AppPaths) -> Result<App, StartupError> {
    let config = load_or_create(&paths.config, &paths.home)?;
    let legacy_store = config.legacy_store;
    let app = App::start(
        config.layout,
        Box::new(FsScanner),
        Box::new(JsonJournalStore::new(paths.journal.clone())),
        || legacy_store.as_deref().map_or(Ok(None), read_legacy),
    )?;
    Ok(app)
}

/// The app cannot start; shown on the error screen.
#[derive(Debug, thiserror::Error)]
pub enum StartupError {
    /// The arguments are not `[--config <path>]`.
    #[error("{USAGE}")]
    Usage,
    /// The OS reports no home directory.
    #[error("cannot find the home directory")]
    NoHome,
    /// `--config` cannot be made absolute.
    #[error("cannot resolve config path {}", path.display())]
    ConfigPath {
        /// The path as given.
        path: PathBuf,
        /// The I/O error.
        source: std::io::Error,
    },
    /// The config is missing pieces or unreadable.
    #[error(transparent)]
    Config(#[from] ConfigError),
    /// The journal or the import failed.
    #[error(transparent)]
    Start(#[from] StartError),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Option<PathBuf>, StartupError> {
        parse_args(args.iter().map(|arg| (*arg).to_owned()))
    }

    #[test]
    fn arguments_are_nothing_or_a_config_path() {
        assert_eq!(parse(&[]).unwrap(), None);
        assert_eq!(
            parse(&["--config", "/x/c.json"]).unwrap(),
            Some(PathBuf::from("/x/c.json"))
        );
        for wrong in [
            &["--bogus"][..],
            &["--config"],
            &["--config", "a", "b"],
            &["a", "b"],
        ] {
            let error = parse(wrong).unwrap_err();
            assert_eq!(error.to_string(), USAGE, "{wrong:?}");
        }
    }

    #[test]
    fn relative_config_path_becomes_absolute_with_the_journal_beside_it() {
        let paths = AppPaths::resolve(Some("config.json".into())).unwrap();
        assert!(paths.config.is_absolute(), "{}", paths.config.display());
        assert_eq!(paths.journal, paths.config.with_file_name("journal.json"));
    }
}
