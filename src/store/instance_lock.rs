//! One running copy per journal (design 6.5): two would each save their own journal over the other's.
//!
//! The lock is an OS file lock, not the file's existence: the OS releases it when the process ends,
//! even on a crash, so there is never a stale lock to delete by hand.
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "S3: instance lock adapter; the lock file holds no data, so it is not written atomically"
)]

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io;
use std::path::{Path, PathBuf};

/// Held for as long as the app runs; dropping it lets another copy start.
#[derive(Debug)]
pub struct InstanceLock {
    _file: File,
}

impl InstanceLock {
    /// Takes the lock at `path`, creating the file (and its folder) if needed.
    pub fn acquire(path: &Path) -> Result<Self, LockError> {
        let io_error = |source| LockError::Io {
            path: path.to_owned(),
            source,
        };
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).map_err(io_error)?;
        }
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path)
            .map_err(io_error)?;
        match file.try_lock() {
            Ok(()) => Ok(Self { _file: file }),
            Err(TryLockError::WouldBlock) => Err(LockError::AlreadyRunning),
            Err(TryLockError::Error(source)) => Err(io_error(source)),
        }
    }
}

/// The app cannot take its lock.
#[derive(Debug, thiserror::Error)]
pub enum LockError {
    /// Another copy holds it.
    #[error("tune_journal is already running with this journal; switch to that window instead")]
    AlreadyRunning,
    /// The lock file cannot be created or locked.
    #[error("cannot lock {}", path.display())]
    Io {
        /// The lock file.
        path: PathBuf,
        /// The I/O error.
        source: io::Error,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lock_is_free_again_once_the_first_copy_ends() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lock");
        drop(InstanceLock::acquire(&path).unwrap());
        InstanceLock::acquire(&path).unwrap();
    }

    #[test]
    fn the_lock_folder_is_created_on_first_run() {
        let dir = tempfile::tempdir().unwrap();
        InstanceLock::acquire(&dir.path().join("not_yet/lock")).unwrap();
    }

    #[test]
    fn an_unusable_lock_path_is_an_error_not_a_refusal() {
        let dir = tempfile::tempdir().unwrap();
        // A folder where the lock file should be: it cannot be opened for writing.
        fs::create_dir(dir.path().join("lock")).unwrap();
        let error = InstanceLock::acquire(&dir.path().join("lock")).unwrap_err();
        assert!(matches!(error, LockError::Io { .. }), "{error}");
    }
}
