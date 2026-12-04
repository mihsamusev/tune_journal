//! The timer (design 6.2) in the app: Start, Pause/Resume and Stop, saved on every change; a
//! heartbeat while it runs.

use jiff::SignedDuration;

use super::notices::Notice;
use super::{App, error_chain};
use crate::domain::ids::Seconds;
use crate::domain::journal::Timer;
use crate::domain::project::Project;

/// How often a running timer's heartbeat is saved: at most this much is lost to a crash.
pub const HEARTBEAT: SignedDuration = SignedDuration::from_secs(60);

/// The timer in the header, wherever you are in the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimerView {
    /// The project timed.
    pub project_name: String,
    /// Its total time spent, `hh:mm:ss`, counting while it runs.
    pub time: String,
    /// Running, not paused.
    pub running: bool,
}

/// The timer buttons next to the selected project's time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimerControls {
    /// Start timing this project (stopping another's timer, if one is on); disabled with the reason
    /// if it cannot be timed.
    Start {
        /// Why not, if it cannot.
        refused: Option<String>,
    },
    /// Its timer runs: Pause and Stop.
    Running,
    /// Its timer is paused: Resume and Stop.
    Paused,
}

impl App {
    /// Start, next to the selected project's time. Another project's timer is stopped first and a
    /// notice says so.
    pub fn start_timer(&mut self) {
        let Some(project) = self.selected_project() else {
            return;
        };
        if let Some(reason) = start_refused(project) {
            self.problems.push(reason);
            return;
        }
        let id = project.id;
        match self.journal.start_timer(id, self.clock.now()) {
            Ok(Some(from)) => self.notices.push(Notice::Switched { from }),
            Ok(None) => {}
            Err(error) => {
                self.problems.push(error_chain(&error));
                return;
            }
        }
        self.timer_changed();
    }

    /// Pause, or Resume when paused (header and detail pane).
    pub fn pause_or_resume_timer(&mut self) {
        let now = self.clock.now();
        match self.journal.timer() {
            Some(Timer::Running { .. }) => self.journal.pause_timer(now),
            Some(Timer::Paused { .. }) => self.journal.resume_timer(now),
            None => return,
        }
        self.timer_changed();
    }

    /// Stop (header and detail pane): the time is kept and the timer is idle.
    pub fn stop_timer(&mut self) {
        if self.journal.timer().is_none() {
            return;
        }
        self.journal.stop_timer(self.clock.now());
        self.timer_changed();
    }

    /// Whether the timer runs (the UI then redraws often enough for its clock to tick).
    pub fn timer_running(&self) -> bool {
        self.journal.timer().is_some_and(Timer::is_running)
    }

    /// Called every frame: saves a heartbeat every [`HEARTBEAT`] while the timer runs.
    pub(super) fn poll_timer(&mut self) {
        let now = self.clock.now();
        if let Some(Timer::Running { heartbeat, .. }) = self.journal.timer()
            && now.duration_since(*heartbeat) >= HEARTBEAT
        {
            self.journal.beat(now);
            self.unsaved = true;
            self.save_journal();
        }
    }

    /// The app is closing: a running timer is paused now, so its time is kept to the second and
    /// nothing counts while the app is closed.
    pub(super) fn pause_timer_for_quit(&mut self) {
        if self.timer_running() {
            self.journal.pause_timer(self.clock.now());
            self.timer_changed();
        }
    }

    /// Saves the journal if it has unsaved changes. A failure is shown (once) and retried at the
    /// next save: the next heartbeat, transition or refresh.
    pub(super) fn save_journal(&mut self) {
        if !self.unsaved {
            return;
        }
        match self.store.save(&self.journal) {
            Ok(()) => {
                self.unsaved = false;
                // The banner said the time was not saved; now it is.
                if let Some(failed) = self.save_failure.take() {
                    self.problems.retain(|problem| *problem != failed);
                }
            }
            Err(error) => {
                let problem = error_chain(&error);
                if !self.problems.contains(&problem) {
                    self.problems.push(problem.clone());
                }
                self.save_failure = Some(problem);
            }
        }
    }

    /// After a transition: the projects' times include the span just closed, and it is saved.
    fn timer_changed(&mut self) {
        for project in &mut self.projects {
            project.time_spent = self.journal.time_spent(project.id);
        }
        self.unsaved = true;
        self.save_journal();
    }

    /// `project`'s time as shown now: its closed time plus a running span.
    pub(super) fn shown_time(&self, project: &Project) -> Seconds {
        self.journal.time_spent_at(project.id, self.clock.now())
    }

    /// The header's timer.
    pub(super) fn timer_view(&self) -> Option<TimerView> {
        let timer = self.journal.timer()?;
        let id = timer.project();
        let time = self.journal.time_spent_at(id, self.clock.now());
        Some(TimerView {
            project_name: self.project_name(id),
            time: time.clock(),
            running: timer.is_running(),
        })
    }

    /// The timer buttons for `project`, and its time as the detail pane shows it (with seconds
    /// while its timer is on).
    pub(super) fn timer_controls(&self, project: &Project) -> (TimerControls, String) {
        let time = self.shown_time(project);
        match self.journal.timer() {
            Some(timer) if timer.project() == project.id && project.issue.is_none() => {
                let controls = if timer.is_running() {
                    TimerControls::Running
                } else {
                    TimerControls::Paused
                };
                (controls, time.clock())
            }
            _ => (
                TimerControls::Start {
                    refused: start_refused(project),
                },
                time.to_string(),
            ),
        }
    }
}

/// Why `project` cannot be timed: a copied project shares its time with the copy.
fn start_refused(project: &Project) -> Option<String> {
    project
        .issue
        .as_ref()
        .map(|_| "It is a copied project: delete one copy's .ableton-timer-id first.".to_owned())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use jiff::Timestamp;
    use jiff::tz::TimeZone;

    use super::*;
    use crate::app::{Adapters, DetailView, ListView};
    use crate::domain::category::Category;
    use crate::domain::journal::{Journal, ProjectRecord};
    use crate::testing::{FakeClock, FakeScanner, FakeStore, adapters, found, id, layout};

    const A: &str = "/vault/__in_progress/a Project";
    const B: &str = "/vault/__in_progress/b Project";

    struct Fixture {
        app: App,
        clock: FakeClock,
        store: FakeStore,
        scanner: FakeScanner,
    }

    /// Projects `a` and `b` (an hour each, from `ableton-timer`) with `journal` saved before the app
    /// starts; `a` selected.
    fn fixture_with(journal: Option<Journal>) -> Fixture {
        let scanner = FakeScanner::default();
        scanner.0.borrow_mut().extend([
            found(1, "a Project", Category::InProgress, 0),
            found(2, "b Project", Category::InProgress, 0),
        ]);
        let (clock, store) = (FakeClock::default(), FakeStore::default());
        *store.saved.borrow_mut() = Some(journal.unwrap_or_else(hour_each));
        let adapters = Adapters {
            clock: Box::new(clock.clone()),
            ..adapters(scanner.clone(), store.clone())
        };
        let mut app = App::start(layout(), adapters, || Ok(None)).unwrap();
        app.select(A.into());
        Fixture {
            app,
            clock,
            store,
            scanner,
        }
    }

    fn fixture() -> Fixture {
        fixture_with(None)
    }

    fn hour_each() -> Journal {
        Journal::from_records([(1, A), (2, B)].map(|(n, path)| {
            (
                id(n),
                ProjectRecord::new(PathBuf::from(path), Seconds::new(3_600)),
            )
        }))
    }

    fn view(app: &App) -> ListView {
        app.view(&TimeZone::UTC)
    }

    fn detail(app: &App) -> DetailView {
        view(app).detail.unwrap()
    }

    fn saved(store: &FakeStore) -> Journal {
        store.saved.borrow().clone().unwrap()
    }

    fn minutes(clock: &FakeClock, minutes: i64) {
        clock.advance_millis(minutes * 60_000);
    }

    #[test]
    fn a_started_timer_is_saved_and_counts_in_the_header() {
        let Fixture {
            mut app,
            clock,
            store,
            ..
        } = fixture();
        app.start_timer();
        assert_eq!(saved(&store).timer().map(Timer::project), Some(id(1)));
        minutes(&clock, 2);
        assert_eq!(
            view(&app).timer,
            Some(TimerView {
                project_name: "a".to_owned(),
                time: "01:02:00".to_owned(),
                running: true,
            })
        );
    }

    #[test]
    fn the_list_and_the_detail_pane_count_while_it_runs() {
        let Fixture { mut app, clock, .. } = fixture();
        app.start_timer();
        minutes(&clock, 2);
        let (row, detail) = (view(&app).rows[0].clone(), detail(&app));
        assert_eq!(
            (
                row.time_spent.as_str(),
                detail.time_spent.as_str(),
                detail.timer
            ),
            ("01:02", "01:02:00", TimerControls::Running)
        );
    }

    #[test]
    fn pause_resume_and_stop_are_each_saved() {
        let Fixture {
            mut app,
            clock,
            store,
            ..
        } = fixture();
        app.start_timer();
        minutes(&clock, 10);
        app.pause_or_resume_timer();
        assert_eq!(saved(&store).time_spent(id(1)), Seconds::new(4_200));
        assert_eq!(detail(&app).timer, TimerControls::Paused);
        minutes(&clock, 30);
        app.pause_or_resume_timer();
        minutes(&clock, 5);
        app.stop_timer();
        let journal = saved(&store);
        assert_eq!(
            (journal.time_spent(id(1)), journal.timer()),
            (Seconds::new(4_500), None)
        );
        assert_eq!(detail(&app).timer, TimerControls::Start { refused: None });
    }

    #[test]
    fn the_list_keeps_the_time_after_the_timer_stops() {
        let Fixture { mut app, clock, .. } = fixture();
        app.start_timer();
        minutes(&clock, 10);
        app.stop_timer();
        minutes(&clock, 10);
        assert_eq!(view(&app).rows[0].time_spent, "01:10");
    }

    #[test]
    fn starting_another_project_stops_the_first_and_says_so_until_dismissed() {
        let Fixture { mut app, clock, .. } = fixture();
        app.start_timer();
        minutes(&clock, 1);
        app.select(B.into());
        app.start_timer();
        assert_eq!(view(&app).timer.unwrap().project_name, "b");
        assert_eq!(
            view(&app).notices,
            ["Stopped the timer on a; its time is saved."]
        );
        app.refresh();
        app.dismiss_notice(0);
        assert_eq!(view(&app).notices, Vec::<String>::new());
    }

    #[test]
    fn a_heartbeat_is_saved_every_minute_while_it_runs() {
        let Fixture {
            mut app,
            clock,
            store,
            ..
        } = fixture();
        app.start_timer();
        let heartbeat = |store: &FakeStore| match saved(store).timer() {
            Some(Timer::Running { heartbeat, .. }) => *heartbeat,
            other => panic!("{other:?}"),
        };
        let started = heartbeat(&store);
        clock.advance_millis(59_000);
        app.tick();
        assert_eq!(heartbeat(&store), started);
        clock.advance_millis(1_000);
        app.tick();
        assert_eq!(heartbeat(&store), clock.0.get());
    }

    #[test]
    fn a_timer_left_running_is_kept_up_to_its_heartbeat_and_paused_at_start() {
        let mut journal = hour_each();
        let since = Timestamp::from_second(1_764_770_520 - 3_600).unwrap();
        journal.start_timer(id(1), since).unwrap();
        journal.beat(since + SignedDuration::from_mins(12));
        let Fixture { app, store, .. } = fixture_with(Some(journal));
        assert_eq!(
            view(&app).notices,
            [
                "The timer on a was still running when tune_journal last closed. Kept 0 h 12 min of it, up to 03.12.25 13:14; it is paused now."
            ]
        );
        let journal = saved(&store);
        assert_eq!(
            (journal.time_spent(id(1)), journal.timer()),
            (Seconds::new(4_320), Some(&Timer::Paused { project: id(1) }))
        );
    }

    #[test]
    fn quitting_pauses_a_running_timer_to_the_second() {
        let Fixture {
            mut app,
            clock,
            store,
            ..
        } = fixture();
        app.start_timer();
        clock.advance_millis(90_000);
        app.quit();
        let journal = saved(&store);
        assert_eq!(
            (journal.time_spent(id(1)), journal.timer()),
            (Seconds::new(3_690), Some(&Timer::Paused { project: id(1) }))
        );
    }

    #[test]
    fn a_copied_project_cannot_be_timed() {
        let Fixture {
            mut app,
            store,
            scanner,
            ..
        } = fixture();
        scanner.0.borrow_mut()[1].id = id(1);
        app.refresh();
        app.start_timer();
        assert_eq!(saved(&store).timer(), None);
        assert!(
            matches!(
                detail(&app).timer,
                TimerControls::Start { refused: Some(_) }
            ),
            "{:?}",
            detail(&app).timer
        );
    }

    #[test]
    fn a_project_whose_timer_is_on_is_not_moved() {
        let Fixture { mut app, .. } = fixture();
        app.start_timer();
        app.move_selected_to(Category::Done);
        assert_eq!(
            view(&app).problems,
            ["Cannot move a to Done: Its timer is on. Stop it first."]
        );
    }

    #[test]
    fn a_failed_save_is_shown_once_and_retried_at_the_next_heartbeat() {
        let Fixture {
            mut app,
            clock,
            store,
            ..
        } = fixture();
        store.fail_next_save.set(true);
        app.start_timer();
        assert_eq!(
            view(&app).problems,
            ["cannot save journal /app/journal.json: disk full"]
        );
        minutes(&clock, 1);
        app.tick();
        assert_eq!(saved(&store).timer().map(Timer::project), Some(id(1)));
        assert_eq!(view(&app).problems, Vec::<String>::new());
    }

    #[test]
    fn a_save_that_keeps_failing_is_shown_once() {
        let Fixture { mut app, store, .. } = fixture();
        store.fail_next_save.set(true);
        app.start_timer();
        store.fail_next_save.set(true);
        app.pause_or_resume_timer();
        assert_eq!(
            view(&app).problems,
            ["cannot save journal /app/journal.json: disk full"]
        );
    }
}
