//! Reads and writes the config file and checks (and creates) its stage folders. Nothing is written
//! until the settings window saves (design 4.1).
#![expect(
    clippy::disallowed_methods,
    reason = "S3: config file adapter reads and writes the file and the stage folders"
)]

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::atomic::write_atomic;
use super::config::{Config, ConfigFile, ConfigParseError};
use crate::domain::category::Layout;

/// What the config file holds, as far as starting the app is concerned.
#[derive(Debug)]
pub enum Loaded {
    /// Valid, and every stage folder exists.
    Ready {
        /// The file as written, for the settings window.
        file: ConfigFile,
        /// The validated config.
        config: Config,
    },
    /// There is no config yet: first run.
    Missing,
    /// It cannot be used. The settings window starts from `file` (what could be read, or the
    /// defaults if the text is not a config) and shows `problem`.
    Unusable {
        /// The form's starting point.
        file: ConfigFile,
        /// What is wrong, naming the file.
        problem: ConfigError,
    },
}

/// Reads the config at `path`; `~` means `home`. Writes nothing.
fn load(path: &Path, home: &Path) -> Loaded {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Loaded::Missing,
        Err(source) => {
            return Loaded::Unusable {
                file: ConfigFile::default(),
                problem: ConfigError::Read {
                    path: path.to_owned(),
                    source,
                },
            };
        }
    };
    let file = match ConfigFile::from_json(&text) {
        Ok(file) => file,
        // Not a config at all: the form starts from the defaults.
        Err(source) => {
            return Loaded::Unusable {
                file: ConfigFile::default(),
                problem: ConfigError::Invalid {
                    path: path.to_owned(),
                    source,
                },
            };
        }
    };
    let problem = match file.validate(home) {
        Err(source) => ConfigError::Invalid {
            path: path.to_owned(),
            source,
        },
        Ok(config) => match missing_folders(&config.layout) {
            Ok(missing) => match missing.into_iter().next() {
                None => return Loaded::Ready { file, config },
                Some(folder) => ConfigError::NotAFolder {
                    path: path.to_owned(),
                    folder,
                },
            },
            Err(FolderError { folder, source }) => ConfigError::FolderUnreadable {
                path: path.to_owned(),
                folder,
                source,
            },
        },
    };
    Loaded::Unusable { file, problem }
}

/// The settings window's connection to the disk. A trait so its controller is tested without
/// files (S3).
pub trait ConfigStore: std::fmt::Debug {
    /// The home folder, which a leading `~` in the config means.
    fn home(&self) -> &Path;
    /// Reads the config file. Writes nothing.
    fn read(&self) -> Loaded;
    /// The stage folders of `layout` that do not exist (or are files).
    fn missing_folders(&self, layout: &Layout) -> Result<Vec<PathBuf>, FolderError>;
    /// Creates each of `folders` (and the vault above them if needed), empty.
    fn create_folders(&self, folders: &[PathBuf]) -> Result<(), FolderError>;
    /// Replaces the config file atomically.
    fn save(&self, file: &ConfigFile) -> Result<(), ConfigError>;
}

/// The config file at `path`, and the real folders.
#[derive(Debug, Clone)]
pub struct FsConfigStore {
    path: PathBuf,
    home: PathBuf,
}

impl FsConfigStore {
    /// The store for the config at `path`, with `~` meaning `home`.
    pub fn new(path: PathBuf, home: PathBuf) -> Self {
        Self { path, home }
    }
}

impl ConfigStore for FsConfigStore {
    fn home(&self) -> &Path {
        &self.home
    }

    fn read(&self) -> Loaded {
        load(&self.path, &self.home)
    }

    fn missing_folders(&self, layout: &Layout) -> Result<Vec<PathBuf>, FolderError> {
        missing_folders(layout)
    }

    fn create_folders(&self, folders: &[PathBuf]) -> Result<(), FolderError> {
        for folder in folders {
            fs::create_dir_all(folder).map_err(|source| FolderError {
                folder: folder.clone(),
                source,
            })?;
        }
        Ok(())
    }

    fn save(&self, file: &ConfigFile) -> Result<(), ConfigError> {
        let text = file.to_json().map_err(|source| ConfigError::Encode {
            path: self.path.clone(),
            source,
        })?;
        write_atomic(&self.path, text.as_bytes()).map_err(|source| ConfigError::Write {
            path: self.path.clone(),
            source,
        })
    }
}

/// Stage folders that do not exist, so creating them helps. A file where a folder should be, or a
/// folder that cannot be looked at, is an error: creating would not fix it (E3).
fn missing_folders(layout: &Layout) -> Result<Vec<PathBuf>, FolderError> {
    let mut missing = Vec::new();
    for (_, folder) in layout.stage_paths() {
        match fs::metadata(&folder) {
            Ok(metadata) if metadata.is_dir() => {}
            Ok(_) => {
                return Err(FolderError {
                    folder,
                    source: io::Error::new(
                        io::ErrorKind::NotADirectory,
                        "it is a file, not a folder",
                    ),
                });
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => missing.push(folder),
            Err(source) => return Err(FolderError { folder, source }),
        }
    }
    Ok(missing)
}

/// A stage folder that cannot be looked at, is a file, or cannot be created.
#[derive(Debug, thiserror::Error)]
#[error("cannot use folder {}", folder.display())]
pub struct FolderError {
    /// The folder.
    pub folder: PathBuf,
    /// The I/O error.
    pub source: io::Error,
}

/// Why the config could not be loaded. Every variant names the config file.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    /// The file exists but cannot be read.
    #[error("cannot read config {}", path.display())]
    Read {
        /// The config file.
        path: PathBuf,
        /// The I/O error.
        source: io::Error,
    },
    /// The config cannot be written.
    #[error("cannot save config {}", path.display())]
    Write {
        /// The config file.
        path: PathBuf,
        /// The I/O error.
        source: io::Error,
    },
    /// The config cannot be turned into JSON; nothing was written.
    #[error("cannot save config {}", path.display())]
    Encode {
        /// The config file.
        path: PathBuf,
        /// The serialisation error.
        source: serde_json::Error,
    },
    /// The file's content is unusable.
    #[error("config {}", path.display())]
    Invalid {
        /// The config file.
        path: PathBuf,
        /// What is wrong.
        source: ConfigParseError,
    },
    /// A stage folder named by the config does not exist or is a file.
    #[error("config {}: stage folder {} does not exist", path.display(), folder.display())]
    NotAFolder {
        /// The config file.
        path: PathBuf,
        /// The missing folder.
        folder: PathBuf,
    },
    /// A stage folder named by the config is a file, or cannot be looked at.
    #[error("config {}: cannot use stage folder {}", path.display(), folder.display())]
    FolderUnreadable {
        /// The config file.
        path: PathBuf,
        /// The folder.
        folder: PathBuf,
        /// The I/O error.
        source: io::Error,
    },
}

#[cfg(test)]
mod tests {
    #![expect(clippy::disallowed_methods, reason = "X3: fixture in tempdir")]

    use super::*;

    fn write_config(dir: &Path, vault: &Path) -> PathBuf {
        let path = dir.join("config.json");
        let text = format!(
            r#"{{"version": 1, "vault_root": "{}",
                "categories": {{"raw_ideas": ["raw"], "in_progress": ["wip"], "done": ["done"], "released": ["out"]}}}}"#,
            vault.display()
        );
        fs::write(&path, text).unwrap();
        path
    }

    fn problem(loaded: Loaded) -> (ConfigFile, ConfigError) {
        match loaded {
            Loaded::Unusable { file, problem } => (file, problem),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn no_config_is_a_first_run_and_nothing_is_written() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tune_journal/config.json");
        assert!(matches!(load(&path, dir.path()), Loaded::Missing));
        assert!(!path.parent().unwrap().exists(), "nothing written");
    }

    #[test]
    fn config_with_existing_folders_loads() {
        let dir = tempfile::tempdir().unwrap();
        for folder in ["raw", "wip", "done", "out"] {
            fs::create_dir(dir.path().join(folder)).unwrap();
        }
        let path = write_config(dir.path(), dir.path());
        let Loaded::Ready { config, .. } = load(&path, dir.path()) else {
            panic!("not ready");
        };
        assert_eq!(config.layout.root(), dir.path());
    }

    #[test]
    fn unreadable_json_offers_the_defaults_and_names_the_file_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        fs::write(&path, "nope").unwrap();
        let (file, error) = problem(load(&path, dir.path()));
        assert_eq!(file, ConfigFile::default());
        let shown = format!("{:#}", anyhow::Error::from(error));
        // Only our part of the chain is pinned; serde_json's wording after it may change.
        let ours = format!("config {}: invalid config JSON: ", path.display());
        assert!(shown.starts_with(&ours), "{shown}");
        assert_eq!(
            shown.matches(&path.display().to_string()).count(),
            1,
            "{shown}"
        );
    }

    #[test]
    fn a_missing_stage_folder_keeps_what_was_read_and_names_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("raw")).unwrap();
        fs::create_dir(dir.path().join("wip")).unwrap();
        let path = write_config(dir.path(), dir.path());
        let (file, error) = problem(load(&path, dir.path()));
        assert_eq!(file.categories.done, ["done"]);
        let expected = format!(
            "config {}: stage folder {} does not exist",
            path.display(),
            dir.path().join("done").display()
        );
        assert_eq!(error.to_string(), expected);
    }

    #[test]
    fn a_file_where_a_stage_folder_should_be_is_not_offered_for_creation() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("raw")).unwrap();
        fs::write(dir.path().join("wip"), "a file").unwrap();
        let path = write_config(dir.path(), dir.path());
        let (_, error) = problem(load(&path, dir.path()));
        let shown = format!("{:#}", anyhow::Error::from(error));
        let expected = format!(
            "config {}: cannot use stage folder {}: it is a file, not a folder",
            path.display(),
            dir.path().join("wip").display()
        );
        assert_eq!(shown, expected);
    }

    #[test]
    fn missing_folders_are_listed_then_created_empty() {
        let dir = tempfile::tempdir().unwrap();
        let store = FsConfigStore::new(dir.path().join("config.json"), dir.path().to_owned());
        fs::create_dir(dir.path().join("raw")).unwrap();
        fs::create_dir(dir.path().join("wip")).unwrap();
        let config = ConfigFile::from_json(
            &fs::read_to_string(write_config(dir.path(), dir.path())).unwrap(),
        )
        .unwrap()
        .validate(dir.path())
        .unwrap();
        let missing = store.missing_folders(&config.layout).unwrap();
        assert_eq!(missing, [dir.path().join("done"), dir.path().join("out")]);
        store.create_folders(&missing).unwrap();
        assert_eq!(
            store.missing_folders(&config.layout).unwrap(),
            Vec::<PathBuf>::new()
        );
        assert_eq!(
            fs::read_dir(dir.path().join("done")).unwrap().count(),
            0,
            "created empty"
        );
    }

    #[test]
    fn saved_config_loads_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app/config.json");
        let mut file = ConfigFile::default();
        file.vault_root = dir.path().display().to_string();
        FsConfigStore::new(path.clone(), dir.path().to_owned())
            .save(&file)
            .unwrap();
        assert_eq!(
            ConfigFile::from_json(&fs::read_to_string(&path).unwrap()).unwrap(),
            file
        );
    }
}
