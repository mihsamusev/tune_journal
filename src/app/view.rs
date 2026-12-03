//! The view model: plain data the UI draws, already formatted.

use jiff::Timestamp;
use jiff::tz::TimeZone;

use super::App;
use crate::domain::category::Category;
use crate::domain::ids::ProjectId;
use crate::domain::listing::{SortColumn, SortDirection, Summary};
use crate::domain::project::{Project, ProjectIssue};

/// Shown where a project has no date.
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
    /// The project.
    pub id: ProjectId,
    /// Display name.
    pub name: String,
    /// Category label.
    pub category: &'static str,
    /// Time spent, `hh:mm`.
    pub time_spent: String,
    /// Last edited, `dd.mm.yy hh:mm` in local time.
    pub last_edited: String,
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
    /// Folder path.
    pub path: String,
    /// Problem to explain, if any.
    pub issue: Option<String>,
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
                "{} project{} · {} total",
                summary.count,
                if summary.count == 1 { "" } else { "s" },
                summary.total
            ),
            problems: self.problems.clone(),
            detail: self
                .selected
                .and_then(|id| self.projects.iter().find(|project| project.id == id))
                .map(|project| detail(project, time_zone)),
        }
    }

    fn row(&self, project: &Project, time_zone: &TimeZone) -> RowView {
        RowView {
            id: project.id,
            name: project.name.clone(),
            category: project.category.label(),
            time_spent: project.time_spent.to_string(),
            last_edited: format_date(project.last_edited, time_zone),
            issue: project.issue.as_ref().map(issue_text),
            selected: self.selected == Some(project.id),
        }
    }
}

fn detail(project: &Project, time_zone: &TimeZone) -> DetailView {
    DetailView {
        name: project.name.clone(),
        category: project.category.label(),
        time_spent: project.time_spent.to_string(),
        last_edited: format_date(project.last_edited, time_zone),
        path: project.path.display().to_string(),
        issue: project.issue.as_ref().map(issue_text),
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
