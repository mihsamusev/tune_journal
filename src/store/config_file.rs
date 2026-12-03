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

/// Loads the config at `path`, writing [`DEFAULT_CONFIG`] there first if it does not exist.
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
    if let Some((_, folder)) = config
        .layout
        .stage_paths()
        .find(|(_, folder)| !folder.is_dir())
    {
        return Err(ConfigError::MissingFolder {
            path: path.to_owned(),
            folder,
        });
    }
    Ok(config)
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
    #[error("config {}: {source}", path.display())]
    Invalid {
        /// The config file.
        path: PathBuf,
        /// What is wrong.
        source: ConfigParseError,
    },
    /// A stage folder named by the config is not a folder on disk.
    #[error("config {}: stage folder {} does not exist", path.display(), folder.display())]
    MissingFolder {
        /// The config file.
        path: PathBuf,
        /// The missing folder.
        folder: PathBuf,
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
        assert!(
            matches!(error, ConfigError::MissingFolder { .. }),
            "{error}"
        );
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
