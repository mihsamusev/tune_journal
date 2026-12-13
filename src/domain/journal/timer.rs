//! The app-wide timer (design 6.2): at most one project is timed at a time. Every transition takes
//! the time as an argument, so it is pure and tested without a clock. A running span is closed into
//! an [`Interval`] on the project's record when it pauses or stops.
//!
//! ```text
//! Idle ──start(p)──▶ Running{p, since}
//! Running ──pause──▶ Paused{p}           closes [since, now]
//! Paused ──resume──▶ Running{p, now}
//! Running|Paused ──stop──▶ Idle          closes the open span, if any
//! ```

use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};

use super::Journal;
use crate::domain::ids::{ProjectId, Seconds};

/// A closed span of worked time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Interval {
    start: Timestamp,
    end: Timestamp,
}

impl Interval {
    /// From `start` to `end`. An `end` before `start` (the clock was set back) gives an empty span,
    /// never a negative one.
    fn closed(start: Timestamp, end: Timestamp) -> Self {
        Self {
            start,
            end: end.max(start),
        }
    }

    /// Its exact length, never negative. Spans are added up exactly and cut to whole seconds only
    /// once, for display, so many short spans lose no fractions of a second.
    pub fn duration(self) -> SignedDuration {
        span(self.start, self.end)
    }

    /// When it started.
    pub fn start(self) -> Timestamp {
        self.start
    }

    /// When it ended; never before [`Interval::start`].
    pub fn end(self) -> Timestamp {
        self.end
    }
}

/// From `start` to `end`; zero if `end` is not after `start`.
fn span(start: Timestamp, end: Timestamp) -> SignedDuration {
    end.duration_since(start).max(SignedDuration::ZERO)
}

/// `duration` in whole seconds, rounded down.
pub(super) fn whole_seconds(duration: SignedDuration) -> Seconds {
    Seconds::new(duration.as_secs().max(0).unsigned_abs())
}

/// Whole seconds from `start` to `end`; zero if `end` is not after `start`.
fn seconds_between(start: Timestamp, end: Timestamp) -> Seconds {
    whole_seconds(span(start, end))
}

/// The timer when it is not idle (idle is no timer at all).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "lowercase", deny_unknown_fields)]
pub enum Timer {
    /// Counting time for `project` since `since`.
    Running {
        /// The project timed.
        project: ProjectId,
        /// When this span started.
        since: Timestamp,
        /// When the app last confirmed it was still running; a crash keeps time up to here.
        heartbeat: Timestamp,
    },
    /// Stopped counting for `project`; Resume starts a new span.
    Paused {
        /// The project timed.
        project: ProjectId,
    },
}

impl Timer {
    /// The project it times.
    pub fn project(&self) -> ProjectId {
        match *self {
            Self::Running { project, .. } | Self::Paused { project } => project,
        }
    }

    /// Whether it is counting.
    pub fn is_running(&self) -> bool {
        matches!(self, Self::Running { .. })
    }
}

/// What crash recovery kept of a timer that was running when the app ended without pausing it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Recovered {
    /// The project timed.
    pub project: ProjectId,
    /// The span kept, up to the last heartbeat.
    pub kept: Seconds,
    /// The last heartbeat, where the span was closed.
    pub until: Timestamp,
}

/// A timer transition that cannot happen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum TimerError {
    /// The project has no record, so its time would have nowhere to go.
    #[error("project {0} is not in the journal")]
    UnknownProject(ProjectId),
}

impl Journal {
    /// The timer, or `None` when idle.
    pub fn timer(&self) -> Option<&Timer> {
        self.timer.as_ref()
    }

    /// The running span of `project` at `now`, not yet in its intervals; zero unless it is timed
    /// and running.
    pub fn running_seconds(&self, project: ProjectId, now: Timestamp) -> Seconds {
        whole_seconds(self.running_span(project, now))
    }

    /// Time spent on `project` at `now`: its closed time plus a running span, added up exactly
    /// before cutting to whole seconds (so the clock never steps back when the timer pauses).
    pub fn time_spent_at(&self, project: ProjectId, now: Timestamp) -> Seconds {
        let Some(record) = self.projects.get(&project) else {
            return Seconds::default();
        };
        record.imported_seconds
            + whole_seconds(
                record
                    .worked()
                    .saturating_add(self.running_span(project, now)),
            )
    }

    fn running_span(&self, project: ProjectId, now: Timestamp) -> SignedDuration {
        match self.timer {
            Some(Timer::Running {
                project: timed,
                since,
                ..
            }) if timed == project => span(since, now),
            _ => SignedDuration::ZERO,
        }
    }

    /// Every span worked up to `now`, with its project: the closed intervals, then a running
    /// timer's open span (from its start to `now`).
    pub fn worked_spans(&self, now: Timestamp) -> impl Iterator<Item = (ProjectId, Interval)> + '_ {
        let closed = self.projects.iter().flat_map(|(&project, record)| {
            record
                .intervals
                .iter()
                .map(move |&interval| (project, interval))
        });
        let running = match self.timer {
            Some(Timer::Running { project, since, .. }) => {
                Some((project, Interval::closed(since, now)))
            }
            _ => None,
        };
        closed.chain(running)
    }

    /// Starts timing `project`, which must have a record. A paused timer on it resumes, a running
    /// one goes on. A timer on another project is stopped first, its time kept, and that project
    /// is returned.
    pub fn start_timer(
        &mut self,
        project: ProjectId,
        now: Timestamp,
    ) -> Result<Option<ProjectId>, TimerError> {
        if !self.projects.contains_key(&project) {
            return Err(TimerError::UnknownProject(project));
        }
        let stopped = match self.timer {
            Some(timer) if timer.project() == project && timer.is_running() => return Ok(None),
            Some(timer) if timer.project() != project => {
                self.stop_timer(now);
                Some(timer.project())
            }
            _ => None,
        };
        self.timer = Some(Timer::Running {
            project,
            since: now,
            heartbeat: now,
        });
        Ok(stopped)
    }

    /// Pauses a running timer, closing its span at `now`.
    pub fn pause_timer(&mut self, now: Timestamp) {
        if let Some(Timer::Running { project, since, .. }) = self.timer {
            self.close_span(project, since, now);
            self.timer = Some(Timer::Paused { project });
        }
    }

    /// Resumes a paused timer from `now`.
    pub fn resume_timer(&mut self, now: Timestamp) {
        if let Some(Timer::Paused { project }) = self.timer {
            self.timer = Some(Timer::Running {
                project,
                since: now,
                heartbeat: now,
            });
        }
    }

    /// Stops the timer, closing a running span at `now`.
    pub fn stop_timer(&mut self, now: Timestamp) {
        self.pause_timer(now);
        self.timer = None;
    }

    /// Records that a running timer is still running at `now` (design: every 60 s).
    pub fn beat(&mut self, now: Timestamp) {
        if let Some(Timer::Running { heartbeat, .. }) = &mut self.timer {
            *heartbeat = now.max(*heartbeat);
        }
    }

    /// At startup: a timer still running means the app ended without pausing it (a crash). Its span
    /// is closed at the last heartbeat and it is left paused.
    pub fn recover_timer(&mut self) -> Option<Recovered> {
        let Some(Timer::Running {
            project,
            since,
            heartbeat,
        }) = self.timer
        else {
            return None;
        };
        self.close_span(project, since, heartbeat);
        self.timer = Some(Timer::Paused { project });
        Some(Recovered {
            project,
            kept: seconds_between(since, heartbeat),
            until: heartbeat.max(since),
        })
    }

    fn close_span(&mut self, project: ProjectId, start: Timestamp, end: Timestamp) {
        // The record is there: `start_timer` and `from_json` refuse a timer without one, and records
        // are never removed.
        if let Some(record) = self.projects.get_mut(&project) {
            record.intervals.push(Interval::closed(start, end));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::journal::ProjectRecord;

    fn id(n: u128) -> ProjectId {
        ProjectId::parse(&uuid::Uuid::from_u128(n).to_string()).unwrap()
    }

    /// Projects 1 and 2 with an hour of earlier time each.
    fn journal() -> Journal {
        Journal::from_records([1, 2].map(|n| {
            (
                id(n),
                ProjectRecord::new(format!("/v/{n}").into(), Seconds::new(3_600)),
            )
        }))
    }

    fn at(second: i64) -> Timestamp {
        Timestamp::from_second(1_764_770_520 + second).unwrap()
    }

    #[test]
    fn pausing_keeps_the_span_and_stops_time_accumulating() {
        let mut journal = journal();
        journal.start_timer(id(1), at(0)).unwrap();
        journal.pause_timer(at(600));
        assert_eq!(journal.time_spent(id(1)), Seconds::new(4_200));
        assert_eq!(journal.running_seconds(id(1), at(9_000)), Seconds::new(0));
        assert_eq!(journal.timer(), Some(&Timer::Paused { project: id(1) }));
    }

    #[test]
    fn resume_and_stop_add_the_second_span() {
        let mut journal = journal();
        journal.start_timer(id(1), at(0)).unwrap();
        journal.pause_timer(at(600));
        journal.resume_timer(at(1_000));
        journal.stop_timer(at(1_060));
        assert_eq!(journal.time_spent(id(1)), Seconds::new(4_260));
        assert_eq!(journal.timer(), None);
    }

    #[test]
    fn a_running_span_counts_until_it_is_closed() {
        let mut journal = journal();
        journal.start_timer(id(1), at(0)).unwrap();
        assert_eq!(journal.running_seconds(id(1), at(90)), Seconds::new(90));
        assert_eq!(journal.running_seconds(id(2), at(90)), Seconds::new(0));
        assert_eq!(journal.time_spent(id(1)), Seconds::new(3_600));
    }

    #[test]
    fn starting_another_project_stops_the_first_and_says_which() {
        let mut journal = journal();
        journal.start_timer(id(1), at(0)).unwrap();
        assert_eq!(journal.start_timer(id(2), at(300)), Ok(Some(id(1))));
        assert_eq!(journal.time_spent(id(1)), Seconds::new(3_900));
        assert_eq!(journal.running_seconds(id(2), at(360)), Seconds::new(60));
    }

    #[test]
    fn start_resumes_a_paused_timer_and_leaves_a_running_one_alone() {
        let mut journal = journal();
        journal.start_timer(id(1), at(0)).unwrap();
        assert_eq!(journal.start_timer(id(1), at(100)), Ok(None));
        assert_eq!(journal.running_seconds(id(1), at(200)), Seconds::new(200));
        journal.pause_timer(at(200));
        assert_eq!(journal.start_timer(id(1), at(500)), Ok(None));
        assert_eq!(journal.running_seconds(id(1), at(560)), Seconds::new(60));
    }

    #[test]
    fn a_project_without_a_record_cannot_be_timed() {
        let mut journal = journal();
        assert_eq!(
            journal.start_timer(id(9), at(0)),
            Err(TimerError::UnknownProject(id(9)))
        );
        assert_eq!(journal.timer(), None);
    }

    #[test]
    fn recovery_keeps_time_up_to_the_last_heartbeat_and_pauses() {
        let mut journal = journal();
        journal.start_timer(id(1), at(0)).unwrap();
        journal.beat(at(60));
        journal.beat(at(120));
        let recovered = journal.recover_timer();
        assert_eq!(
            recovered,
            Some(Recovered {
                project: id(1),
                kept: Seconds::new(120),
                until: at(120),
            })
        );
        assert_eq!(journal.time_spent(id(1)), Seconds::new(3_720));
        assert_eq!(journal.timer(), Some(&Timer::Paused { project: id(1) }));
    }

    #[test]
    fn nothing_is_recovered_from_a_paused_or_idle_timer() {
        let mut journal = journal();
        assert_eq!(journal.recover_timer(), None);
        journal.start_timer(id(1), at(0)).unwrap();
        journal.pause_timer(at(10));
        assert_eq!(journal.recover_timer(), None);
    }

    #[test]
    fn a_clock_set_back_adds_no_time_rather_than_negative_time() {
        let mut journal = journal();
        journal.start_timer(id(1), at(600)).unwrap();
        assert_eq!(journal.running_seconds(id(1), at(0)), Seconds::new(0));
        journal.stop_timer(at(0));
        assert_eq!(journal.time_spent(id(1)), Seconds::new(3_600));
    }

    #[test]
    fn the_timer_is_saved_as_the_design_shows() {
        let mut journal = journal();
        journal.start_timer(id(1), at(0)).unwrap();
        journal.beat(at(60));
        let json: serde_json::Value = serde_json::from_str(&journal.to_json().unwrap()).unwrap();
        assert_eq!(
            json["timer"],
            serde_json::json!({
                "state": "running",
                "project": id(1).to_string(),
                "since": "2025-12-03T14:02:00Z",
                "heartbeat": "2025-12-03T14:03:00Z",
            })
        );
    }

    fn at_millis(millis: i64) -> Timestamp {
        at(0) + SignedDuration::from_millis(millis)
    }

    #[test]
    fn fractions_of_a_second_add_up_across_spans() {
        let mut journal = journal();
        for start in [0, 10_000] {
            journal.start_timer(id(1), at_millis(start)).unwrap();
            journal.pause_timer(at_millis(start + 1_900));
        }
        assert_eq!(journal.time_spent(id(1)), Seconds::new(3_603));
    }

    #[test]
    fn the_clock_does_not_step_back_when_the_timer_pauses() {
        let mut journal = journal();
        journal.start_timer(id(1), at_millis(0)).unwrap();
        journal.pause_timer(at_millis(1_900));
        journal.resume_timer(at_millis(5_000));
        let running = journal.time_spent_at(id(1), at_millis(6_900));
        journal.pause_timer(at_millis(6_900));
        assert_eq!(
            (running, journal.time_spent_at(id(1), at_millis(6_900))),
            (Seconds::new(3_603), Seconds::new(3_603))
        );
    }
}
