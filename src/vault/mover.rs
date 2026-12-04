//! Moves and renames project folders (design 7): one `rename`, never replacing what is there.
#![expect(clippy::disallowed_methods, reason = "S3: vault folder mover adapter")]

use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use super::{FolderMover, MoveError};

/// Moves folders on the real filesystem.
#[derive(Debug, Clone, Copy, Default)]
pub struct FsMover;

impl FolderMover for FsMover {
    fn move_folder(&self, from: &Path, to: &Path) -> Result<(), MoveError> {
        let source = fs::symlink_metadata(from).map_err(|source| MoveError::Io {
            action: "cannot read",
            path: from.to_owned(),
            source,
        })?;
        match fs::symlink_metadata(to) {
            // On a case-insensitive disk a change of case finds the folder itself; that may go on.
            Ok(existing) if existing.dev() == source.dev() && existing.ino() == source.ino() => {}
            Ok(_) => return Err(MoveError::Exists(to.to_owned())),
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(source) => {
                return Err(MoveError::Io {
                    action: "cannot check",
                    path: to.to_owned(),
                    source,
                });
            }
        }
        fs::rename(from, to).map_err(|source| rename_error(to, source))
    }
}

/// Why renaming to `to` failed: another disk (`EXDEV`), or any other I/O error with the path.
fn rename_error(to: &Path, source: std::io::Error) -> MoveError {
    if source.kind() == ErrorKind::CrossesDevices {
        MoveError::OtherVolume(to.to_owned())
    } else {
        MoveError::Io {
            action: "cannot move it to",
            path: to.to_owned(),
            source,
        }
    }
}

#[cfg(test)]
#[expect(clippy::disallowed_methods, reason = "X3: fixture in tempdir")]
mod tests {
    use super::*;

    /// A project folder with a set in `stage`, and an empty `other` stage folder.
    fn vault() -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("wip/orc Project");
        fs::create_dir_all(&project).unwrap();
        fs::write(project.join("orc.als"), "set").unwrap();
        fs::create_dir_all(dir.path().join("done")).unwrap();
        (dir, project)
    }

    #[test]
    fn the_folder_moves_with_everything_in_it() {
        let (dir, project) = vault();
        let to = dir.path().join("done/orc Project");
        FsMover.move_folder(&project, &to).unwrap();
        assert_eq!(fs::read_to_string(to.join("orc.als")).unwrap(), "set");
        assert!(!project.try_exists().unwrap(), "gone from where it was");
    }

    #[test]
    fn nothing_there_is_replaced_not_even_an_empty_folder() {
        let (dir, project) = vault();
        let cases = [
            ("done/full", true),
            ("done/empty", false),
            ("done/file", false),
        ];
        for (name, full) in cases {
            let to = dir.path().join(name);
            if name.ends_with("file") {
                fs::write(&to, "x").unwrap();
            } else {
                fs::create_dir_all(&to).unwrap();
                if full {
                    fs::write(to.join("keep"), "x").unwrap();
                }
            }
            let moved = FsMover.move_folder(&project, &to);
            assert!(
                matches!(&moved, Err(MoveError::Exists(path)) if *path == to),
                "{moved:?}"
            );
            assert!(
                project.join("orc.als").try_exists().unwrap(),
                "still in place"
            );
        }
    }

    #[test]
    fn a_move_to_another_disk_says_so() {
        let to = Path::new("/Volumes/other/done/orc Project");
        let error = rename_error(to, std::io::Error::from(ErrorKind::CrossesDevices));
        assert!(
            matches!(&error, MoveError::OtherVolume(path) if path == to),
            "{error:?}"
        );
    }

    /// Only a case-insensitive disk (the Mac's default) finds the folder itself at the new name; on
    /// a case-sensitive one the rename is plain, so this runs on macOS only.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_change_of_case_renames_the_folder() {
        let (_dir, project) = vault();
        let to = project.with_file_name("ORC Project");
        FsMover.move_folder(&project, &to).unwrap();
        let names: Vec<_> = fs::read_dir(project.parent().unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names, ["ORC Project"]);
    }

    #[test]
    fn a_missing_folder_names_the_path() {
        let (dir, _project) = vault();
        let gone = dir.path().join("wip/gone Project");
        let moved = FsMover.move_folder(&gone, &dir.path().join("done/gone Project"));
        assert!(
            matches!(&moved, Err(MoveError::Io { path, .. }) if *path == gone),
            "{moved:?}"
        );
    }
}
