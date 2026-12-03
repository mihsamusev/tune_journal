//! Filesystem scanner: stage folder → project folders → sets and marker.
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "S3: vault scanner adapter"
)]

use std::fs::{self, DirEntry};
use std::io;
use std::path::Path;
use std::time::SystemTime;

use jiff::Timestamp;

use super::{MARKER_FILE, ProjectScanner, Scan, ScanProblem};
use crate::domain::category::{Category, Layout};
use crate::domain::ids::ProjectId;
use crate::domain::project::ScannedProject;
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
                    Ok(entry) => match inspect(&entry, category) {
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
fn inspect(entry: &DirEntry, category: Category) -> Result<Option<ScannedProject>, ScanProblem> {
    let path = entry.path();
    let file_type = entry
        .file_type()
        .map_err(|source| io_problem("cannot read", &path, source))?;
    if !file_type.is_dir() {
        return Ok(None);
    }
    let Some(sets) = find_sets(&path)? else {
        return Ok(None);
    };
    let id = read_or_create_marker(&path)?;
    Ok(Some(ScannedProject {
        id,
        folder_name: entry.file_name().to_string_lossy().into_owned(),
        path,
        category,
        // E4: a time jiff cannot represent shows as "no date" rather than hiding the project.
        last_edited: sets
            .newest
            .and_then(|modified| Timestamp::try_from(modified).ok()),
    }))
}

/// A folder's top-level `.als` files, summarised.
#[derive(Debug)]
struct Sets {
    /// Newest modification time, if the filesystem reports one.
    newest: Option<SystemTime>,
}

/// `None` if the folder holds no top-level `.als`.
fn find_sets(folder: &Path) -> Result<Option<Sets>, ScanProblem> {
    let entries =
        fs::read_dir(folder).map_err(|source| io_problem("cannot read folder", folder, source))?;
    let mut sets: Option<Sets> = None;
    for entry in entries {
        let entry = entry.map_err(|source| io_problem("cannot read folder", folder, source))?;
        let path = entry.path();
        let is_set = path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("als"));
        if !is_set {
            continue;
        }
        let metadata = entry
            .metadata()
            .map_err(|source| io_problem("cannot read", &path, source))?;
        if !metadata.is_file() {
            continue;
        }
        // E4: a filesystem without mtimes still lists the project, just undated.
        let modified = metadata.modified().ok();
        let newest = sets.and_then(|sets| sets.newest).max(modified);
        sets = Some(Sets { newest });
    }
    Ok(sets)
}

fn read_or_create_marker(folder: &Path) -> Result<ProjectId, ScanProblem> {
    let path = folder.join(MARKER_FILE);
    match fs::read_to_string(&path) {
        Ok(text) if !text.trim().is_empty() => {
            ProjectId::parse(&text).map_err(|source| ScanProblem::InvalidMarker { path, source })
        }
        Ok(_) => create_marker(&path),
        Err(error) if error.kind() == io::ErrorKind::NotFound => create_marker(&path),
        Err(source) => Err(io_problem("cannot read marker", &path, source)),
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
        for stage in ["wip", "done", "out"] {
            fs::create_dir(dir.path().join(stage)).unwrap();
        }
        let layout = Layout::new(
            dir.path().to_owned(),
            &[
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
        add_file(
            &vault,
            "wip/a Project/.ableton-timer-id",
            &format!("{ID}\n"),
        );
        let scan = FsScanner.scan(&vault.layout);
        assert_eq!(scan.projects[0].id, ProjectId::parse(ID).unwrap());
    }

    #[test]
    #[expect(clippy::disallowed_methods, reason = "X3: reads fixture in tempdir")]
    fn missing_marker_is_created_once_and_then_reused() {
        let vault = vault();
        add_file(&vault, "wip/a Project/a.als", "");
        let first = FsScanner.scan(&vault.layout).projects[0].id;
        let marker = vault.dir.path().join("wip/a Project/.ableton-timer-id");
        assert_eq!(fs::read_to_string(marker).unwrap(), format!("{first}\n"));
        assert_eq!(FsScanner.scan(&vault.layout).projects[0].id, first);
    }

    #[test]
    fn last_edited_is_the_newest_set() {
        let vault = vault();
        let older = add_file(&vault, "wip/a Project/old.als", "");
        let newer = add_file(&vault, "wip/a Project/new.als", "");
        let set_mtime = |path: &Path, second: u64| {
            let time = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(second);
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
        assert_eq!(
            scan.projects[0].last_edited,
            Some(Timestamp::from_second(2_000).unwrap())
        );
    }

    #[test]
    fn invalid_marker_skips_that_project_and_keeps_scanning() {
        let vault = vault();
        add_file(&vault, "wip/a Project/a.als", "");
        add_file(&vault, "wip/a Project/.ableton-timer-id", "garbage");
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
}
