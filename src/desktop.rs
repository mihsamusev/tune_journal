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
#[derive(Debug, Clone)]
pub struct SystemLauncher {
    /// The program given the folder; replaced by a stand-in script in tests.
    program: PathBuf,
}

impl Default for SystemLauncher {
    fn default() -> Self {
        let program = if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        Self {
            program: program.into(),
        }
    }
}

impl Launcher for SystemLauncher {
    fn open_folder(&self, folder: &Path) -> Result<(), OpenError> {
        let error = |source| OpenError {
            folder: folder.to_owned(),
            source,
        };
        // The folder is one argument, never parsed by a shell: names with spaces arrive whole.
        let status = Command::new(&self.program)
            .arg(folder)
            .status()
            .map_err(error)?;
        if status.success() {
            Ok(())
        } else {
            Err(error(io::Error::other(format!(
                "{} exited with {status}",
                self.program.display()
            ))))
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

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "S3: tests of the launcher adapter write stand-in scripts"
)]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    /// A launcher whose program is a shell script with `body`, in `dir`.
    fn stand_in(dir: &Path, body: &str) -> SystemLauncher {
        let program = dir.join("open");
        fs::write(&program, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        SystemLauncher { program }
    }

    #[test]
    fn the_folder_is_passed_as_one_argument_even_with_spaces() {
        let dir = tempfile::tempdir().unwrap();
        let args = dir.path().join("args");
        let launcher = stand_in(
            dir.path(),
            &format!(r#"printf '%s\n' "$#" "$@" > '{}'"#, args.display()),
        );
        launcher
            .open_folder(Path::new("/vault/__in_progress/orc clouds Project"))
            .unwrap();
        assert_eq!(
            fs::read_to_string(&args).unwrap(),
            "1\n/vault/__in_progress/orc clouds Project\n"
        );
    }

    #[test]
    fn a_failing_program_is_reported_with_its_exit_status() {
        let dir = tempfile::tempdir().unwrap();
        let launcher = stand_in(dir.path(), "exit 3");
        let error = launcher.open_folder(Path::new("/vault/gone")).unwrap_err();
        assert_eq!(error.folder, Path::new("/vault/gone"));
        assert!(
            error.source.to_string().ends_with("exit status: 3"),
            "{}",
            error.source
        );
    }

    #[test]
    fn a_missing_program_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        let launcher = SystemLauncher {
            program: dir.path().join("no such program"),
        };
        let error = launcher.open_folder(dir.path()).unwrap_err();
        assert_eq!(error.source.kind(), io::ErrorKind::NotFound);
    }

    /// The real thing: `open` shows the folder in a Finder window. Opens a window and needs the
    /// Automation permission for Finder, so it is opt-in: `cargo test -- --ignored`.
    #[test]
    #[cfg(target_os = "macos")]
    #[ignore = "opens a Finder window; run with `cargo test -- --ignored`"]
    fn finder_shows_the_opened_folder() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("orc clouds Project");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("orc clouds.als"), "").unwrap();
        SystemLauncher::default().open_folder(&folder).unwrap();

        // Waits up to 5 s for Finder's window on the folder, closes it and says whether it came.
        let script = r#"
            on run argv
                set wanted to POSIX path of ((POSIX file (item 1 of argv)) as alias)
                tell application "Finder"
                    repeat 50 times
                        -- By index with `get`: a `repeat with w in` reference cannot be
                        -- coerced to an alias.
                        repeat with i from 1 to (count Finder windows)
                            -- Windows like Recents or AirDrop have no folder; skip them.
                            try
                                set shown to (get target of Finder window i) as alias
                                if POSIX path of shown is wanted then
                                    close Finder window i
                                    return "shown"
                                end if
                            end try
                        end repeat
                        delay 0.1
                    end repeat
                end tell
                return "not shown"
            end run"#;
        let output = Command::new("osascript")
            .args(["-e", script])
            .arg(&folder)
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&output.stdout).trim(),
            "shown",
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
