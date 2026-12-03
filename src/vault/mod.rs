//! The project vault on disk: finding projects and their markers (design 7).

mod scan;

use std::path::PathBuf;

pub use scan::FsScanner;

use crate::domain::category::Layout;
use crate::domain::ids::InvalidProjectId;
use crate::domain::project::ScannedProject;

/// Name of the hidden file holding a project's ID, shared with `ableton-timer`.
pub const MARKER_FILE: &str = ".ableton-timer-id";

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
    #[error("{action} {}: {source}", path.display())]
    Io {
        /// What was being done, e.g. "cannot read folder".
        action: &'static str,
        /// The path involved.
        path: PathBuf,
        /// The I/O error.
        source: std::io::Error,
    },
    /// A marker file does not hold a UUID.
    #[error("marker {}: {source}", path.display())]
    InvalidMarker {
        /// The marker file.
        path: PathBuf,
        /// What it holds instead.
        source: InvalidProjectId,
    },
}
