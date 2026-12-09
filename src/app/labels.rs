//! Labels mode (design 5.5): the list of labels, a label's details and tracklist, and every change
//! to labels. Each change is saved at once; a failed save shows in the banner and is retried on the
//! next change, rescan and quit.

use crate::domain::ids::{LabelId, ProjectId};
use crate::domain::labels::listing::{LabelColumn, LabelQuery, LabelSummary};
use crate::domain::labels::{Label, LabelError, Labels, Step};

use super::shortcuts::Step as Arrow;
use super::{App, error_chain};

/// Which half of the app the window shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    /// The project list and the selected project.
    #[default]
    Projects,
    /// The labels and the selected label.
    Labels,
}

/// Labels mode's own state; it is kept while Projects mode is shown.
#[derive(Debug, Default)]
pub(super) struct LabelsScreen {
    pub(super) query: LabelQuery,
    pub(super) selected: Option<LabelId>,
    /// The name field, while a label is being made or renamed.
    pub(super) naming: Option<Naming>,
    /// The label Delete asks about, until it is confirmed or cancelled.
    pub(super) deleting: Option<LabelId>,
    /// The labels have changes a save has not yet written.
    unsaved: bool,
    /// Labels deleted in memory whose note files go once the deletion is saved, so a note is never
    /// lost while its label is still on disk.
    notes_to_delete: Vec<LabelId>,
    /// The banner line of the last failed save, removed when a save succeeds.
    save_failure: Option<String>,
}

/// A label name being typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Naming {
    /// A new label, or the one being renamed.
    pub(super) target: NameTarget,
    /// What is in the field.
    pub(super) text: String,
    /// Why the last Enter did not take the name.
    pub(super) problem: Option<String>,
}

/// What the name field names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NameTarget {
    New,
    Rename(LabelId),
}

impl App {
    /// The Projects | Labels switch.
    pub fn show_mode(&mut self, mode: Mode) {
        self.mode = mode;
    }

    /// A Labels list header click.
    pub fn sort_labels_by(&mut self, column: LabelColumn) {
        self.labels_screen.query.sort_by(column);
    }

    /// A click on a row of the Labels list. The current label's note is saved first; if that fails
    /// (or it changed in another editor) the selection stays, so the typed text is not lost.
    pub fn select_label(&mut self, id: LabelId) {
        if self.change_label_selection(Some(id)) {
            self.cancel_label_name();
        }
    }

    /// Selects `id` and opens its note, once the note open now is saved. Returns whether `id` is
    /// selected now.
    fn change_label_selection(&mut self, id: Option<LabelId>) -> bool {
        if self.labels_screen.selected == id {
            return true;
        }
        self.save_note_now();
        if self.label_note_holds_text() {
            return false;
        }
        self.labels_screen.selected = id;
        self.open_label_note(id);
        true
    }

    /// New label: a name field at the top of the list.
    pub fn start_new_label(&mut self) {
        self.labels_screen.naming = Some(Naming {
            target: NameTarget::New,
            text: String::new(),
            problem: None,
        });
    }

    /// The pencil on the selected label: its name becomes editable.
    pub fn start_renaming_label(&mut self) {
        let Some(label) = self.selected_label() else {
            return;
        };
        self.labels_screen.naming = Some(Naming {
            target: NameTarget::Rename(label.id()),
            text: label.name().to_owned(),
            problem: None,
        });
    }

    /// The label name field changed.
    pub fn edit_label_name(&mut self, text: String) {
        if let Some(naming) = &mut self.labels_screen.naming {
            naming.text = text;
            naming.problem = None;
        }
    }

    /// Escape, or a click elsewhere: nothing is made or renamed.
    pub fn cancel_label_name(&mut self) {
        self.labels_screen.naming = None;
    }

    /// Enter in the name field: makes the label (and selects it) or renames it. A name that cannot
    /// be used keeps the field open with the reason under it. An unchanged name just closes it.
    pub fn confirm_label_name(&mut self) {
        let Some(naming) = &self.labels_screen.naming else {
            return;
        };
        let outcome = match naming.target {
            NameTarget::New => self
                .labels
                .create(&naming.text)
                .map(Some)
                .map_err(|error| error.to_string()),
            NameTarget::Rename(id)
                if self.labels.get(id).map(Label::name) == Some(naming.text.trim()) =>
            {
                self.labels_screen.naming = None;
                return;
            }
            NameTarget::Rename(id) => self
                .labels
                .rename(id, &naming.text)
                .map(|()| None)
                .map_err(|error| error.to_string()),
        };
        match outcome {
            Ok(created) => {
                self.labels_screen.naming = None;
                if let Some(label) = created.and_then(|id| self.labels.get(id)) {
                    // The new label is selected, so the list must show it.
                    if !self.labels_screen.query.matches(label) {
                        self.labels_screen.query.text.clear();
                    }
                    let id = label.id();
                    self.change_label_selection(Some(id));
                }
                self.labels_changed();
            }
            Err(reason) => {
                if let Some(naming) = &mut self.labels_screen.naming {
                    naming.problem = Some(reason);
                }
            }
        }
    }

    /// Delete on the selected label: asks first.
    pub fn request_delete_label(&mut self) {
        self.labels_screen.deleting = self.labels_screen.selected;
    }

    /// The question's Cancel.
    pub fn cancel_delete_label(&mut self) {
        self.labels_screen.deleting = None;
    }

    /// The question's Delete: the label goes, its projects only lose it.
    pub fn confirm_delete_label(&mut self) {
        let Some(id) = self.labels_screen.deleting.take() else {
            return;
        };
        if self.labels.get(id).is_some() {
            self.close_label_note(id);
            self.labels_screen.notes_to_delete.push(id);
        }
        self.change_labels(|labels| labels.delete(id).map(|()| true));
        if self.labels_screen.selected == Some(id) {
            self.labels_screen.selected = None;
            self.labels_screen.naming = None;
        }
    }

    /// × on a track of the selected label: takes the project off it.
    pub fn remove_from_label(&mut self, project: ProjectId) {
        if self
            .selected_label()
            .is_some_and(|label| label.tracks().contains(&project))
        {
            self.change_labels(|labels| labels.assign(project, None));
        }
    }

    /// ↑ or ↓ on a track of the selected label.
    pub fn move_in_label(&mut self, project: ProjectId, step: Step) {
        if let Some(id) = self.labels_screen.selected {
            self.change_labels(|labels| labels.move_track(id, project, step));
        }
    }

    /// → on a track: Projects mode with that project selected and scrolled into view. The filter is
    /// cleared and the All tab chosen when either would hide it. A copied project goes to its first
    /// folder.
    pub fn show_project(&mut self, project: ProjectId) {
        let Some(found) = self.projects.iter().find(|found| found.id == project) else {
            return;
        };
        let path = found.path.clone();
        if !self
            .query
            .apply(&self.projects)
            .iter()
            .any(|shown| shown.path == path)
        {
            self.query.text.clear();
            self.query.category = None;
        }
        self.mode = Mode::Projects;
        self.select(path);
        self.scroll_to_selection = true;
    }

    /// The detail pane's Label drop-down: puts the selected project on the end of `label`'s
    /// tracklist, or takes it off its label (`None`). Not for a copied project, whose ID two
    /// folders share.
    pub fn assign_selected_label(&mut self, label: Option<LabelId>) {
        let Some(project) = self.selected_project() else {
            return;
        };
        if project.issue.is_none() {
            let id = project.id;
            self.change_labels(|labels| labels.assign(id, label));
        }
    }

    /// → after the Label drop-down: Labels mode with the selected project's label selected and
    /// scrolled into view; the labels filter is cleared if it would hide it.
    pub fn show_label(&mut self) {
        let Some(label) = self
            .selected_project()
            .and_then(|project| self.labels.label_of(project.id))
        else {
            return;
        };
        let id = label.id();
        if !self.labels_screen.query.matches(label) {
            self.labels_screen.query.text.clear();
        }
        self.mode = Mode::Labels;
        self.select_label(id);
        self.scroll_to_selection = true;
    }

    /// Whether the list must scroll to the selection this frame; asking clears it.
    pub fn take_scroll_to_selection(&mut self) -> bool {
        std::mem::take(&mut self.scroll_to_selection)
    }

    /// ↓ in Labels mode: the next label as shown; the first when none is selected.
    pub(super) fn select_label_step(&mut self, arrow: Arrow) {
        let shown: Vec<LabelId> = self
            .shown_labels()
            .iter()
            .map(|summary| summary.label.id())
            .collect();
        let current = self
            .labels_screen
            .selected
            .and_then(|selected| shown.iter().position(|id| *id == selected));
        let target = match (current, arrow) {
            (None, Arrow::Next) => shown.first(),
            (None, Arrow::Previous) => shown.last(),
            (Some(index), Arrow::Next) => shown.get(index + 1).or(shown.get(index)),
            (Some(index), Arrow::Previous) => shown.get(index.saturating_sub(1)),
        };
        if let Some(id) = target {
            self.select_label(*id);
        }
    }

    /// The labels the list shows, with their time, filtered and sorted.
    pub(super) fn shown_labels(&self) -> Vec<LabelSummary<'_>> {
        let now = self.clock.now();
        let summaries = self
            .labels
            .iter()
            .map(|label| LabelSummary {
                label,
                time_spent: label
                    .tracks()
                    .iter()
                    .map(|track| self.journal.time_spent_at(*track, now))
                    .sum(),
                duration: self.total_duration(label.tracks()),
            })
            .collect();
        self.labels_screen.query.apply(summaries)
    }

    pub(super) fn selected_label(&self) -> Option<&Label> {
        self.labels.get(self.labels_screen.selected?)
    }

    /// Applies `change`, and if it changed anything, saves and relabels the project list. A refused
    /// change (the label was deleted meanwhile) is shown in the banner.
    fn change_labels(&mut self, change: impl FnOnce(&mut Labels) -> Result<bool, LabelError>) {
        match change(&mut self.labels) {
            Ok(true) => self.labels_changed(),
            Ok(false) => {}
            Err(error) => self.problems.push(error_chain(&error)),
        }
    }

    fn labels_changed(&mut self) {
        for project in &mut self.projects {
            project.label = self
                .labels
                .label_of(project.id)
                .map(|label| label.name().to_owned());
        }
        self.labels_screen.unsaved = true;
        self.save_labels();
    }

    /// Label changes a save has not yet written (it failed).
    pub(super) fn labels_unsaved(&self) -> bool {
        self.labels_screen.unsaved
    }

    /// Writes the labels if they have unsaved changes (a save failed). A failure stays in the
    /// banner until a save succeeds.
    pub fn save_labels(&mut self) {
        if !self.labels_screen.unsaved {
            return;
        }
        match self.label_store.save(&self.labels) {
            Ok(()) => {
                self.labels_screen.unsaved = false;
                if let Some(failed) = self.labels_screen.save_failure.take() {
                    self.problems.retain(|problem| *problem != failed);
                }
                for id in std::mem::take(&mut self.labels_screen.notes_to_delete) {
                    self.delete_label_note_file(id);
                }
            }
            Err(error) => {
                let problem = error_chain(&error);
                if !self.problems.contains(&problem) {
                    self.problems.push(problem.clone());
                }
                self.labels_screen.save_failure = Some(problem);
            }
        }
    }
}

#[cfg(test)]
mod tests;
