//! Loading and saving the journal (design 6.1).
#![expect(clippy::disallowed_methods, reason = "S3: journal file adapter")]

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::atomic::write_atomic;
use crate::domain::journal::{Journal, JournalFormatError};

/// Where the journal is kept. A trait so the controller can be tested without files (S3).
pub trait JournalStore {
    /// The saved journal, or `None` on first run.
    fn load(&self) -> Result<Option<Journal>, StoreError>;
    /// Replaces the saved journal atomically.
    fn save(&self, journal: &Journal) -> Result<(), StoreError>;
}

/// The journal as a JSON file.
#[derive(Debug, Clone)]
pub struct JsonJournalStore {
    path: PathBuf,
}

impl JsonJournalStore {
    /// A store at `path`; nothing is read until [`JournalStore::load`].
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }
}

impl JournalStore for JsonJournalStore {
    fn load(&self) -> Result<Option<Journal>, StoreError> {
        let text = match fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(source) => {
                return Err(StoreError::Read {
                    path: self.path.clone(),
                    source,
                });
            }
        };
        Journal::from_json(&text)
            .map(Some)
            .map_err(|source| StoreError::Format {
                path: self.path.clone(),
                source,
            })
    }

    fn save(&self, journal: &Journal) -> Result<(), StoreError> {
        let text = journal.to_json().map_err(|source| StoreError::Format {
            path: self.path.clone(),
            source,
        })?;
        write_atomic(&self.path, text.as_bytes()).map_err(|source| StoreError::Write {
            path: self.path.clone(),
            source,
        })
    }
}

/// The journal could not be loaded or saved. Every variant names the file.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    /// The file exists but cannot be read.
    #[error("cannot read journal {}", path.display())]
    Read {
        /// The journal file.
        path: PathBuf,
        /// The I/O error.
        source: io::Error,
    },
    /// The file cannot be written.
    #[error("cannot save journal {}", path.display())]
    Write {
        /// The journal file.
        path: PathBuf,
        /// The I/O error.
        source: io::Error,
    },
    /// The content is not a journal this build understands.
    #[error("journal {}: {source}", path.display())]
    Format {
        /// The journal file.
        path: PathBuf,
        /// What is wrong.
        source: JournalFormatError,
    },
}

impl StoreError {
    /// The journal file the error is about.
    pub fn path(&self) -> &Path {
        match self {
            Self::Read { path, .. } | Self::Write { path, .. } | Self::Format { path, .. } => path,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::ids::ProjectId;

    #[test]
    fn first_load_finds_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let store = JsonJournalStore::new(dir.path().join("journal.json"));
        assert_eq!(store.load().unwrap(), None);
    }

    #[test]
    fn saved_journal_loads_back() {
        let dir = tempfile::tempdir().unwrap();
        let store = JsonJournalStore::new(dir.path().join("app/journal.json"));
        let mut journal = Journal::empty();
        journal.record_seen(ProjectId::random(), Path::new("/vault/a"));
        store.save(&journal).unwrap();
        assert_eq!(store.load().unwrap(), Some(journal));
    }

    #[test]
    #[expect(clippy::disallowed_methods, reason = "X3: fixture in tempdir")]
    fn corrupt_journal_is_an_error_not_an_empty_journal() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("journal.json");
        fs::write(&path, "{").unwrap();
        let error = JsonJournalStore::new(path.clone()).load().unwrap_err();
        assert!(matches!(error, StoreError::Format { .. }), "{error}");
        assert_eq!(error.path(), path);
    }
}
