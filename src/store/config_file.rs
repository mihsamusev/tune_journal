//! Reads the config file, creating it with defaults on first run, and checks its folders exist.
#![expect(
    clippy::disallowed_methods,
    reason = "S3: config file adapter reads the file and checks folders"
)]

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::atomic::write_atomic;
use super::config::{Config, ConfigParseError, DEFAULT_CONFIG, parse_config};

/// Loads the config at `path`, writing the default config there first if it does not exist.
pub fn load_or_create(path: &Path, home: &Path) -> Result<Config, ConfigError> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            write_atomic(path, DEFAULT_CONFIG.as_bytes()).map_err(|source| ConfigError::Write {
                path: path.to_owned(),
                source,
            })?;
            DEFAULT_CONFIG.to_owned()
        }
        Err(source) => {
            return Err(ConfigError::Read {
                path: path.to_owned(),
                source,
            });
        }
    };
    let config = parse_config(&text, home).map_err(|source| ConfigError::Invalid {
        path: path.to_owned(),
        source,
    })?;
    for (_, folder) in config.layout.stage_paths() {
        check_folder(path, folder)?;
    }
    Ok(config)
}

/// A stage folder must be a readable folder; "missing" and "unreadable" are told apart (E3).
fn check_folder(config: &Path, folder: PathBuf) -> Result<(), ConfigError> {
    match fs::metadata(&folder) {
        Ok(metadata) if metadata.is_dir() => Ok(()),
        Ok(_) => Err(ConfigError::NotAFolder {
            path: config.to_owned(),
            folder,
        }),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Err(ConfigError::NotAFolder {
            path: config.to_owned(),
            folder,
        }),
        Err(source) => Err(ConfigError::FolderUnreadable {
            path: config.to_owned(),
            folder,
            source,
        }),
    }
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
    /// The default config cannot be written.
    #[error("cannot create config {}", path.display())]
    Write {
        /// The config file.
        path: PathBuf,
        /// The I/O error.
        source: io::Error,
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
    /// A stage folder named by the config cannot be inspected.
    #[error("config {}: cannot read stage folder {}", path.display(), folder.display())]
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
                "categories": {{"in_progress": ["wip"], "done": ["done"], "released": ["out"]}}}}"#,
            vault.display()
        );
        fs::write(&path, text).unwrap();
        path
    }

    #[test]
    fn missing_config_is_created_with_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tune_journal/config.json");
        // The default vault does not exist under this fake home, so loading stops there.
        let error = load_or_create(&path, dir.path()).unwrap_err();
        assert!(matches!(error, ConfigError::NotAFolder { .. }), "{error}");
        assert_eq!(fs::read_to_string(&path).unwrap(), DEFAULT_CONFIG);
    }

    #[test]
    fn config_with_existing_folders_loads() {
        let dir = tempfile::tempdir().unwrap();
        for folder in ["wip", "done", "out"] {
            fs::create_dir(dir.path().join(folder)).unwrap();
        }
        let path = write_config(dir.path(), dir.path());
        let config = load_or_create(&path, dir.path()).unwrap();
        assert_eq!(config.layout.root(), dir.path());
    }

    #[test]
    fn error_screen_text_names_the_file_and_each_cause_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        fs::write(&path, "nope").unwrap();
        let error = anyhow::Error::from(load_or_create(&path, dir.path()).unwrap_err());
        let shown = format!("{error:#}");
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
    fn missing_stage_folder_is_named_in_the_error() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("wip")).unwrap();
        let path = write_config(dir.path(), dir.path());
        let error = load_or_create(&path, dir.path()).unwrap_err();
        let expected = format!(
            "config {}: stage folder {} does not exist",
            path.display(),
            dir.path().join("done").display()
        );
        assert_eq!(error.to_string(), expected);
    }
}
