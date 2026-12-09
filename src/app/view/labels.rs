//! Labels mode's part of the view model (design 5.5).

use crate::app::labels::NameTarget;
use crate::app::{App, NoteView};
use crate::domain::ids::{LabelId, ProjectId, Seconds};
use crate::domain::labels::Label;
use crate::domain::labels::listing::LabelColumn;
use crate::domain::listing::SortDirection;
use crate::domain::project::{Project, display_name};

/// The Labels list and the selected label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabelsView {
    /// The name field for a new label, at the top of the list, while it is open.
    pub new_label: Option<LabelNameView>,
    /// Visible labels, in order.
    pub rows: Vec<LabelRowView>,
    /// Column and direction the rows are sorted by.
    pub sort: (LabelColumn, SortDirection),
    /// Count and total time of the visible labels.
    pub footer: String,
    /// The selected label, if any.
    pub detail: Option<LabelDetailView>,
    /// The question Delete asks, while it waits for an answer.
    pub delete_question: Option<String>,
}

/// A row of the Labels list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabelRowView {
    /// The label it shows.
    pub id: LabelId,
    /// Its name.
    pub name: String,
    /// How many tracks it has.
    pub tracks: String,
    /// Time spent on them, `hh:mm`.
    pub time_spent: String,
    /// Their total length; `38:12+` when some have none, `—` when none has one.
    pub duration: String,
    /// Says how many tracks have no duration, when some have none.
    pub duration_hint: Option<String>,
    /// Whether it is selected.
    pub selected: bool,
}

/// The selected label's details.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabelDetailView {
    /// Its name.
    pub name: String,
    /// The name field, while it is being renamed.
    pub rename: Option<LabelNameView>,
    /// "3 tracks · Time Spent 48:02".
    pub summary: String,
    /// Its tracklist.
    pub tracks: Vec<TrackView>,
    /// Its note.
    pub note: NoteView,
}

/// A label name being typed, and why the last Enter did not take it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabelNameView {
    /// What is in the field.
    pub text: String,
    /// Shown in red under the field.
    pub problem: Option<String>,
}

/// One track of a label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackView {
    /// The project.
    pub project: ProjectId,
    /// Its place in the tracklist, from 1.
    pub number: usize,
    /// The project's name; for one not found, the name it was last seen under.
    pub name: String,
    /// Its category, or "(not found)".
    pub category: &'static str,
    /// Time spent, `hh:mm`.
    pub time_spent: String,
    /// Its latest bounce's length, or "—".
    pub duration: String,
    /// The last scan found it: it can be shown in Projects mode.
    pub found: bool,
    /// ↑ works: it is not first.
    pub can_move_up: bool,
    /// ↓ works: it is not last.
    pub can_move_down: bool,
}

/// The detail pane's Label row: a drop-down of every label, and → to the chosen one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabelPickerView {
    /// The label the project is on, if any.
    pub chosen: Option<LabelId>,
    /// Its name, or "None".
    pub chosen_name: String,
    /// Every label, A to Z. Labels are made only in Labels mode, so there is no "New label" here.
    pub options: Vec<(LabelId, String)>,
    /// Whether it can be used, and what hovering says.
    pub state: PickerState,
}

/// Whether the Label drop-down can be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickerState {
    /// It can.
    Enabled,
    /// It can, but there is no label to choose yet; hovering says where labels are made.
    NoLabels,
    /// It cannot (a copied project); hovering says why.
    Refused(&'static str),
}

impl PickerState {
    /// What hovering the drop-down says, if anything.
    pub fn hint(&self) -> Option<&'static str> {
        match self {
            Self::Enabled => None,
            Self::NoLabels => Some("Labels are made in Labels mode."),
            Self::Refused(reason) => Some(reason),
        }
    }
}

/// What a track that the last scan did not find shows as its category.
const NOT_FOUND: &str = "(not found)";

impl App {
    pub(super) fn labels_view(&self) -> LabelsView {
        let shown = self.shown_labels();
        let total: Seconds = shown.iter().map(|summary| summary.time_spent).sum();
        let naming = self.labels_screen.naming.as_ref();
        let name_view = |target| {
            naming
                .filter(|naming| naming.target == target)
                .map(|naming| LabelNameView {
                    text: naming.text.clone(),
                    problem: naming.problem.clone(),
                })
        };
        LabelsView {
            new_label: name_view(NameTarget::New),
            footer: format!(
                "Time Spent {} across {}",
                total.hours_and_minutes(),
                count(shown.len(), "label")
            ),
            rows: shown
                .iter()
                .map(|summary| LabelRowView {
                    id: summary.label.id(),
                    name: summary.label.name().to_owned(),
                    tracks: summary.label.tracks().len().to_string(),
                    time_spent: summary.time_spent.to_string(),
                    duration: summary.duration.to_string(),
                    duration_hint: summary.duration.hint(),
                    selected: self.labels_screen.selected == Some(summary.label.id()),
                })
                .collect(),
            sort: (
                self.labels_screen.query.column,
                self.labels_screen.query.direction,
            ),
            detail: self.selected_label().map(|label| LabelDetailView {
                rename: name_view(NameTarget::Rename(label.id())),
                ..self.label_detail(label)
            }),
            delete_question: self
                .labels_screen
                .deleting
                .and_then(|id| self.labels.get(id))
                .map(|label| {
                    let note = if self.label_note_has_text(label.id()) {
                        " Its note is deleted."
                    } else {
                        ""
                    };
                    format!(
                        "Delete {}? Its {} stay, without a label.{note}",
                        label.name(),
                        count(label.tracks().len(), "track")
                    )
                }),
        }
    }

    /// The Label row for `project`.
    pub(super) fn label_picker(&self, project: &Project) -> LabelPickerView {
        let chosen = self.labels.label_of(project.id);
        let mut options: Vec<(LabelId, String)> = self
            .labels
            .iter()
            .map(|label| (label.id(), label.name().to_owned()))
            .collect();
        options.sort_by_key(|(_, name)| name.to_lowercase());
        let state = if project.issue.is_some() {
            PickerState::Refused(super::super::COPIED_PROJECT)
        } else if options.is_empty() {
            PickerState::NoLabels
        } else {
            PickerState::Enabled
        };
        LabelPickerView {
            chosen: chosen.map(Label::id),
            chosen_name: chosen.map_or_else(|| "None".to_owned(), |label| label.name().to_owned()),
            options,
            state,
        }
    }

    fn label_detail(&self, label: &Label) -> LabelDetailView {
        let now = self.clock.now();
        let last = label.tracks().len();
        let tracks: Vec<TrackView> = label
            .tracks()
            .iter()
            .enumerate()
            .map(|(index, id)| {
                let found = self.projects.iter().find(|project| project.id == *id);
                TrackView {
                    project: *id,
                    number: index + 1,
                    name: found.map_or_else(|| self.last_seen_name(*id), |p| p.name.clone()),
                    category: found.map_or(NOT_FOUND, |project| project.category.label()),
                    time_spent: self.journal.time_spent_at(*id, now).to_string(),
                    duration: found
                        .and_then(|project| project.duration)
                        .map_or_else(|| super::MISSING.to_owned(), |d| d.to_string()),
                    found: found.is_some(),
                    can_move_up: index > 0,
                    can_move_down: index + 1 < last,
                }
            })
            .collect();
        let total: Seconds = label
            .tracks()
            .iter()
            .map(|id| self.journal.time_spent_at(*id, now))
            .sum();
        LabelDetailView {
            name: label.name().to_owned(),
            rename: None,
            summary: format!(
                "{} · Duration {} · Time Spent {total}",
                count(last, "track"),
                self.total_duration(label.tracks())
            ),
            tracks,
            note: self.label_note_view(),
        }
    }

    /// The name of a project the scan did not find, from where the journal last saw it.
    fn last_seen_name(&self, id: ProjectId) -> String {
        self.journal
            .record(id)
            .and_then(|record| record.last_path.file_name())
            .map_or_else(
                || "Unknown project".to_owned(),
                |folder| display_name(&folder.to_string_lossy()).to_owned(),
            )
    }
}

/// "1 track", "3 tracks".
fn count(n: usize, noun: &str) -> String {
    if n == 1 {
        format!("1 {noun}")
    } else {
        format!("{n} {noun}s")
    }
}
