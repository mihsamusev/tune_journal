//! The view model: plain data the UI draws, already formatted.

use std::path::PathBuf;

use jiff::Timestamp;
use jiff::tz::TimeZone;

use super::App;
use crate::domain::category::Category;
use crate::domain::listing::{SortColumn, SortDirection, Summary};
use crate::domain::project::{Project, ProjectIssue};

/// Shown where a project has no date, or no bounce.
const NO_DATE: &str = "—";

/// Everything the main window shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListView {
    /// "All" then one tab per category.
    pub tabs: Vec<TabView>,
    /// Visible projects, in order.
    pub rows: Vec<RowView>,
    /// Column and direction the rows are sorted by.
    pub sort: (SortColumn, SortDirection),
    /// Count and total time of the visible rows.
    pub footer: String,
    /// Problems from the last refresh, one line each.
    pub problems: Vec<String>,
    /// The selected project, if any.
    pub detail: Option<DetailView>,
}

/// A category tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabView {
    /// `None` is "All".
    pub category: Option<Category>,
    /// Label with project count, e.g. "In progress 42".
    pub label: String,
    /// Whether this tab is showing.
    pub active: bool,
}

/// One list row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowView {
    /// The project's folder, which identifies the row (copied folders share an ID).
    pub path: PathBuf,
    /// Display name.
    pub name: String,
    /// Category label.
    pub category: &'static str,
    /// Time spent, `hh:mm`.
    pub time_spent: String,
    /// Last edited, `dd.mm.yy hh:mm` in local time.
    pub last_edited: String,
    /// Latest bounce version, e.g. "v5", or "—".
    pub latest_bounce: String,
    /// Problem to flag on the row.
    pub issue: Option<String>,
    /// Whether it is selected.
    pub selected: bool,
}

/// The detail pane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetailView {
    /// Display name.
    pub name: String,
    /// Category label.
    pub category: &'static str,
    /// Time spent, `hh:mm`.
    pub time_spent: String,
    /// Last edited, local time.
    pub last_edited: String,
    /// The project folder's name, as shown.
    pub folder: String,
    /// Its full path, on hover.
    pub path: String,
    /// Problem to explain, if any.
    pub issue: Option<String>,
    /// Its sets, newest first.
    pub sets: Vec<SetView>,
    /// Its bounces, latest first.
    pub bounces: Vec<BounceView>,
    /// The project's note.
    pub note: NoteView,
}

/// A set in the detail pane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetView {
    /// File name inside the project folder; what Open opens.
    pub file_name: String,
    /// Last modified, local time.
    pub modified: String,
}

/// A bounce in the detail pane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BounceView {
    /// Its version, e.g. "v5".
    pub version: String,
    /// File name inside the project folder; what Open opens.
    pub file_name: String,
}

/// The note editor.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NoteView {
    /// The editor's text.
    pub text: String,
    /// Why the note is not saved, if it is not; the message to show.
    pub problem: Option<NoteViewProblem>,
    /// Shown faintly next to the label; `None` before the first edit and while a problem is shown.
    pub status: Option<SaveStatus>,
}

/// Whether the typed text is on disk yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveStatus {
    /// Typed text is waiting for the pause before saving.
    Unsaved,
    /// The last edit has been written.
    Saved,
}

impl SaveStatus {
    /// The word shown.
    pub fn label(self) -> &'static str {
        match self {
            Self::Unsaved => "Unsaved",
            Self::Saved => "Saved",
        }
    }
}

impl NoteView {
    /// False when the file could not be read: typing would overwrite text nobody has seen.
    pub fn editable(&self) -> bool {
        !matches!(self.problem, Some(NoteViewProblem::Unreadable(_)))
    }
}

/// A note problem with its message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoteViewProblem {
    /// The file cannot be read; the editor is read-only.
    Unreadable(String),
    /// The file changed in another editor: offer overwrite or reload.
    ChangedOnDisk(String),
    /// Saving failed and is retried.
    SaveFailed(String),
}

impl NoteViewProblem {
    /// The message to show.
    pub fn message(&self) -> &str {
        match self {
            Self::Unreadable(message)
            | Self::ChangedOnDisk(message)
            | Self::SaveFailed(message) => message,
        }
    }
}

impl App {
    /// Builds the view model; dates are shown in `time_zone`.
    pub fn view(&self, time_zone: &TimeZone) -> ListView {
        let shown = self.query.apply(&self.projects);
        let summary = Summary::of(shown.iter().copied());
        let mut tabs = vec![TabView {
            category: None,
            label: format!("All {}", self.projects.len()),
            active: self.query.category.is_none(),
        }];
        tabs.extend(Category::ALL.into_iter().map(|category| {
            let count = self
                .projects
                .iter()
                .filter(|p| p.category == category)
                .count();
            TabView {
                category: Some(category),
                label: format!("{} {count}", category.label()),
                active: self.query.category == Some(category),
            }
        }));
        ListView {
            tabs,
            rows: shown
                .iter()
                .map(|project| self.row(project, time_zone))
                .collect(),
            sort: (self.query.column, self.query.direction),
            footer: format!(
                "Time Spent {} across {} project{}",
                summary.total.hours_and_minutes(),
                summary.count,
                if summary.count == 1 { "" } else { "s" },
            ),
            problems: self
                .problems
                .iter()
                .chain(&self.lost_notes)
                .cloned()
                .collect(),
            detail: self
                .selected
                .as_ref()
                .and_then(|path| self.projects.iter().find(|project| &project.path == path))
                .map(|project| detail(project, self.note_view(), time_zone)),
        }
    }

    fn row(&self, project: &Project, time_zone: &TimeZone) -> RowView {
        RowView {
            path: project.path.clone(),
            name: project.name.clone(),
            category: project.category.label(),
            time_spent: project.time_spent.to_string(),
            last_edited: format_date(project.last_edited, time_zone),
            latest_bounce: project.latest_bounce().map_or_else(
                || NO_DATE.to_owned(),
                |bounce| format!("v{}", bounce.version),
            ),
            issue: project.issue.as_ref().map(issue_text),
            selected: self.selected.as_ref() == Some(&project.path),
        }
    }
}

fn detail(project: &Project, note: NoteView, time_zone: &TimeZone) -> DetailView {
    DetailView {
        name: project.name.clone(),
        category: project.category.label(),
        time_spent: project.time_spent.to_string(),
        last_edited: format_date(project.last_edited, time_zone),
        folder: project.path.file_name().map_or_else(
            || project.path.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        ),
        path: project.path.display().to_string(),
        issue: project.issue.as_ref().map(issue_text),
        sets: project
            .sets
            .iter()
            .map(|set| SetView {
                file_name: set.file_name.clone(),
                modified: format_date(set.modified, time_zone),
            })
            .collect(),
        bounces: project
            .bounces
            .iter()
            .map(|bounce| BounceView {
                version: format!("v{}", bounce.version),
                file_name: bounce.file_name.clone(),
            })
            .collect(),
        note,
    }
}

fn format_date(timestamp: Option<Timestamp>, time_zone: &TimeZone) -> String {
    timestamp.map_or_else(
        || NO_DATE.to_owned(),
        |timestamp| {
            timestamp
                .to_zoned_datetime(time_zone.clone())
                .strftime("%d.%m.%y %H:%M")
                .to_string()
        },
    )
}

fn issue_text(issue: &ProjectIssue) -> String {
    match issue {
        ProjectIssue::DuplicateId { other } => format!(
            "Same ID as {}: copied project? Delete .ableton-timer-id from one of them.",
            other.display()
        ),
    }
}
