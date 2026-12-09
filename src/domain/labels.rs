//! Labels: named groups of projects that each stand for one release (design 5.5, 6.6).

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use super::ids::{LabelId, ProjectId};

pub mod listing;

/// Every label, in the order they were created. Two rules always hold: no two labels share a name
/// (ignoring case), and a project is on at most one label, once.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Labels {
    labels: Vec<Label>,
}

/// A label and its tracklist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Label {
    id: LabelId,
    name: LabelName,
    tracks: Vec<ProjectId>,
}

impl Label {
    /// Its identity.
    pub fn id(&self) -> LabelId {
        self.id
    }

    /// Its name, trimmed and not empty.
    pub fn name(&self) -> &str {
        &self.name.0
    }

    /// Its projects, in tracklist order.
    pub fn tracks(&self) -> &[ProjectId] {
        &self.tracks
    }
}

/// A label name: trimmed, not empty.
#[derive(Debug, Clone, PartialEq, Eq)]
struct LabelName(String);

impl LabelName {
    fn parse(text: &str) -> Result<Self, NameError> {
        match text.trim() {
            "" => Err(NameError::Empty),
            name => Ok(Self(name.to_owned())),
        }
    }

    /// Two names are the same label name when these match.
    fn key(&self) -> String {
        self.0.to_lowercase()
    }
}

/// Which way a track moves in its tracklist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Towards the top.
    Up,
    /// Towards the bottom.
    Down,
}

impl Labels {
    /// The format version this build writes.
    pub const VERSION: u32 = 1;

    /// Every label, oldest first.
    pub fn iter(&self) -> impl Iterator<Item = &Label> {
        self.labels.iter()
    }

    /// The label with this ID, if there is one.
    pub fn get(&self, id: LabelId) -> Option<&Label> {
        self.labels.iter().find(|label| label.id == id)
    }

    /// The label `project` is on, if any.
    pub fn label_of(&self, project: ProjectId) -> Option<&Label> {
        self.labels
            .iter()
            .find(|label| label.tracks.contains(&project))
    }

    /// Adds an empty label named `name` (trimmed) and returns its ID.
    pub fn create(&mut self, name: &str) -> Result<LabelId, NameError> {
        let name = self.free_name(name, None)?;
        let id = LabelId::random();
        self.labels.push(Label {
            id,
            name,
            tracks: Vec::new(),
        });
        Ok(id)
    }

    /// Renames a label. Its own name in another case is free, so `winter ep` can become `Winter EP`.
    pub fn rename(&mut self, id: LabelId, name: &str) -> Result<(), LabelError> {
        let name = self.free_name(name, Some(id))?;
        self.label_mut(id)?.name = name;
        Ok(())
    }

    /// Deletes a label. Its projects are only taken off it.
    pub fn delete(&mut self, id: LabelId) -> Result<(), LabelError> {
        let before = self.labels.len();
        self.labels.retain(|label| label.id != id);
        if self.labels.len() == before {
            return Err(LabelError::Unknown(id));
        }
        Ok(())
    }

    /// Puts `project` on the end of `label`'s tracklist, taking it off the label it was on; `None`
    /// takes it off its label. Returns whether anything changed: a project already on `label` keeps
    /// its place.
    pub fn assign(
        &mut self,
        project: ProjectId,
        label: Option<LabelId>,
    ) -> Result<bool, LabelError> {
        let current = self.label_of(project).map(Label::id);
        if current == label {
            return Ok(false);
        }
        if let Some(target) = label {
            self.label_mut(target)?.tracks.push(project);
        }
        if let Some(old) = current {
            self.label_mut(old)?
                .tracks
                .retain(|track| *track != project);
        }
        Ok(true)
    }

    /// Moves `project` one place up or down `label`'s tracklist. Returns whether it moved: at the
    /// end it is heading for, or when it is not on `label`, nothing changes.
    pub fn move_track(
        &mut self,
        label: LabelId,
        project: ProjectId,
        step: Step,
    ) -> Result<bool, LabelError> {
        let tracks = &mut self.label_mut(label)?.tracks;
        let Some(from) = tracks.iter().position(|track| *track == project) else {
            return Ok(false);
        };
        let to = match step {
            Step::Up => from.checked_sub(1),
            Step::Down => from.checked_add(1).filter(|to| *to < tracks.len()),
        };
        let Some(to) = to else {
            return Ok(false);
        };
        tracks.swap(from, to);
        Ok(true)
    }

    /// `name` parsed, unless another label than `except` has it already.
    fn free_name(&self, name: &str, except: Option<LabelId>) -> Result<LabelName, NameError> {
        let name = LabelName::parse(name)?;
        let key = name.key();
        match self
            .labels
            .iter()
            .find(|label| Some(label.id) != except && label.name.key() == key)
        {
            Some(taken) => Err(NameError::Taken(taken.name.0.clone())),
            None => Ok(name),
        }
    }

    fn label_mut(&mut self, id: LabelId) -> Result<&mut Label, LabelError> {
        self.labels
            .iter_mut()
            .find(|label| label.id == id)
            .ok_or(LabelError::Unknown(id))
    }

    /// Serialises the labels as pretty JSON.
    pub fn to_json(&self) -> Result<String, LabelsFormatError> {
        let file = LabelsFile {
            version: Self::VERSION,
            labels: self
                .labels
                .iter()
                .map(|label| LabelRecord {
                    id: label.id,
                    name: label.name.0.clone(),
                    tracks: label.tracks.clone(),
                })
                .collect(),
        };
        serde_json::to_string_pretty(&file).map_err(LabelsFormatError::Json)
    }

    /// Parses labels JSON (T3), refusing an unknown version, unknown fields, an empty name, a name or
    /// label ID used twice and a project listed twice. Names are trimmed.
    pub fn from_json(text: &str) -> Result<Self, LabelsFormatError> {
        let file: LabelsFile = serde_json::from_str(text).map_err(LabelsFormatError::Json)?;
        if file.version != Self::VERSION {
            return Err(LabelsFormatError::UnsupportedVersion(file.version));
        }
        let mut labels = Self::default();
        let mut tracks_seen = HashSet::new();
        for record in file.labels {
            if labels.get(record.id).is_some() {
                return Err(LabelsFormatError::DuplicateId(record.id));
            }
            let name = labels
                .free_name(&record.name, None)
                .map_err(|error| match error {
                    NameError::Empty => LabelsFormatError::EmptyName(record.id),
                    NameError::Taken(name) => LabelsFormatError::DuplicateName(name),
                })?;
            if let Some(twice) = record
                .tracks
                .iter()
                .find(|track| !tracks_seen.insert(**track))
            {
                return Err(LabelsFormatError::ListedTwice(*twice));
            }
            labels.labels.push(Label {
                id: record.id,
                name,
                tracks: record.tracks,
            });
        }
        Ok(labels)
    }
}

/// `labels.json` as written. Unknown fields are refused, as for the journal (design 6.1).
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LabelsFile {
    version: u32,
    labels: Vec<LabelRecord>,
}

/// One label in `labels.json`.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LabelRecord {
    id: LabelId,
    name: String,
    tracks: Vec<ProjectId>,
}

/// A name that cannot be used for a label; shown under the name field.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NameError {
    /// Nothing but spaces.
    #[error("a label needs a name")]
    Empty,
    /// Another label has it, ignoring case; holds that label's name.
    #[error("there is a label {0:?} already")]
    Taken(String),
}

/// A label change that cannot be made.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LabelError {
    /// No label has this ID (deleted meanwhile).
    #[error("label {0} no longer exists")]
    Unknown(LabelId),
    /// The new name cannot be used.
    #[error(transparent)]
    Name(#[from] NameError),
}

/// Labels text that cannot be read or written.
#[derive(Debug, thiserror::Error)]
pub enum LabelsFormatError {
    /// Not valid labels JSON, or a field this build does not know.
    #[error("invalid labels JSON")]
    Json(#[source] serde_json::Error),
    /// Written by a newer (or unknown) version of the app.
    #[error("labels format version {0} is not supported (expected {expected})", expected = Labels::VERSION)]
    UnsupportedVersion(u32),
    /// A label with an empty name.
    #[error("label {0} has no name")]
    EmptyName(LabelId),
    /// Two labels share a name, ignoring case.
    #[error("two labels are named {0:?}")]
    DuplicateName(String),
    /// Two labels share an ID.
    #[error("two labels have the ID {0}")]
    DuplicateId(LabelId),
    /// A project is listed twice, on one label or on two.
    #[error("project {0} is listed twice")]
    ListedTwice(ProjectId),
}

#[cfg(test)]
mod tests;
