//! Notices: what the user should know about something that happened without their asking (the
//! timer switched project, time recovered after a crash). Unlike problems, a rescan keeps them;
//! each stays until dismissed.

use jiff::tz::TimeZone;

use super::App;
use crate::domain::ids::ProjectId;
use crate::domain::journal::Recovered;
use crate::domain::project::display_name;

/// Something to tell the user, kept until dismissed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Notice {
    /// The app ended while the timer ran; its time was kept up to the last heartbeat.
    Recovered(Recovered),
    /// Start on one project stopped the timer of another.
    Switched {
        /// The project whose timer was stopped.
        from: ProjectId,
    },
    /// The duration cache could not be read (the error); every bounce is read again.
    DurationCacheUnreadable(String),
}

impl App {
    /// The notice at `index` was dismissed.
    pub fn dismiss_notice(&mut self, index: usize) {
        if index < self.notices.len() {
            self.notices.remove(index);
        }
    }

    /// The notices, as sentences.
    pub(super) fn notice_texts(&self, time_zone: &TimeZone) -> Vec<String> {
        self.notices
            .iter()
            .map(|notice| match notice {
                Notice::Recovered(Recovered {
                    project,
                    kept,
                    until,
                }) => format!(
                    "The timer on {} was still running when tune_journal last closed. Kept {} of it, up to {}; it is paused now.",
                    self.project_name(*project),
                    kept.hours_and_minutes(),
                    until
                        .to_zoned_datetime(time_zone.clone())
                        .strftime("%d.%m.%y %H:%M"),
                ),
                Notice::Switched { from } => format!(
                    "Stopped the timer on {}; its time is saved.",
                    self.project_name(*from)
                ),
                Notice::DurationCacheUnreadable(error) => format!(
                    "{error}. Durations are read from the bounces again, which takes a moment."
                ),
            })
            .collect()
    }

    /// A project's display name by ID: from the vault, or from where the journal last saw it.
    pub(super) fn project_name(&self, id: ProjectId) -> String {
        if let Some(project) = self.projects.iter().find(|project| project.id == id) {
            return project.name.clone();
        }
        self.journal
            .record(id)
            .and_then(|record| record.last_path.file_name())
            .map_or_else(
                || id.to_string(),
                |folder| display_name(&folder.to_string_lossy()).to_owned(),
            )
    }
}
