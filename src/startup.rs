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
            Some(config) => config,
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
    /// The OS reports no home directory.
    #[error("cannot find the home directory")]
    NoHome,
    /// The config is missing pieces or unreadable.
    #[error(transparent)]
    Config(#[from] ConfigError),
    /// The journal or the import failed.
    #[error(transparent)]
    Start(#[from] StartError),
}
