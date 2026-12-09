//! Each project's duration, from its latest bounce (design 5, 6.7): taken from the cache when the
//! file is unchanged, otherwise read in the background and filled in as results arrive.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::{App, error_chain};
use crate::domain::duration::{Cached, TotalDuration, TrackDuration};
use crate::domain::ids::ProjectId;
use crate::durations::{DurationRequest, Outcome};

impl App {
    /// After a scan: fills in the durations the cache knows and asks for the others. After a
    /// `complete` scan (no problems), bounces no longer any project's latest are forgotten; a scan
    /// that missed folders (a drive gone for a moment) must not empty the cache.
    pub(super) fn update_durations(&mut self, complete: bool) {
        let missing = self.fill_durations();
        let to_read: Vec<DurationRequest> = missing
            .into_iter()
            .filter(|request| self.reading.insert(request.clone()))
            .collect();
        self.duration_reader.request(to_read);
        if complete {
            let latest = self.latest_bounces();
            let latest: BTreeSet<&Path> = latest.iter().map(PathBuf::as_path).collect();
            if self.durations.keep_only(&latest) {
                self.save_durations();
            }
        }
    }

    /// Every frame: files the background reader answered. A file that was not read is asked for
    /// again by the next scan; one no longer any project's latest bounce is not kept. The cache is
    /// saved once nothing is left to read, not after every file.
    pub(super) fn poll_durations(&mut self) {
        let answered = self.duration_reader.take_read();
        if answered.is_empty() {
            return;
        }
        let latest = self.latest_bounces();
        for (request, outcome) in answered {
            self.reading.remove(&request);
            if let Outcome::Read(duration) = outcome
                && latest.contains(&request.file)
            {
                self.durations
                    .record(request.file, request.modified, duration);
            }
        }
        self.fill_durations();
        if self.reading.is_empty() {
            self.save_durations();
        }
    }

    /// Each project's latest bounce file.
    fn latest_bounces(&self) -> BTreeSet<PathBuf> {
        self.projects
            .iter()
            .filter_map(|project| {
                project
                    .latest_bounce()
                    .map(|bounce| project.path.join(&bounce.file_name))
            })
            .collect()
    }

    /// The duration of project `id`; `None` when unknown or the scan did not find it.
    pub(super) fn duration_of(&self, id: ProjectId) -> Option<TrackDuration> {
        self.projects
            .iter()
            .find(|project| project.id == id)
            .and_then(|project| project.duration)
    }

    /// The total length of `tracks`.
    pub(super) fn total_duration(&self, tracks: &[ProjectId]) -> TotalDuration {
        tracks.iter().map(|id| self.duration_of(*id)).sum()
    }

    /// Whether durations are still being read (the window keeps redrawing to show them).
    pub fn durations_pending(&self) -> bool {
        !self.reading.is_empty()
    }

    /// Sets each project's duration from the cache; returns the latest bounces it does not know.
    fn fill_durations(&mut self) -> Vec<DurationRequest> {
        let mut missing = Vec::new();
        for project in &mut self.projects {
            project.duration = None;
            let Some(bounce) = project.latest_bounce() else {
                continue;
            };
            let file = project.path.join(&bounce.file_name);
            match self.durations.get(&file, bounce.modified) {
                Cached::Read(duration) => project.duration = duration,
                Cached::Missing => missing.push(DurationRequest {
                    file,
                    modified: bounce.modified,
                }),
            }
        }
        missing
    }

    /// Writes the cache. A failure goes to the banner; the durations stay shown, and the next scan
    /// reads the files again if the cache is gone.
    fn save_durations(&mut self) {
        if let Err(error) = self.duration_store.save(&self.durations) {
            let problem = error_chain(&error);
            if !self.problems.contains(&problem) {
                self.problems.push(problem);
            }
        }
    }
}

#[cfg(test)]
mod tests;
