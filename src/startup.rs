//! Finds the app's files and wires the real adapters into an [`App`].

use std::path::{Path, PathBuf};

use jiff::tz::TimeZone;

use crate::ableton::SystemLiveProbe;
use crate::app::{Adapters, App, Launch, StartError};
use crate::audio::RodioPlayer;
use crate::clock::SystemClock;
use crate::desktop::SystemLauncher;
use crate::durations::BackgroundReader;
use crate::store::config::Config;
use crate::store::config_file::FsConfigStore;
use crate::store::durations_file::JsonDurationStore;
use crate::store::instance_lock::{InstanceLock, LockError};
use crate::store::journal_file::JsonJournalStore;
use crate::store::labels_file::JsonLabelStore;
use crate::store::notes::FsNotes;
use crate::vault::{FsMover, FsScanner};

/// Where the app keeps its files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    /// The user's home, for `~` in the config.
    pub home: PathBuf,
    /// `config.json`.
    pub config: PathBuf,
    /// `journal.json`.
    pub journal: PathBuf,
    /// `labels.json`, next to the journal.
    pub labels: PathBuf,
    /// The labels' notes, one file per label; next to `labels.json`.
    pub label_notes: PathBuf,
    /// The duration cache, `durations.json`; next to the journal.
    pub durations: PathBuf,
    /// The lock that keeps a second copy off this journal; next to it.
    pub lock: PathBuf,
}

impl AppPaths {
    /// The standard locations (`~/Library/Application Support/tune_journal/` on macOS). The journal
    /// sits next to the config, so `--config` also moves the journal (useful for trying the app on a
    /// copy of a vault).
    pub fn resolve(config_override: Option<PathBuf>) -> Result<Self, StartupError> {
        let home = dirs::home_dir().ok_or(StartupError::NoHome)?;
        let data_dir = dirs::data_dir().ok_or(StartupError::NoHome)?;
        let config_override = config_override
            .map(|config| {
                // Absolute, so the journal next to it and every atomic write have a real parent.
                std::path::absolute(&config).map_err(|source| StartupError::ConfigPath {
                    path: config,
                    source,
                })
            })
            .transpose()?;
        Ok(Self::from_parts(home, &data_dir, config_override))
    }

    /// The paths from already-resolved locations: the config is `config_override` or
    /// `<data_dir>/tune_journal/config.json`, and the journal always sits next to it.
    fn from_parts(home: PathBuf, data_dir: &Path, config_override: Option<PathBuf>) -> Self {
        let config =
            config_override.unwrap_or_else(|| data_dir.join(crate::APP_NAME).join("config.json"));
        let journal = config.with_file_name("journal.json");
        let labels = config.with_file_name("labels.json");
        let label_notes = config.with_file_name("label_notes");
        let durations = config.with_file_name("durations.json");
        let lock = config.with_file_name("lock");
        Self {
            home,
            config,
            journal,
            labels,
            label_notes,
            durations,
            lock,
        }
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

/// Takes the lock and reads the config. A usable config opens the app straight away; otherwise
/// (first run, or a config that cannot be used) the settings form comes first and [`open`] runs
/// when it is saved.
pub fn start(paths: &AppPaths) -> Result<Started, StartupError> {
    // First, so a second copy reads and writes nothing.
    let lock = InstanceLock::acquire(&paths.lock)?;
    let launch = Launch::from_config(Box::new(config_store(paths)), |config| open(paths, config))?;
    Ok(Started { launch, lock })
}

fn config_store(paths: &AppPaths) -> FsConfigStore {
    FsConfigStore::new(paths.config.clone(), paths.home.clone())
}

/// Loads the journal (an empty one on first run) and scans the vault of `config`.
pub fn open(paths: &AppPaths, config: Config) -> Result<App, StartupError> {
    let adapters = Adapters {
        scanner: Box::new(FsScanner),
        store: Box::new(JsonJournalStore::new(paths.journal.clone())),
        labels: Box::new(JsonLabelStore::new(paths.labels.clone())),
        durations: Box::new(JsonDurationStore::new(paths.durations.clone())),
        duration_reader: Box::new(BackgroundReader::default()),
        notes: Box::new(FsNotes::new(paths.label_notes.clone())),
        clock: Box::new(SystemClock),
        launcher: Box::new(SystemLauncher::default()),
        player: Box::new(RodioPlayer::default()),
        live: Box::new(SystemLiveProbe::new(&paths.home, TimeZone::system())),
        mover: Box::new(FsMover),
        config: Box::new(config_store(paths)),
    };
    let app = App::start(config.layout, adapters)?;
    Ok(app)
}

/// What the window starts on and the lock that keeps a second copy out: hold both while the app
/// runs.
#[derive(Debug)]
pub struct Started {
    /// The app, or the settings form first.
    pub launch: Launch,
    /// Released when dropped, or when the process ends.
    pub lock: InstanceLock,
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
    /// Another copy runs on this journal, or the lock cannot be taken.
    #[error(transparent)]
    Lock(#[from] LockError),
    /// The journal cannot be read or saved, or the labels cannot be read.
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
    fn the_app_files_sit_next_to_the_config_wherever_it_is() {
        let cases = [
            (
                None,
                "/data/tune_journal/config.json",
                "/data/tune_journal/journal.json",
                "/data/tune_journal/labels.json",
                "/data/tune_journal/label_notes",
                "/data/tune_journal/durations.json",
                "/data/tune_journal/lock",
            ),
            (
                Some("/trial/c.json"),
                "/trial/c.json",
                "/trial/journal.json",
                "/trial/labels.json",
                "/trial/label_notes",
                "/trial/durations.json",
                "/trial/lock",
            ),
        ];
        for (config_override, config, journal, labels, label_notes, durations, lock) in cases {
            let paths = AppPaths::from_parts(
                "/home".into(),
                Path::new("/data"),
                config_override.map(PathBuf::from),
            );
            assert_eq!(
                (
                    paths.config.as_path(),
                    paths.journal.as_path(),
                    paths.labels.as_path(),
                    paths.label_notes.as_path(),
                    paths.durations.as_path(),
                    paths.lock.as_path()
                ),
                (
                    Path::new(config),
                    Path::new(journal),
                    Path::new(labels),
                    Path::new(label_notes),
                    Path::new(durations),
                    Path::new(lock)
                ),
                "{config_override:?}"
            );
        }
    }

    #[test]
    #[expect(clippy::disallowed_methods, reason = "X3: listing a tempdir")]
    fn a_second_copy_stops_before_touching_any_file() {
        let dir = tempfile::tempdir().unwrap();
        let paths = AppPaths::from_parts(dir.path().to_owned(), &dir.path().join("data"), None);
        let _running = InstanceLock::acquire(&paths.lock).unwrap();
        let error = start(&paths).unwrap_err();
        assert!(
            matches!(error, StartupError::Lock(LockError::AlreadyRunning)),
            "{error}"
        );
        let files: Vec<_> = std::fs::read_dir(paths.lock.parent().unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(files, ["lock"], "the second copy wrote a file");
    }
}
