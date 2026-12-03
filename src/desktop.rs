//! Hands things to the desktop: opening a folder in the file manager (Finder on macOS). Behind a
//! trait so the controller is tested without launching anything (S3).

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Hands files and folders to other apps. Only folders so far; opening sets comes with milestone 3.
pub trait Launcher {
    /// Shows the contents of `folder` in a file manager window.
    fn open_folder(&self, folder: &Path) -> Result<(), OpenError>;
}

/// The operating system's file manager: `open` on macOS, `xdg-open` elsewhere.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemLauncher;

impl Launcher for SystemLauncher {
    fn open_folder(&self, folder: &Path) -> Result<(), OpenError> {
        let program = if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        let status = Command::new(program)
            .arg(folder)
            .status()
            .map_err(|source| OpenError {
                folder: folder.to_owned(),
                source,
            })?;
        if status.success() {
            Ok(())
        } else {
            Err(OpenError {
                folder: folder.to_owned(),
                source: io::Error::other(format!("{program} exited with {status}")),
            })
        }
    }
}

/// A folder could not be opened (e.g. it was moved meanwhile).
#[derive(Debug, thiserror::Error)]
#[error("cannot open folder {}", folder.display())]
pub struct OpenError {
    /// The folder.
    pub folder: PathBuf,
    /// Why.
    pub source: io::Error,
}
