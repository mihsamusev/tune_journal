//! Projects as the list shows them: scan results joined with the journal.

use std::collections::HashMap;
use std::path::PathBuf;

use jiff::Timestamp;

use super::category::Category;
use super::ids::{ProjectId, Seconds};
use super::journal::Journal;

/// A project folder found by a scan, before the journal is consulted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScannedProject {
    /// From the folder's marker file.
    pub id: ProjectId,
    /// The folder's name on disk.
    pub folder_name: String,
    /// The folder's full path.
    pub path: PathBuf,
    /// Category of the stage folder it was found in.
    pub category: Category,
    /// Newest modification time among the folder's top-level `.als` files.
    pub last_edited: Option<Timestamp>,
}

/// A project ready for display.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    /// Its identity.
    pub id: ProjectId,
    /// Folder name without Ableton's ` Project` suffix.
    pub name: String,
    /// The folder's full path.
    pub path: PathBuf,
    /// Its current category.
    pub category: Category,
    /// Newest `.als` modification time.
    pub last_edited: Option<Timestamp>,
    /// Total time spent, from the journal.
    pub time_spent: Seconds,
    /// Something that needs the user's attention, if any.
    pub issue: Option<ProjectIssue>,
}

/// A problem with a project the user has to fix on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectIssue {
    /// Another folder carries the same marker (a copied project). Its time is shared until one marker
    /// is deleted.
    DuplicateId {
        /// The other folder with this ID.
        other: PathBuf,
    },
}

/// Joins scan results with recorded time and flags folders that share an ID.
pub fn assemble(scanned: Vec<ScannedProject>, journal: &Journal) -> Vec<Project> {
    let mut paths_by_id: HashMap<ProjectId, Vec<PathBuf>> = HashMap::new();
    for project in &scanned {
        paths_by_id
            .entry(project.id)
            .or_default()
            .push(project.path.clone());
    }
    scanned
        .into_iter()
        .map(|project| {
            let issue = paths_by_id
                .get(&project.id)
                .and_then(|paths| paths.iter().find(|path| **path != project.path))
                .map(|other| ProjectIssue::DuplicateId {
                    other: other.clone(),
                });
            Project {
                id: project.id,
                name: display_name(&project.folder_name).to_owned(),
                time_spent: journal.time_spent(project.id),
                path: project.path,
                category: project.category,
                last_edited: project.last_edited,
                issue,
            }
        })
        .collect()
}

/// The folder name without the ` Project` suffix Ableton adds, trimmed.
pub fn display_name(folder_name: &str) -> &str {
    let trimmed = folder_name.trim();
    trimmed
        .strip_suffix(" Project")
        .map_or(trimmed, str::trim_end)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::journal::ProjectRecord;

    fn id(n: u128) -> ProjectId {
        ProjectId::parse(&uuid::Uuid::from_u128(n).to_string()).unwrap()
    }

    fn scanned(n: u128, folder: &str) -> ScannedProject {
        ScannedProject {
            id: id(n),
            folder_name: folder.to_owned(),
            path: PathBuf::from("/vault/__wip").join(folder),
            category: Category::InProgress,
            last_edited: None,
        }
    }

    #[test]
    fn display_name_drops_the_project_suffix_and_padding() {
        let cases = [
            ("orc clouds Project", "orc clouds"),
            (
                " 28_10_25_baby_cant_u_hear Project",
                "28_10_25_baby_cant_u_hear",
            ),
            ("summoner", "summoner"),
            ("Project", "Project"),
        ];
        for (folder, name) in cases {
            assert_eq!(display_name(folder), name, "{folder:?}");
        }
    }

    #[test]
    fn assemble_takes_time_from_the_journal() {
        let record = ProjectRecord {
            last_path: "/old".into(),
            imported_seconds: Seconds::new(7_200),
        };
        let journal = Journal::from_records([(id(1), record)]);
        let projects = assemble(
            vec![scanned(1, "a Project"), scanned(2, "b Project")],
            &journal,
        );
        let times: Vec<_> = projects
            .iter()
            .map(|p| (p.name.as_str(), p.time_spent))
            .collect();
        assert_eq!(times, [("a", Seconds::new(7_200)), ("b", Seconds::new(0))]);
    }

    #[test]
    fn folders_sharing_an_id_both_point_at_each_other() {
        let projects = assemble(
            vec![scanned(1, "a"), scanned(1, "a copy"), scanned(2, "b")],
            &Journal::empty(),
        );
        let issues: Vec<_> = projects.into_iter().map(|p| p.issue).collect();
        assert_eq!(
            issues,
            [
                Some(ProjectIssue::DuplicateId {
                    other: "/vault/__wip/a copy".into()
                }),
                Some(ProjectIssue::DuplicateId {
                    other: "/vault/__wip/a".into()
                }),
                None,
            ]
        );
    }
}
