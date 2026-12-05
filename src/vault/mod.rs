//! The project vault on disk: finding projects and their markers (design 7).

mod mover;
mod scan;

use std::path::{Path, PathBuf};

pub use mover::FsMover;
pub use scan::FsScanner;

use crate::domain::category::Layout;
use crate::domain::ids::InvalidProjectId;
use crate::domain::project::ScannedProject;

/// Name of the hidden file holding a project's ID.
const MARKER_FILE: &str = ".tune_journal-id";

/// The marker's earlier name. A folder holding only this one has it renamed on scan, keeping the ID.
const OLD_MARKER_FILE: &str = ".ableton-timer-id";

/// Finds projects. A trait so the controller can be tested without a vault (S3).
pub trait ProjectScanner {
    /// Scans every stage folder of `layout`. A problem with one folder or project is reported and the
    /// rest of the scan goes on.
    fn scan(&self, layout: &Layout) -> Scan;
}

/// What a scan found.
#[derive(Debug, Default)]
pub struct Scan {
    /// Every project found.
    pub projects: Vec<ScannedProject>,
    /// Folders that could not be scanned, each skipped.
    pub problems: Vec<ScanProblem>,
}

/// A folder the scan had to skip. Each names the path.
#[derive(Debug, thiserror::Error)]
pub enum ScanProblem {
    /// A folder or file could not be read, or a marker could not be written.
    #[error("{action} {}", path.display())]
    Io {
        /// What was being done, e.g. "cannot read folder".
        action: &'static str,
        /// The path involved.
        path: PathBuf,
        /// The I/O error.
        source: std::io::Error,
    },
    /// A marker file does not hold a UUID.
    #[error("marker {}", path.display())]
    InvalidMarker {
        /// The marker file.
        path: PathBuf,
        /// What it holds instead.
        source: InvalidProjectId,
    },
}

/// Moves project folders. A trait so the controller can be tested without a vault (S3).
pub trait FolderMover {
    /// Renames folder `from` to `to` (a move or a rename), refusing when `to` exists.
    fn move_folder(&self, from: &Path, to: &Path) -> Result<(), MoveError>;
}

/// A folder that was not moved. Nothing changed on disk.
#[derive(Debug, thiserror::Error)]
pub enum MoveError {
    /// Something is already there.
    #[error("{} already exists", .0.display())]
    Exists(PathBuf),
    /// The destination is on another disk; moving would mean copying.
    #[error("{} is on another disk, and moving across disks is not supported", .0.display())]
    OtherVolume(PathBuf),
    /// Reading or renaming failed.
    #[error("{action} {}", path.display())]
    Io {
        /// What was being done, e.g. "cannot move it to".
        action: &'static str,
        /// The path involved.
        path: PathBuf,
        /// The I/O error.
        source: std::io::Error,
    },
}
