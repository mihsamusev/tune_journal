//! The view model: plain data the UI draws, already formatted.

use std::path::PathBuf;
use std::time::Duration;

use jiff::Timestamp;
use jiff::tz::TimeZone;

use super::{App, TimerControls, TimerView};
use crate::domain::category::Category;
use crate::domain::listing::{SortColumn, SortDirection, Summary};
use crate::domain::live::{LiveStatus, OpenInLive};
use crate::domain::markdown::Block;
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
    /// Things to know, each kept until dismissed.
    pub notices: Vec<String>,
    /// The timer, unless idle; shown in the header wherever you are.
    pub timer: Option<TimerView>,
    /// The selected project, if any.
    pub detail: Option<DetailView>,
    /// The bounce in the player, if any; shown in the header wherever you are.
    pub player: Option<PlayerView>,
    /// Ableton Live, while it runs; shown in the header's top right corner.
    pub live: Option<LiveView>,
}

/// Live in the header: a dot, "Live" and what it has loaded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveView {
    /// "Live", then the project (or set) it has loaded, e.g. "Live · orc clouds".
    pub label: String,
    /// On hover: since when it runs and the loaded set's full path, or why that is unknown.
    pub hint: String,
    /// False when Live may run but what it has is unknown (the dot is then dimmed).
    pub known: bool,
}

/// The selected project is (or may be) open in Live.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveNote {
    /// Why it counts as open.
    pub kind: OpenInLive,
    /// On hover: why, in words.
    pub reason: String,
}

impl LiveNote {
    /// "Open in Live", or "Maybe open in Live" when what Live has is unknown.
    pub fn label(&self) -> &'static str {
        if self.sure() {
            "Open in Live"
        } else {
            "Maybe open in Live"
        }
    }

    /// It is open (or was saved since Live started), not merely possibly open.
    pub fn sure(&self) -> bool {
        self.kind != OpenInLive::Unknown
    }
}

/// The player: the header line, and the bar under the bounces of the project it belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerView {
    /// The bounce's file name.
    pub file_name: String,
    /// The project it belongs to.
    pub project_name: String,
    /// Whether it plays (the button then shows Pause).
    pub playing: bool,
    /// `elapsed / length`, e.g. "1:12 / 3:40"; the length is left out when the file does not tell.
    pub time: String,
    /// Where the slider is.
    pub position: Duration,
    /// The file's length, if known; without it the slider cannot seek.
    pub length: Option<Duration>,
    /// The bounce belongs to the selected project: the bar is drawn under its bounces.
    pub in_selected_project: bool,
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
    /// Time spent, `hh:mm`, or `hh:mm:ss` while its timer is on.
    pub time_spent: String,
    /// The timer buttons.
    pub timer: TimerControls,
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
    /// Whether it is open in Live, and why.
    pub open_in_live: Option<LiveNote>,
    /// The categories it can be moved to.
    pub move_to: Vec<Category>,
    /// Why it cannot be moved or renamed now (the buttons are disabled), as of the last check.
    pub relocation_refused: Option<String>,
    /// Its name being edited, if it is.
    pub rename: Option<RenameView>,
}

/// The name field of a project being renamed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenameView {
    /// What is in the field.
    pub text: String,
    /// The folder name it will get, if the name can be used.
    pub folder: Option<String>,
    /// Why it cannot be renamed to that, if so.
    pub problem: Option<String>,
}

/// A set in the detail pane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetView {
    /// File name inside the project folder; what its icon opens in Ableton.
    pub file_name: String,
    /// Last modified, local time.
    pub modified: String,
}

/// A bounce in the detail pane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BounceView {
    /// Its version, e.g. "v5".
    pub version: String,
    /// File name inside the project folder; what Play plays.
    pub file_name: String,
    /// It is the bounce playing now (its button shows Pause).
    pub playing: bool,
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
    /// Rendered, or the editor.
    pub body: NoteBody,
    /// The Edit/Preview button works (not while a problem holds the editor open).
    pub can_switch: bool,
}

/// What the note pane shows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum NoteBody {
    /// The rendered note (empty for an empty note).
    Preview(Vec<Block>),
    /// The editor, on [`NoteView::text`].
    #[default]
    Edit,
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
            notices: self.notice_texts(time_zone),
            timer: self.timer_view(),
            detail: self
                .selected
                .as_ref()
                .and_then(|path| self.projects.iter().find(|project| &project.path == path))
                .map(|project| self.detail(project, time_zone)),
            player: self.player_view(),
            live: self.live_view(time_zone),
        }
    }

    fn live_view(&self, time_zone: &TimeZone) -> Option<LiveView> {
        match self.live() {
            LiveStatus::NotRunning => None,
            LiveStatus::Unknown(reason) => Some(LiveView {
                label: "Live".to_owned(),
                hint: reason.clone(),
                known: false,
            }),
            LiveStatus::Running(log) => {
                let since = log.started.map_or_else(String::new, |started| {
                    format!(" since {}", format_date(Some(started), time_zone))
                });
                let (label, loaded) = match (&log.loaded_set, self.project_loaded_in_live()) {
                    (Some(set), Some(project)) => (
                        format!("Live · {}", project.name),
                        format!("Loaded: {}", set.display()),
                    ),
                    (Some(set), None) => (
                        format!(
                            "Live · {}",
                            set.file_stem().unwrap_or_default().to_string_lossy()
                        ),
                        format!("Loaded: {}", set.display()),
                    ),
                    (None, _) => (
                        "Live".to_owned(),
                        "No set loaded since it started.".to_owned(),
                    ),
                };
                Some(LiveView {
                    label,
                    hint: format!("Ableton Live is running{since}.\n{loaded}"),
                    known: true,
                })
            }
        }
    }

    fn live_note(&self, project: &Project, time_zone: &TimeZone) -> Option<LiveNote> {
        let started = match self.live() {
            LiveStatus::Running(log) => log.started,
            _ => None,
        };
        let kind = self.project_open_in_live(project)?;
        let reason = match kind {
            OpenInLive::Loaded => "Live has its set loaded.".to_owned(),
            OpenInLive::SavedSinceStart => format!(
                "One of its sets was saved since Live started ({}), so Live may still have it.",
                format_date(started, time_zone)
            ),
            OpenInLive::Unknown => match self.live() {
                LiveStatus::Unknown(reason) => reason.clone(),
                _ => "Live is running, but its log has no start time.".to_owned(),
            },
        };
        Some(LiveNote { kind, reason })
    }

    fn player_view(&self) -> Option<PlayerView> {
        let track = self.track.as_ref()?;
        let position = self.track_position(track);
        let time = match track.duration {
            Some(length) => format!("{} / {}", minutes(position), minutes(length)),
            None => minutes(position),
        };
        Some(PlayerView {
            file_name: track.file_name.clone(),
            project_name: track.project_name.clone(),
            playing: track.playing(),
            time,
            position,
            length: track.duration,
            in_selected_project: self.selected.as_ref() == Some(&track.project),
        })
    }

    fn detail(&self, project: &Project, time_zone: &TimeZone) -> DetailView {
        let playing = self
            .track
            .as_ref()
            .filter(|track| track.playing() && track.project == project.path);
        let mut detail = detail(project, self.note_view(), time_zone);
        detail.open_in_live = self.live_note(project, time_zone);
        (detail.timer, detail.time_spent) = self.timer_controls(project);
        self.relocation_view(project, &mut detail);
        for bounce in &mut detail.bounces {
            bounce.playing = playing.is_some_and(|track| track.file_name == bounce.file_name);
        }
        detail
    }

    fn row(&self, project: &Project, time_zone: &TimeZone) -> RowView {
        RowView {
            path: project.path.clone(),
            name: project.name.clone(),
            category: project.category.label(),
            time_spent: self.shown_time(project).to_string(),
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
        timer: TimerControls::Start { refused: None },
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
                playing: false,
            })
            .collect(),
        note,
        open_in_live: None,
        move_to: Vec::new(),
        relocation_refused: None,
        rename: None,
    }
}

/// `m:ss`, or `h:mm:ss` from an hour on; whole seconds, rounded down like a player's clock.
fn minutes(duration: Duration) -> String {
    let seconds = duration.as_secs();
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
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
