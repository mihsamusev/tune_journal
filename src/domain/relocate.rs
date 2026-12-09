//! Moving a project to another category and renaming its folder (design 7): where the folder goes,
//! and what stops it from going.

use std::path::PathBuf;

use super::category::{Category, Layout};
use super::journal::Timer;
use super::live::{LiveStatus, OpenInLive, open_in_live};
use super::project::{Project, ProjectIssue};

/// The suffix Ableton gives project folders; a rename keeps it.
const PROJECT_SUFFIX: &str = " Project";

/// Why a project cannot be moved or renamed now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// Another folder has the same ID; which one would the journal follow?
    Copied(ProjectIssue),
    /// Its timer is running or paused: it is being worked on.
    TimerActive,
    /// Live has (or may have) one of its sets open, and would save it into the old folder.
    OpenInLive(OpenInLive),
}

/// Whether `project` may be moved or renamed while Live is `live` and the timer is `timer`.
pub fn refusal(project: &Project, live: &LiveStatus, timer: Option<&Timer>) -> Option<Refusal> {
    if let Some(issue) = &project.issue {
        return Some(Refusal::Copied(issue.clone()));
    }
    if timer.is_some_and(|timer| timer.project() == project.id) {
        return Some(Refusal::TimerActive);
    }
    open_in_live(project, live).map(Refusal::OpenInLive)
}

/// The folder `project` gets in `category`: the same name in that category's first stage folder.
/// `None` if it is already there, or the layout has no folder for it.
pub fn moved_folder(project: &Project, category: Category, layout: &Layout) -> Option<PathBuf> {
    if project.category == category {
        return None;
    }
    let folder_name = project.path.file_name()?;
    Some(layout.move_target(category)?.join(folder_name))
}

/// A name a project folder cannot take.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum NameError {
    /// Nothing, or only spaces.
    #[error("The name is empty.")]
    Empty,
    /// It holds a `/`, which would put the folder somewhere else.
    #[error("A name cannot contain \"/\".")]
    Separator,
    /// `.` or `..`.
    #[error("\".\" and \"..\" are not names.")]
    Dot,
}

/// The name the rename field starts from: the folder name without its ` Project` suffix, spaces
/// kept (unlike the display name), so that renaming to it changes nothing.
pub fn editable_name(project: &Project) -> String {
    let folder = project
        .path
        .file_name()
        .map_or_else(String::new, |folder| folder.to_string_lossy().into_owned());
    folder
        .strip_suffix(PROJECT_SUFFIX)
        .map_or_else(|| folder.clone(), str::to_owned)
}

/// The folder `project` gets when renamed to `name`, its new display name. A ` Project` suffix is
/// kept, and the folder stays in its stage folder. Spaces are kept as typed: some projects' names
/// start with one on purpose.
pub fn renamed_folder(project: &Project, name: &str) -> Result<PathBuf, NameError> {
    if name.trim().is_empty() {
        return Err(NameError::Empty);
    }
    if name.contains(['/', '\0']) {
        return Err(NameError::Separator);
    }
    if name == "." || name == ".." {
        return Err(NameError::Dot);
    }
    let has_suffix = project
        .path
        .file_name()
        .is_some_and(|folder| folder.to_string_lossy().ends_with(PROJECT_SUFFIX));
    let folder_name = if has_suffix {
        format!("{name}{PROJECT_SUFFIX}")
    } else {
        name.to_owned()
    };
    Ok(project.path.with_file_name(folder_name))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::domain::ids::{ProjectId, Seconds};
    use crate::domain::live::LiveLog;

    fn project(path: &str, category: Category) -> Project {
        Project {
            id: ProjectId::random(),
            name: String::new(),
            path: PathBuf::from(path),
            category,
            last_edited: None,
            sets: Vec::new(),
            bounces: Vec::new(),
            time_spent: Seconds::new(0),
            issue: None,
            label: None,
            duration: None,
        }
    }

    fn layout() -> Layout {
        Layout::new(
            "/vault".into(),
            &[
                (Category::RawIdeas, vec!["__raw_ideas".into()]),
                (
                    Category::InProgress,
                    vec!["__in_progress".into(), "__ideas".into()],
                ),
                (Category::Done, vec!["__done".into()]),
                (Category::Released, vec!["__released".into()]),
            ],
        )
        .unwrap()
    }

    #[test]
    fn a_project_moves_into_the_first_folder_of_the_other_category() {
        let idea = project("/vault/__ideas/ orc clouds Project", Category::InProgress);
        let cases = [
            (
                Category::Done,
                Some(PathBuf::from("/vault/__done/ orc clouds Project")),
            ),
            (
                Category::RawIdeas,
                Some(PathBuf::from("/vault/__raw_ideas/ orc clouds Project")),
            ),
            (Category::InProgress, None),
        ];
        for (category, expected) in cases {
            assert_eq!(moved_folder(&idea, category, &layout()), expected);
        }
    }

    #[test]
    fn a_rename_keeps_the_project_suffix_and_the_stage_folder() {
        let cases = [
            (
                "/vault/__done/orc clouds Project",
                "orc storms",
                "/vault/__done/orc storms Project",
            ),
            (
                "/vault/__done/orc clouds Project",
                " orc storms",
                "/vault/__done/ orc storms Project",
            ),
            (
                "/vault/__done/orc clouds",
                "orc storms",
                "/vault/__done/orc storms",
            ),
        ];
        for (from, name, expected) in cases {
            let renamed = renamed_folder(&project(from, Category::Done), name);
            assert_eq!(renamed.as_deref(), Ok(Path::new(expected)), "{name:?}");
        }
    }

    #[test]
    fn the_editable_name_renames_a_folder_to_itself_even_with_odd_spaces() {
        let folders = [
            "/vault/__done/ baby Project",
            "/vault/__done/orc clouds  Project",
            "/vault/__done/x Project ",
            "/vault/__done/summoner",
        ];
        for folder in folders {
            let project = project(folder, Category::Done);
            let name = editable_name(&project);
            assert_eq!(
                renamed_folder(&project, &name).as_deref(),
                Ok(Path::new(folder)),
                "{name:?}"
            );
        }
    }

    #[test]
    fn names_that_would_not_make_one_folder_are_refused() {
        let orc = project("/vault/__done/orc clouds Project", Category::Done);
        let cases = [
            ("", NameError::Empty),
            ("   ", NameError::Empty),
            ("a/b", NameError::Separator),
            ("a\0b", NameError::Separator),
            (".", NameError::Dot),
            ("..", NameError::Dot),
        ];
        for (name, expected) in cases {
            assert_eq!(renamed_folder(&orc, name), Err(expected), "{name:?}");
        }
    }

    #[test]
    fn a_copied_project_or_one_open_in_live_is_not_moved() {
        let free = project("/vault/__done/a Project", Category::Done);
        let mut copied = free.clone();
        let issue = ProjectIssue::DuplicateId {
            other: "/vault/__done/a copy".into(),
        };
        copied.issue = Some(issue.clone());
        let loaded = LiveStatus::Running(LiveLog {
            started: None,
            loaded_set: Some("/vault/__done/a Project/a.als".into()),
        });
        let cases = [
            (&free, LiveStatus::NotRunning, None),
            (
                &copied,
                LiveStatus::NotRunning,
                Some(Refusal::Copied(issue)),
            ),
            (&free, loaded, Some(Refusal::OpenInLive(OpenInLive::Loaded))),
            (
                &free,
                LiveStatus::Unknown("no log".into()),
                Some(Refusal::OpenInLive(OpenInLive::Unknown)),
            ),
        ];
        for (project, live, expected) in cases {
            assert_eq!(refusal(project, &live, None), expected, "{live:?}");
        }
    }

    #[test]
    fn a_project_whose_timer_runs_or_is_paused_is_not_moved() {
        let project = project("/vault/__done/a Project", Category::Done);
        let running = Timer::Running {
            project: project.id,
            since: jiff::Timestamp::UNIX_EPOCH,
            heartbeat: jiff::Timestamp::UNIX_EPOCH,
        };
        let cases = [
            (running, Some(Refusal::TimerActive)),
            (
                Timer::Paused {
                    project: project.id,
                },
                Some(Refusal::TimerActive),
            ),
            (
                Timer::Paused {
                    project: ProjectId::random(),
                },
                None,
            ),
        ];
        for (timer, expected) in cases {
            assert_eq!(
                refusal(&project, &LiveStatus::NotRunning, Some(&timer)),
                expected,
                "{timer:?}"
            );
        }
    }
}
