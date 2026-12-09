//! Loading and saving labels (design 6.6).
#![expect(clippy::disallowed_methods, reason = "S3: labels file adapter")]

use std::fs;
use std::io;
use std::path::PathBuf;

use super::atomic::write_atomic;
use crate::domain::labels::{Labels, LabelsFormatError};

/// Where labels are kept. A trait so the controller can be tested without files (S3).
pub trait LabelStore {
    /// The saved labels; none before the first label is made.
    fn load(&self) -> Result<Labels, LabelStoreError>;
    /// Replaces the saved labels atomically.
    fn save(&self, labels: &Labels) -> Result<(), LabelStoreError>;
}

/// Labels as a JSON file.
#[derive(Debug, Clone)]
pub struct JsonLabelStore {
    path: PathBuf,
}

impl JsonLabelStore {
    /// A store at `path`; nothing is read until [`LabelStore::load`].
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }
}

impl LabelStore for JsonLabelStore {
    fn load(&self) -> Result<Labels, LabelStoreError> {
        let text = match fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Labels::default()),
            Err(source) => {
                return Err(LabelStoreError::Read {
                    path: self.path.clone(),
                    source,
                });
            }
        };
        Labels::from_json(&text).map_err(|source| LabelStoreError::Format {
            path: self.path.clone(),
            source,
        })
    }

    fn save(&self, labels: &Labels) -> Result<(), LabelStoreError> {
        let text = labels.to_json().map_err(|source| LabelStoreError::Format {
            path: self.path.clone(),
            source,
        })?;
        write_atomic(&self.path, text.as_bytes()).map_err(|source| LabelStoreError::Write {
            path: self.path.clone(),
            source,
        })
    }
}

/// Labels could not be loaded or saved. Every variant names the file.
#[derive(Debug, thiserror::Error)]
pub enum LabelStoreError {
    /// The file exists but cannot be read.
    #[error("cannot read labels {}", path.display())]
    Read {
        /// The labels file.
        path: PathBuf,
        /// The I/O error.
        source: io::Error,
    },
    /// The file cannot be written.
    #[error("cannot save labels {}", path.display())]
    Write {
        /// The labels file.
        path: PathBuf,
        /// The I/O error.
        source: io::Error,
    },
    /// The content is not labels this build understands.
    #[error("labels {}", path.display())]
    Format {
        /// The labels file.
        path: PathBuf,
        /// What is wrong.
        source: LabelsFormatError,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::ids::ProjectId;

    #[test]
    fn no_file_means_no_labels() {
        let dir = tempfile::tempdir().unwrap();
        let store = JsonLabelStore::new(dir.path().join("labels.json"));
        assert_eq!(store.load().unwrap(), Labels::default());
    }

    #[test]
    fn saved_labels_load_back() {
        let dir = tempfile::tempdir().unwrap();
        let store = JsonLabelStore::new(dir.path().join("app/labels.json"));
        let mut labels = Labels::default();
        let id = labels.create("Winter EP").unwrap();
        labels.assign(ProjectId::random(), Some(id)).unwrap();
        store.save(&labels).unwrap();
        assert_eq!(store.load().unwrap(), labels);
    }

    #[test]
    #[expect(clippy::disallowed_methods, reason = "X3: fixture in tempdir")]
    fn a_labels_path_that_cannot_be_read_is_an_error_not_empty_labels() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("labels.json");
        // A folder where the file should be.
        fs::create_dir(&path).unwrap();
        let error = JsonLabelStore::new(path.clone()).load().unwrap_err();
        assert!(
            matches!(&error, LabelStoreError::Read { path: shown, .. } if *shown == path),
            "{error}"
        );
    }

    #[test]
    #[expect(clippy::disallowed_methods, reason = "X3: fixture in tempdir")]
    fn invalid_labels_are_an_error_naming_the_file_not_empty_labels() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("labels.json");
        fs::write(&path, "{").unwrap();
        let error = JsonLabelStore::new(path.clone()).load().unwrap_err();
        assert!(
            matches!(&error, LabelStoreError::Format { path: shown, .. } if *shown == path),
            "{error}"
        );
    }
}
