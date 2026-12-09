//! The duration cache, `durations.json` next to the journal (design 6.7). Only a cache: a file that
//! cannot be read is rebuilt by reading the bounces again.
#![expect(clippy::disallowed_methods, reason = "S3: duration cache file adapter")]

use std::fs;
use std::io;
use std::path::PathBuf;

use super::atomic::write_atomic;
use crate::domain::duration::{CacheFormatError, DurationCache};

/// Where the duration cache is kept. A trait so the controller can be tested without files (S3).
pub trait DurationStore {
    /// The saved cache; empty before the first save.
    fn load(&self) -> Result<DurationCache, DurationStoreError>;
    /// Replaces the saved cache atomically.
    fn save(&self, cache: &DurationCache) -> Result<(), DurationStoreError>;
}

/// The cache as a JSON file.
#[derive(Debug, Clone)]
pub struct JsonDurationStore {
    path: PathBuf,
}

impl JsonDurationStore {
    /// A store at `path`; nothing is read until [`DurationStore::load`].
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }
}

impl DurationStore for JsonDurationStore {
    fn load(&self) -> Result<DurationCache, DurationStoreError> {
        let text = match fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(DurationCache::default());
            }
            Err(source) => {
                return Err(DurationStoreError::Read {
                    path: self.path.clone(),
                    source,
                });
            }
        };
        DurationCache::from_json(&text).map_err(|source| DurationStoreError::Format {
            path: self.path.clone(),
            source,
        })
    }

    fn save(&self, cache: &DurationCache) -> Result<(), DurationStoreError> {
        let text = cache
            .to_json()
            .map_err(|source| DurationStoreError::Format {
                path: self.path.clone(),
                source: source.into(),
            })?;
        write_atomic(&self.path, text.as_bytes()).map_err(|source| DurationStoreError::Write {
            path: self.path.clone(),
            source,
        })
    }
}

/// The duration cache could not be loaded or saved. Every variant names the file.
#[derive(Debug, thiserror::Error)]
pub enum DurationStoreError {
    /// The file exists but cannot be read.
    #[error("cannot read duration cache {}", path.display())]
    Read {
        /// The cache file.
        path: PathBuf,
        /// The I/O error.
        source: io::Error,
    },
    /// The file cannot be written.
    #[error("cannot save duration cache {}", path.display())]
    Write {
        /// The cache file.
        path: PathBuf,
        /// The I/O error.
        source: io::Error,
    },
    /// The file is not a cache this version can use.
    #[error("cannot use duration cache {}", path.display())]
    Format {
        /// The cache file.
        path: PathBuf,
        /// What is wrong with it.
        source: CacheFormatError,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::duration::{Cached, TrackDuration};

    #[test]
    fn no_cache_file_is_an_empty_cache() {
        let dir = tempfile::tempdir().unwrap();
        let store = JsonDurationStore::new(dir.path().join("durations.json"));
        assert_eq!(store.load().unwrap(), DurationCache::default());
    }

    #[test]
    fn a_saved_cache_loads_back() {
        let dir = tempfile::tempdir().unwrap();
        let store = JsonDurationStore::new(dir.path().join("durations.json"));
        let mut cache = DurationCache::default();
        cache.record("/a.mp3".into(), None, Some(TrackDuration::from_secs(220)));
        store.save(&cache).unwrap();
        assert_eq!(
            store.load().unwrap().get("/a.mp3".as_ref(), None),
            Cached::Read(Some(TrackDuration::from_secs(220)))
        );
    }
}
