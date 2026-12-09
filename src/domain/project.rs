//! Projects as the list shows them: scan results joined with the journal.

use std::collections::HashMap;
use std::path::PathBuf;

use jiff::Timestamp;

use super::bounce::Bounce;
use super::category::Category;
use super::duration::TrackDuration;
use super::ids::{ProjectId, Seconds};
use super::journal::Journal;
use super::labels::{Label, Labels};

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
    /// The folder's top-level `.als` files.
    pub sets: Vec<SetFile>,
    /// Its top-level files that follow a bounce pattern.
    pub bounces: Vec<Bounce>,
}

/// An Ableton set (`.als`) at the top of a project folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetFile {
    /// The file name, inside the project folder.
    pub file_name: String,
    /// Its modification time, if known.
    pub modified: Option<Timestamp>,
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
    /// Its sets, newest first (undated last).
    pub sets: Vec<SetFile>,
    /// Its bounces, newest first (see [`Bounce::newest_first`]).
    pub bounces: Vec<Bounce>,
    /// Total time spent, from the journal.
    pub time_spent: Seconds,
    /// The name of the label it is on, if any.
    pub label: Option<String>,
    /// The length of its latest bounce; `None` while unknown (no bounce, not read yet, unreadable).
    pub duration: Option<TrackDuration>,
    /// Something that needs the user's attention, if any.
    pub issue: Option<ProjectIssue>,
}

impl Project {
    /// The highest-versioned bounce, if any.
    pub fn latest_bounce(&self) -> Option<&Bounce> {
        self.bounces.first()
    }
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

/// Joins scan results with recorded time and labels, and flags folders that share an ID.
pub fn assemble(scanned: Vec<ScannedProject>, journal: &Journal, labels: &Labels) -> Vec<Project> {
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
            let mut sets = project.sets;
            sets.sort_by(|a, b| {
                b.modified
                    .cmp(&a.modified)
                    .then_with(|| a.file_name.cmp(&b.file_name))
            });
            let mut bounces = project.bounces;
            bounces.sort_by(Bounce::newest_first);
            Project {
                id: project.id,
                name: display_name(&project.folder_name).to_owned(),
                time_spent: journal.time_spent(project.id),
                label: labels
                    .label_of(project.id)
                    .map(|label| Label::name(label).to_owned()),
                duration: None,
                path: project.path,
                category: project.category,
                last_edited: sets.iter().filter_map(|set| set.modified).max(),
                sets,
                bounces,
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
            sets: Vec::new(),
            bounces: Vec::new(),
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
        let record = ProjectRecord::new("/old".into(), Seconds::new(7_200));
        let journal = Journal::from_records([(id(1), record)]);
        let projects = assemble(
            vec![scanned(1, "a Project"), scanned(2, "b Project")],
            &journal,
            &Labels::default(),
        );
        let times: Vec<_> = projects
            .iter()
            .map(|p| (p.name.as_str(), p.time_spent))
            .collect();
        assert_eq!(times, [("a", Seconds::new(7_200)), ("b", Seconds::new(0))]);
    }

    #[test]
    fn assemble_names_the_label_each_project_is_on() {
        let mut labels = Labels::default();
        let ep = labels.create("Winter EP").unwrap();
        labels.assign(id(2), Some(ep)).unwrap();
        let projects = assemble(
            vec![scanned(1, "a"), scanned(2, "b")],
            &Journal::empty(),
            &labels,
        );
        let shown: Vec<_> = projects.iter().map(|p| p.label.as_deref()).collect();
        assert_eq!(shown, [None, Some("Winter EP")]);
    }

    #[test]
    fn folders_sharing_an_id_both_point_at_each_other() {
        let projects = assemble(
            vec![scanned(1, "a"), scanned(1, "a copy"), scanned(2, "b")],
            &Journal::empty(),
            &Labels::default(),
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

    #[test]
    fn sets_and_bounces_are_ordered_newest_first_and_date_the_project() {
        let at = |second| Some(Timestamp::from_second(second).unwrap());
        let set = |name: &str, modified| SetFile {
            file_name: name.to_owned(),
            modified,
        };
        let bounce = |name: &str, version| Bounce {
            file_name: name.to_owned(),
            version,
            modified: None,
        };
        let project = ScannedProject {
            sets: vec![
                set("old.als", at(100)),
                set("undated.als", None),
                set("new.als", at(300)),
            ],
            bounces: vec![
                bounce("a v1.mp3", 1),
                bounce("a v3.mp3", 3),
                bounce("a v2.mp3", 2),
            ],
            ..scanned(1, "a Project")
        };
        let project = assemble(vec![project], &Journal::empty(), &Labels::default()).remove(0);
        let sets: Vec<_> = project.sets.iter().map(|s| s.file_name.as_str()).collect();
        let versions: Vec<_> = project.bounces.iter().map(|b| b.version).collect();
        assert_eq!(sets, ["new.als", "old.als", "undated.als"]);
        assert_eq!(versions, [3, 2, 1]);
        assert_eq!(project.last_edited, at(300));
    }
}
