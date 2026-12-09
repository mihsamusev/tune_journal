//! Filesystem scanner: stage folder → project folders → sets and marker.
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "S3: vault scanner adapter"
)]

use std::fs::{self, DirEntry};
use std::io;
use std::path::{Path, PathBuf};

use jiff::Timestamp;

use super::{MARKER_FILE, OLD_MARKER_FILE, ProjectScanner, Scan, ScanProblem};
use crate::domain::bounce::{Bounce, BouncePattern, bounce_version};
use crate::domain::category::{Category, Layout};
use crate::domain::ids::ProjectId;
use crate::domain::project::{ScannedProject, SetFile};
use crate::store::atomic::write_atomic_in_existing_folder;

/// Scans the real filesystem.
#[derive(Debug, Clone, Copy, Default)]
pub struct FsScanner;

impl ProjectScanner for FsScanner {
    fn scan(&self, layout: &Layout) -> Scan {
        let mut scan = Scan::default();
        for (category, stage) in layout.stage_paths() {
            let entries = match fs::read_dir(&stage) {
                Ok(entries) => entries,
                Err(source) => {
                    scan.problems
                        .push(io_problem("cannot read stage folder", &stage, source));
                    continue;
                }
            };
            for entry in entries {
                match entry.map_err(|source| io_problem("cannot read stage folder", &stage, source))
                {
                    Ok(entry) => match inspect(&entry, category, layout.bounce_patterns()) {
                        Ok(Some(project)) => scan.projects.push(project),
                        Ok(None) => {}
                        Err(problem) => scan.problems.push(problem),
                    },
                    Err(problem) => scan.problems.push(problem),
                }
            }
        }
        scan
    }
}

/// A project if `entry` is a folder with at least one top-level `.als`; `Backup/` is never entered.
fn inspect(
    entry: &DirEntry,
    category: Category,
    patterns: &[BouncePattern],
) -> Result<Option<ScannedProject>, ScanProblem> {
    let path = entry.path();
    let file_type = entry
        .file_type()
        .map_err(|source| io_problem("cannot read", &path, source))?;
    if !file_type.is_dir() {
        return Ok(None);
    }
    let contents = read_contents(&path, patterns)?;
    if contents.sets.is_empty() {
        return Ok(None);
    }
    let id = read_or_create_marker(&path)?;
    Ok(Some(ScannedProject {
        id,
        folder_name: entry.file_name().to_string_lossy().into_owned(),
        path,
        category,
        sets: contents.sets,
        bounces: contents.bounces,
    }))
}

/// A project folder's top-level sets and bounces.
#[derive(Debug, Default)]
struct Contents {
    sets: Vec<SetFile>,
    bounces: Vec<Bounce>,
}

/// Reads the top level of `folder` once, keeping `.als` files and files that follow a pattern.
fn read_contents(folder: &Path, patterns: &[BouncePattern]) -> Result<Contents, ScanProblem> {
    let entries =
        fs::read_dir(folder).map_err(|source| io_problem("cannot read folder", folder, source))?;
    let mut contents = Contents::default();
    for entry in entries {
        let entry = entry.map_err(|source| io_problem("cannot read folder", folder, source))?;
        // A name that is not UTF-8 (possible on Linux, not on APFS) could not be opened again from
        // its display form, so it is not listed.
        let Ok(file_name) = entry.file_name().into_string() else {
            continue;
        };
        let is_set = Path::new(&file_name)
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("als"));
        // A set is never a bounce, whatever the patterns say: the project must keep its sets.
        let version = if is_set {
            None
        } else {
            bounce_version(patterns, &file_name)
        };
        if !is_set && version.is_none() {
            continue;
        }
        let path = entry.path();
        let metadata = match entry.metadata() {
            Ok(metadata) => metadata,
            // Deleted or renamed since it was listed (e.g. Live finishing an export): skip it rather
            // than drop the whole project from this scan.
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(source) => return Err(io_problem("cannot read", &path, source)),
        };
        if !metadata.is_file() {
            continue;
        }
        // E4: a filesystem without mtimes (or one jiff cannot represent) still lists the file,
        // just undated.
        let modified = metadata
            .modified()
            .ok()
            .and_then(|modified| Timestamp::try_from(modified).ok());
        if let Some(version) = version {
            contents.bounces.push(Bounce {
                file_name,
                version,
                modified,
            });
        } else {
            contents.sets.push(SetFile {
                file_name,
                modified,
            });
        }
    }
    Ok(contents)
}

fn read_or_create_marker(folder: &Path) -> Result<ProjectId, ScanProblem> {
    let (path, old) = marker_path(folder)?;
    match fs::read_to_string(&path) {
        Ok(text) if !text.trim().is_empty() => {
            ProjectId::parse(&text).map_err(|source| ScanProblem::InvalidMarker { path, source })
        }
        // A new marker is never written under the earlier name.
        Ok(_) if !old => create_marker(&path),
        Err(error) if !old && error.kind() == io::ErrorKind::NotFound => create_marker(&path),
        Ok(_) => Err(io_problem(
            "empty marker",
            &path,
            io::Error::from(io::ErrorKind::InvalidData),
        )),
        Err(source) => Err(io_problem("cannot read marker", &path, source)),
    }
}

/// The file holding the folder's ID, and whether it is under the marker's earlier name. A folder with
/// only the earlier name has it renamed, so the ID (and the time and notes tied to it) stays; when
/// the folder cannot be written (a locked drive), the ID is read where it is. With both names, the
/// current one counts and the old one is left alone.
fn marker_path(folder: &Path) -> Result<(PathBuf, bool), ScanProblem> {
    let marker = folder.join(MARKER_FILE);
    let old = folder.join(OLD_MARKER_FILE);
    if marker.symlink_metadata().is_ok() || old.symlink_metadata().is_err() {
        return Ok((marker, false));
    }
    match fs::rename(&old, &marker) {
        Ok(()) => Ok((marker, false)),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem
            ) =>
        {
            Ok((old, true))
        }
        // Another instance scanning the same vault renamed it first.
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok((marker, false)),
        Err(source) => Err(io_problem("cannot rename marker", &old, source)),
    }
}

fn create_marker(path: &Path) -> Result<ProjectId, ScanProblem> {
    let id = ProjectId::random();
    write_atomic_in_existing_folder(path, format!("{id}\n").as_bytes())
        .map_err(|source| io_problem("cannot write marker", path, source))?;
    Ok(id)
}

fn io_problem(action: &'static str, path: &Path, source: io::Error) -> ScanProblem {
    ScanProblem::Io {
        action,
        path: path.to_owned(),
        source,
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    const ID: &str = "3f2a0c1e-8b7d-4e6f-9a0b-1c2d3e4f5a6b";

    struct Vault {
        dir: tempfile::TempDir,
        layout: Layout,
    }

    fn vault() -> Vault {
        let dir = tempfile::tempdir().unwrap();
        for stage in ["raw", "wip", "done", "out"] {
            fs::create_dir(dir.path().join(stage)).unwrap();
        }
        let layout = Layout::new(
            dir.path().to_owned(),
            &[
                (Category::RawIdeas, vec!["raw".to_owned()]),
                (Category::InProgress, vec!["wip".to_owned()]),
                (Category::Done, vec!["done".to_owned()]),
                (Category::Released, vec!["out".to_owned()]),
            ],
        )
        .unwrap();
        Vault { dir, layout }
    }

    #[expect(clippy::disallowed_methods, reason = "X3: fixture in tempdir")]
    fn add_file(vault: &Vault, relative: &str, content: &str) -> PathBuf {
        let path = vault.dir.path().join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, content).unwrap();
        path
    }

    fn names(scan: &Scan) -> Vec<(String, Category)> {
        let mut names: Vec<_> = scan
            .projects
            .iter()
            .map(|p| (p.folder_name.clone(), p.category))
            .collect();
        names.sort();
        names
    }

    #[test]
    fn finds_folders_with_a_top_level_set_in_each_category() {
        let vault = vault();
        add_file(&vault, "wip/a Project/a.als", "");
        add_file(&vault, "out/b Project/B.ALS", "");
        add_file(&vault, "wip/only backup/Backup/x.als", "");
        add_file(&vault, "wip/no sets/song.mp3", "");
        add_file(&vault, "wip/loose.als", "");
        let scan = FsScanner.scan(&vault.layout);
        assert_eq!(
            names(&scan),
            [
                ("a Project".to_owned(), Category::InProgress),
                ("b Project".to_owned(), Category::Released)
            ]
        );
        assert_eq!(scan.problems.len(), 0, "{:?}", scan.problems);
    }

    #[test]
    fn existing_marker_is_reused() {
        let vault = vault();
        add_file(&vault, "wip/a Project/a.als", "");
        add_file(&vault, "wip/a Project/.tune_journal-id", &format!("{ID}\n"));
        let scan = FsScanner.scan(&vault.layout);
        assert_eq!(scan.projects[0].id, ProjectId::parse(ID).unwrap());
    }

    #[test]
    #[expect(clippy::disallowed_methods, reason = "X3: reads fixture in tempdir")]
    fn missing_marker_is_created_once_and_then_reused() {
        let vault = vault();
        add_file(&vault, "wip/a Project/a.als", "");
        let first = FsScanner.scan(&vault.layout).projects[0].id;
        let marker = vault.dir.path().join("wip/a Project/.tune_journal-id");
        assert_eq!(fs::read_to_string(marker).unwrap(), format!("{first}\n"));
        assert_eq!(FsScanner.scan(&vault.layout).projects[0].id, first);
    }

    #[test]
    #[expect(clippy::disallowed_methods, reason = "X3: reads fixture in tempdir")]
    fn a_marker_under_its_old_name_is_renamed_and_keeps_its_id() {
        let vault = vault();
        add_file(&vault, "wip/a Project/a.als", "");
        add_file(
            &vault,
            "wip/a Project/.ableton-timer-id",
            &format!("{ID}\n"),
        );
        let scan = FsScanner.scan(&vault.layout);
        assert_eq!(scan.projects[0].id, ProjectId::parse(ID).unwrap());
        let folder = vault.dir.path().join("wip/a Project");
        assert!(!folder.join(".ableton-timer-id").exists());
        assert_eq!(
            fs::read_to_string(folder.join(".tune_journal-id")).unwrap(),
            format!("{ID}\n")
        );
    }

    /// Regression: a folder that cannot be written (a locked drive, mode 0555) could not have its
    /// old marker renamed, and the project dropped out of the scan.
    #[test]
    #[cfg(unix)]
    #[expect(clippy::disallowed_methods, reason = "X3: fixture in tempdir")]
    fn an_old_marker_that_cannot_be_renamed_is_read_where_it_is() {
        use std::os::unix::fs::PermissionsExt;
        let vault = vault();
        add_file(&vault, "wip/a Project/a.als", "");
        add_file(
            &vault,
            "wip/a Project/.ableton-timer-id",
            &format!("{ID}\n"),
        );
        let folder = vault.dir.path().join("wip/a Project");
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o555)).unwrap();
        let scan = FsScanner.scan(&vault.layout);
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(scan.problems.len(), 0, "{:?}", scan.problems);
        assert_eq!(scan.projects[0].id, ProjectId::parse(ID).unwrap());
        assert!(!folder.join(".tune_journal-id").exists(), "nothing written");
    }

    /// Regression: two instances on one vault (a trial copy next to the app) both saw only the old
    /// marker; the second rename found it gone, and that scan dropped the project.
    #[test]
    fn two_scans_renaming_the_same_old_marker_both_list_the_project() {
        for _ in 0..300 {
            let vault = vault();
            add_file(&vault, "wip/a Project/a.als", "");
            add_file(
                &vault,
                "wip/a Project/.ableton-timer-id",
                &format!("{ID}\n"),
            );
            let barrier = std::sync::Barrier::new(2);
            let scans: Vec<Scan> = std::thread::scope(|scope| {
                let scan = || {
                    barrier.wait();
                    FsScanner.scan(&vault.layout)
                };
                let first = scope.spawn(scan);
                let second = scope.spawn(scan);
                vec![first.join().unwrap(), second.join().unwrap()]
            });
            for scan in scans {
                assert_eq!(scan.problems.len(), 0, "{:?}", scan.problems);
                assert_eq!(scan.projects[0].id, ProjectId::parse(ID).unwrap());
            }
        }
    }

    #[test]
    #[expect(clippy::disallowed_methods, reason = "X3: reads fixture in tempdir")]
    fn with_both_markers_the_current_one_counts() {
        let vault = vault();
        add_file(&vault, "wip/a Project/a.als", "");
        add_file(&vault, "wip/a Project/.tune_journal-id", &format!("{ID}\n"));
        add_file(
            &vault,
            "wip/a Project/.ableton-timer-id",
            "00000000-0000-0000-0000-000000000001\n",
        );
        let scan = FsScanner.scan(&vault.layout);
        assert_eq!(scan.projects[0].id, ProjectId::parse(ID).unwrap());
        assert!(
            vault
                .dir
                .path()
                .join("wip/a Project/.ableton-timer-id")
                .exists()
        );
    }

    #[test]
    fn sets_are_listed_with_their_modification_times() {
        let vault = vault();
        let older = add_file(&vault, "wip/a Project/old.als", "");
        let newer = add_file(&vault, "wip/a Project/new.als", "");
        let set_mtime = |path: &Path, second: u64| {
            let time = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(second);
            fs::File::options()
                .write(true)
                .open(path)
                .unwrap()
                .set_modified(time)
                .unwrap();
        };
        set_mtime(&older, 1_000);
        set_mtime(&newer, 2_000);
        let scan = FsScanner.scan(&vault.layout);
        let mut sets: Vec<_> = scan.projects[0]
            .sets
            .iter()
            .map(|set| (set.file_name.as_str(), set.modified))
            .collect();
        sets.sort();
        let at = |second| Some(Timestamp::from_second(second).unwrap());
        assert_eq!(sets, [("new.als", at(2_000)), ("old.als", at(1_000))]);
    }

    #[test]
    fn invalid_marker_skips_that_project_and_keeps_scanning() {
        let vault = vault();
        add_file(&vault, "wip/a Project/a.als", "");
        add_file(&vault, "wip/a Project/.tune_journal-id", "garbage");
        add_file(&vault, "wip/b Project/b.als", "");
        let scan = FsScanner.scan(&vault.layout);
        assert_eq!(
            names(&scan),
            [("b Project".to_owned(), Category::InProgress)]
        );
        assert!(matches!(
            scan.problems.as_slice(),
            [ScanProblem::InvalidMarker { .. }]
        ));
    }

    #[test]
    fn top_level_files_following_a_pattern_are_bounces() {
        let vault = vault();
        add_file(&vault, "wip/a Project/a.als", "");
        add_file(&vault, "wip/a Project/a v2.mp3", "");
        add_file(&vault, "wip/a Project/a_v3.MP3", "");
        add_file(&vault, "wip/a Project/a.mp3", "");
        add_file(&vault, "wip/a Project/stems/a v9.mp3", "");
        add_file(&vault, "wip/a Project/folder v4.mp3/x", "");
        let scan = FsScanner.scan(&vault.layout);
        let mut bounces: Vec<_> = scan.projects[0]
            .bounces
            .iter()
            .map(|b| (b.file_name.as_str(), b.version))
            .collect();
        bounces.sort_unstable();
        assert_eq!(bounces, [("a v2.mp3", 2), ("a_v3.MP3", 3)]);
    }

    #[test]
    fn a_folder_with_bounces_but_no_set_is_not_a_project() {
        let vault = vault();
        add_file(&vault, "wip/renders/a v2.mp3", "");
        assert_eq!(FsScanner.scan(&vault.layout).projects.len(), 0);
    }

    #[test]
    fn a_set_matching_a_bounce_pattern_stays_a_set() {
        let mut vault = vault();
        let pattern = BouncePattern::parse("{name} v{version}.als").unwrap();
        vault.layout = vault.layout.with_bounce_patterns(vec![pattern]);
        add_file(&vault, "wip/a Project/a v2.als", "");
        let scan = FsScanner.scan(&vault.layout);
        let project = &scan.projects[0];
        assert_eq!(project.sets[0].file_name, "a v2.als");
        assert_eq!(project.bounces, []);
    }
}
