//! The note editor's part of the view model.

use crate::domain::markdown::Block;

/// The note editor.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NoteView {
    /// Whose note it is (a project folder or a label ID), so each note keeps its own editor state:
    /// undo never brings back another note's text.
    pub owner: String,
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
