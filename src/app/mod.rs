//! The controller: owns the state, turns user actions into domain and adapter calls, and builds the
//! view model the UI draws. No egui types here, so behaviour is tested without a window.

mod durations;
mod labels;
mod live;
mod notes;
mod notices;
mod player;
mod relocate;
mod settings;
mod shortcuts;
mod timer;
mod view;

pub use live::LIVE_POLL;
pub use settings::{Launch, Opener, SettingsField, SettingsForm, SettingsView, Setup};
pub use timer::{TimerControls, TimerView};
pub use view::{
    BounceView, DayView, DetailView, LabelDetailView, LabelNameView, LabelPickerView, LabelRowView,
    LabelsView, ListView, LiveNote, LiveView, MonthView, NoteBody, NoteView, NoteViewProblem,
    OverviewView, PickerState, PlayerView, ProjectTimeView, RenameView, RowView, SaveStatus,
    SetView, TabView, TrackView, WeekView,
};

use std::path::PathBuf;

use crate::ableton::LiveProbe;
use crate::audio::AudioPlayer;
use crate::clock::Clock;
use crate::desktop::Launcher;
use crate::domain::category::{Category, Layout};
use crate::domain::duration::DurationCache;
use crate::domain::journal::Journal;
use crate::domain::labels::Labels;
use crate::domain::listing::{ListQuery, SortColumn};
use crate::domain::project::{Project, assemble};
use crate::durations::{DurationReader, DurationRequest};
use crate::store::config_file::ConfigStore;
use crate::store::durations_file::{DurationStore, DurationStoreError};
use crate::store::journal_file::{JournalStore, StoreError};
use crate::store::labels_file::{LabelStore, LabelStoreError};
use crate::store::notes::NoteStore;
use crate::vault::{FolderMover, ProjectScanner};

use labels::LabelsScreen;
use notes::OpenNote;
use notices::Notice;
use player::Track;
use relocate::Renaming;

/// What the window shows: the Overview, Projects mode or Labels mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    /// The activity grid: time worked per day (design 5.6). The app starts here.
    #[default]
    Overview,
    /// The project list and the selected project.
    Projects,
    /// The labels and the selected label.
    Labels,
}

/// The app's connections to the outside world, passed in so tests can fake them (S3).
pub struct Adapters {
    /// Finds projects.
    pub scanner: Box<dyn ProjectScanner>,
    /// Keeps the journal.
    pub store: Box<dyn JournalStore>,
    /// Keeps the labels.
    pub labels: Box<dyn LabelStore>,
    /// Reads and writes project notes.
    pub notes: Box<dyn NoteStore>,
    /// Tells the time: note-save pauses, the timer and its heartbeat, the Live poll.
    pub clock: Box<dyn Clock>,
    /// Opens project folders in the file manager.
    pub launcher: Box<dyn Launcher>,
    /// Plays bounces.
    pub player: Box<dyn AudioPlayer>,
    /// Tells whether Ableton Live runs and what it has loaded.
    pub live: Box<dyn LiveProbe>,
    /// Moves and renames project folders.
    pub mover: Box<dyn FolderMover>,
    /// Reads and writes the config, for the settings window.
    pub config: Box<dyn ConfigStore>,
    /// Keeps the durations read so far.
    pub durations: Box<dyn DurationStore>,
    /// Reads bounce durations in the background.
    pub duration_reader: Box<dyn DurationReader>,
}

impl std::fmt::Debug for Adapters {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Adapters").finish_non_exhaustive()
    }
}

/// The running app's state.
pub struct App {
    layout: Layout,
    scanner: Box<dyn ProjectScanner>,
    store: Box<dyn JournalStore>,
    label_store: Box<dyn LabelStore>,
    notes: Box<dyn NoteStore>,
    clock: Box<dyn Clock>,
    launcher: Box<dyn Launcher>,
    player: Box<dyn AudioPlayer>,
    live_probe: Box<dyn LiveProbe>,
    mover: Box<dyn FolderMover>,
    config_store: Box<dyn ConfigStore>,
    duration_store: Box<dyn DurationStore>,
    duration_reader: Box<dyn DurationReader>,
    journal: Journal,
    labels: Labels,
    /// What the window shows.
    mode: Mode,
    /// Labels mode's list, selection and dialogs.
    labels_screen: LabelsScreen,
    /// The list must scroll to the selected project (it was chosen from a label).
    scroll_to_selection: bool,
    projects: Vec<Project>,
    problems: Vec<String>,
    query: ListQuery,
    /// Selected by folder, not ID: two copied folders share an ID but are separate rows.
    selected: Option<PathBuf>,
    /// The selected project's note; open whenever a project is selected.
    note: Option<OpenNote>,
    /// The selected label's note; open whenever a label is selected.
    label_note: Option<OpenNote>,
    /// Unsaved text of notes whose project vanished. Kept apart from `problems`, which each rescan
    /// replaces, so the only copy of that text stays on screen for the rest of the session.
    lost_notes: Vec<String>,
    /// The in-memory journal has changes a save has not yet written.
    unsaved: bool,
    /// The banner line of the last failed journal save, removed when a save succeeds.
    save_failure: Option<String>,
    /// The bounce in the player; it stays when another project is selected.
    track: Option<Track>,
    /// Live, as of the last check.
    live: crate::domain::live::LiveStatus,
    /// When Live was last checked; `None` before the first check.
    live_checked: Option<jiff::Timestamp>,
    /// The selected project's name being edited, if it is.
    renaming: Option<Renaming>,
    /// Things the user should know, kept until dismissed (rescans do not clear them).
    notices: Vec<Notice>,
    /// The settings form, while it is open.
    settings: Option<SettingsForm>,
    /// Bounce durations read so far.
    durations: DurationCache,
    /// Files asked of the reader and not yet read.
    reading: std::collections::BTreeSet<DurationRequest>,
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
    /// Loads the labels and the journal and scans the vault. On first run (no journal yet) an empty
    /// journal is saved straight away; labels are first saved when the first one is made.
    pub fn start(layout: Layout, adapters: Adapters) -> Result<Self, StartError> {
        let Adapters {
            scanner,
            store,
            labels,
            notes,
            clock,
            launcher,
            player,
            live,
            mover,
            config,
            durations,
            duration_reader,
        } = adapters;
        let label_store = labels;
        let labels = label_store.load()?;
        let mut journal = if let Some(journal) = store.load()? {
            journal
        } else {
            let journal = Journal::empty();
            store.save(&journal)?;
            journal
        };
        // A timer still running means the app ended without pausing it; the first refresh saves.
        let recovered = journal.recover_timer();
        // Only a cache: one that cannot be used is rebuilt by reading the bounces again. A file
        // that cannot be read at all (permissions) is worth a notice: it would happen every start.
        let (duration_cache, cache_unreadable) = match durations.load() {
            Ok(cache) => (cache, None),
            Err(error @ DurationStoreError::Read { .. }) => {
                (DurationCache::default(), Some(error_chain(&error)))
            }
            Err(DurationStoreError::Format { .. } | DurationStoreError::Write { .. }) => {
                (DurationCache::default(), None)
            }
        };
        let mut app = Self {
            layout,
            scanner,
            store,
            label_store,
            notes,
            clock,
            launcher,
            player,
            live_probe: live,
            mover,
            config_store: config,
            duration_store: durations,
            duration_reader,
            journal,
            labels,
            mode: Mode::Overview,
            labels_screen: LabelsScreen::default(),
            scroll_to_selection: false,
            projects: Vec::new(),
            problems: Vec::new(),
            query: ListQuery::default(),
            selected: None,
            note: None,
            label_note: None,
            lost_notes: Vec::new(),
            unsaved: false,
            save_failure: None,
            track: None,
            live: crate::domain::live::LiveStatus::NotRunning,
            live_checked: None,
            renaming: None,
            notices: recovered
                .map(Notice::Recovered)
                .into_iter()
                .chain(cache_unreadable.map(Notice::DurationCacheUnreadable))
                .collect(),
            settings: None,
            durations: duration_cache,
            reading: std::collections::BTreeSet::new(),
        };
        app.unsaved = recovered.is_some();
        app.refresh();
        Ok(app)
    }

    /// Rescans the vault and records where each project is now. Problems are kept for display; the
    /// list still shows everything that could be read. The open note is saved first, and follows its
    /// project if the folder moved.
    pub fn refresh(&mut self) {
        self.save_note_now();
        self.check_live();
        let selected_id = self.selected_project().map(|project| project.id);
        let scan = self.scanner.scan(&self.layout);
        let complete = scan.problems.is_empty();
        let projects = assemble(scan.projects, &self.journal, &self.labels);
        // Duplicated IDs are not recorded: their path would flip between the copies on every scan.
        for project in projects.iter().filter(|project| project.issue.is_none()) {
            self.unsaved |= self.journal.record_seen(project.id, &project.path);
        }
        self.problems = scan
            .problems
            .iter()
            .map(|problem| error_chain(problem))
            .collect();
        self.save_journal();
        self.save_labels();
        self.projects = projects;
        self.update_durations(complete);
        self.follow_moved_track();
        let selection_gone = self
            .selected
            .as_ref()
            .is_some_and(|path| !self.projects.iter().any(|project| &project.path == path));
        if selection_gone {
            self.follow_moved_selection(selected_id);
        }
        self.reread_note();
    }

    /// The selected project's folder is gone: select it at its new place if the same ID is found
    /// exactly once, otherwise drop the selection.
    fn follow_moved_selection(&mut self, id: Option<crate::domain::ids::ProjectId>) {
        let mut same_id = self
            .projects
            .iter()
            .filter(|project| Some(project.id) == id && project.issue.is_none());
        if let (Some(moved), None) = (same_id.next(), same_id.next()) {
            let path = moved.path.clone();
            self.selected = Some(path.clone());
            self.move_note(path);
        } else {
            self.selected = None;
            self.drop_note();
        }
    }

    fn selected_project(&self) -> Option<&Project> {
        let path = self.selected.as_ref()?;
        self.projects.iter().find(|project| &project.path == path)
    }

    /// A header click on `column`.
    pub fn sort_by(&mut self, column: SortColumn) {
        self.query.sort_by(column);
    }

    /// A category tab click; `None` is "All".
    pub fn show_category(&mut self, category: Option<Category>) {
        self.query.category = category;
    }

    /// The filter text of the list shown: projects by name or label, or labels by name.
    pub fn filter_text(&self) -> &str {
        match self.mode {
            Mode::Overview => "",
            Mode::Projects => &self.query.text,
            Mode::Labels => &self.labels_screen.query.text,
        }
    }

    /// Changes the filter of the list shown; the Overview has none.
    pub fn set_filter_text(&mut self, text: String) {
        match self.mode {
            Mode::Overview => {}
            Mode::Projects => self.query.text = text,
            Mode::Labels => self.labels_screen.query.text = text,
        }
    }

    /// Opens the selected project's folder in the file manager, to look through its contents. A
    /// failure (e.g. the folder was moved meanwhile) is shown in the problem banner.
    pub fn open_selected_folder(&mut self) {
        let Some(folder) = self.selected_project().map(|project| project.path.clone()) else {
            return;
        };
        if let Err(error) = self.launcher.open(&folder) {
            self.problems.push(error_chain(&error));
        }
    }

    /// Opens `file_name` from the selected project's folder in its default app (a set in Ableton). A
    /// failure is shown in the problem banner.
    pub fn open_project_file(&mut self, file_name: &str) {
        let Some(path) = self
            .selected_project()
            .map(|project| project.path.join(file_name))
        else {
            return;
        };
        if let Err(error) = self.launcher.open(&path) {
            self.problems.push(error_chain(&error));
        }
    }

    /// The app is closing: the note and labels are saved, and a running timer is paused now.
    pub fn quit(&mut self) {
        self.save_note_now();
        self.save_labels();
        self.pause_timer_for_quit();
    }

    /// Selects the project in folder `path` for the detail pane and opens its note. The current note
    /// is saved first; if that fails (or it changed in another editor) the selection stays, so the
    /// typed text is not lost.
    pub fn select(&mut self, path: PathBuf) {
        if self.selected.as_ref() == Some(&path) {
            return;
        }
        self.save_note_now();
        if self.note.as_ref().is_some_and(OpenNote::holds_unsaved_text) {
            return;
        }
        self.open_note(path.clone());
        self.selected = Some(path);
        self.renaming = None;
    }
}

/// Why a copied project (two folders, one ID) cannot be timed, moved, renamed or labelled.
const COPIED_PROJECT: &str = "It is a copied project: delete one copy's .tune_journal-id first.";

/// The app could not start: the journal cannot be read or saved, or the labels cannot be read.
#[derive(Debug, thiserror::Error)]
pub enum StartError {
    /// Loading or saving the journal failed.
    #[error(transparent)]
    Store(#[from] StoreError),
    /// The labels cannot be read: the app stops rather than overwrite them (design 6.6).
    #[error(transparent)]
    Labels(#[from] LabelStoreError),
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
