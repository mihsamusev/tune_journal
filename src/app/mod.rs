//! The controller: owns the state, turns user actions into domain and adapter calls, and builds the
//! view model the UI draws. No egui types here, so behaviour is tested without a window.

mod view;

pub use view::{DetailView, ListView, RowView, TabView};

use crate::domain::category::{Category, Layout};
use crate::domain::ids::ProjectId;
use crate::domain::journal::Journal;
use crate::domain::listing::{ListQuery, SortColumn};
use crate::domain::project::{Project, assemble};
use crate::store::journal_file::{JournalStore, StoreError};
use crate::store::legacy::LegacyError;
use crate::vault::ProjectScanner;

/// The running app's state.
pub struct App {
    layout: Layout,
    scanner: Box<dyn ProjectScanner>,
    store: Box<dyn JournalStore>,
    journal: Journal,
    projects: Vec<Project>,
    problems: Vec<String>,
    query: ListQuery,
    selected: Option<ProjectId>,
}

impl std::fmt::Debug for App {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("App")
            .field("layout", &self.layout)
            .field("projects", &self.projects.len())
            .field("query", &self.query)
            .field("selected", &self.selected)
            .finish_non_exhaustive()
    }
}

impl App {
    /// Loads the journal and scans the vault. On first run (no journal yet) the journal starts from
    /// `import` (the `ableton-timer` store) and is saved straight away, so the import happens once.
    pub fn start(
        layout: Layout,
        scanner: Box<dyn ProjectScanner>,
        store: Box<dyn JournalStore>,
        import: impl FnOnce() -> Result<Option<Journal>, LegacyError>,
    ) -> Result<Self, StartError> {
        let journal = if let Some(journal) = store.load()? {
            journal
        } else {
            let journal = import()?.unwrap_or_else(Journal::empty);
            store.save(&journal)?;
            journal
        };
        let mut app = Self {
            layout,
            scanner,
            store,
            journal,
            projects: Vec::new(),
            problems: Vec::new(),
            query: ListQuery::default(),
            selected: None,
        };
        app.refresh();
        Ok(app)
    }

    /// Rescans the vault and records where each project is now. Problems are kept for display; the
    /// list still shows everything that could be read.
    pub fn refresh(&mut self) {
        let scan = self.scanner.scan(&self.layout);
        let mut changed = false;
        for project in &scan.projects {
            changed |= self.journal.record_seen(project.id, &project.path);
        }
        self.problems = scan.problems.iter().map(ToString::to_string).collect();
        if changed && let Err(error) = self.store.save(&self.journal) {
            self.problems.push(error_chain(&error));
        }
        self.projects = assemble(scan.projects, &self.journal);
        if self
            .selected
            .is_some_and(|id| !self.projects.iter().any(|project| project.id == id))
        {
            self.selected = None;
        }
    }

    /// A header click on `column`.
    pub fn sort_by(&mut self, column: SortColumn) {
        self.query.sort_by(column);
    }

    /// A category tab click; `None` is "All".
    pub fn show_category(&mut self, category: Option<Category>) {
        self.query.category = category;
    }

    /// The name filter text.
    pub fn filter_text(&self) -> &str {
        &self.query.text
    }

    /// Changes the name filter.
    pub fn set_filter_text(&mut self, text: String) {
        self.query.text = text;
    }

    /// Selects a project for the detail pane.
    pub fn select(&mut self, id: ProjectId) {
        self.selected = Some(id);
    }
}

/// The app could not start: the journal is unreadable, or the import failed.
#[derive(Debug, thiserror::Error)]
pub enum StartError {
    /// Loading or saving the journal failed.
    #[error(transparent)]
    Store(#[from] StoreError),
    /// Importing `ableton-timer` data failed.
    #[error(transparent)]
    Legacy(#[from] LegacyError),
}

/// An error and its causes on one line, for banners.
fn error_chain(error: &dyn std::error::Error) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        text.push_str(": ");
        text.push_str(&cause.to_string());
        source = cause.source();
    }
    text
}

#[cfg(test)]
mod tests;
