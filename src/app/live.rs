//! Keeping up with Ableton Live: checked at every refresh (start, window to the front, Refresh) and
//! every few seconds, so the header shows Live starting, quitting and loading another set.

use jiff::SignedDuration;

use super::App;
use crate::domain::live::{LiveStatus, OpenInLive, loaded_project, open_in_live};
use crate::domain::project::Project;

/// How often Live is checked while the app runs. Checking runs `pgrep` and, when the log changed,
/// reads it: a few milliseconds.
pub const LIVE_POLL: SignedDuration = SignedDuration::from_secs(5);

impl App {
    /// Asks the probe about Live now.
    pub(super) fn check_live(&mut self) {
        self.live = self.live_probe.status();
        self.live_checked = Some(self.clock.now());
    }

    /// Checks Live if [`LIVE_POLL`] has passed since the last check.
    pub(super) fn poll_live(&mut self) {
        let now = self.clock.now();
        let due = self
            .live_checked
            .is_none_or(|checked| now.duration_since(checked) >= LIVE_POLL);
        if due {
            self.check_live();
        }
    }

    /// Live, as of the last check.
    pub(super) fn live(&self) -> &LiveStatus {
        &self.live
    }

    /// Whether `project` is open in Live, and why.
    pub(super) fn project_open_in_live(&self, project: &Project) -> Option<OpenInLive> {
        open_in_live(project, &self.live)
    }

    /// The project whose folder holds the set Live loaded last, if it is one of the vault's.
    pub(super) fn project_loaded_in_live(&self) -> Option<&Project> {
        loaded_project(&self.projects, &self.live)
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use jiff::Timestamp;
    use jiff::tz::TimeZone;

    use super::*;
    use crate::app::{Adapters, LiveView};
    use crate::domain::category::Category;
    use crate::domain::live::LiveLog;
    use crate::testing::{FakeClock, FakeLive, FakeScanner, FakeStore, adapters, found, layout};

    const A: &str = "/vault/__in_progress/a Project";
    /// When Live started in these tests; the sets of `a` were saved at second 0, long before.
    const STARTED: i64 = 1_764_800_000;

    fn at(second: i64) -> Timestamp {
        Timestamp::from_second(second).unwrap()
    }

    fn running(loaded: Option<&str>) -> LiveStatus {
        LiveStatus::Running(LiveLog {
            started: Some(at(STARTED)),
            loaded_set: loaded.map(PathBuf::from),
        })
    }

    /// Projects `a` and `b` with `live` reported by the probe; `a` selected.
    fn app_with(live: LiveStatus) -> (App, FakeLive, FakeClock, FakeScanner) {
        let scanner = FakeScanner::default();
        scanner.0.borrow_mut().extend([
            found(1, "a Project", Category::InProgress, 0),
            found(2, "b Project", Category::Done, 0),
        ]);
        let probe = FakeLive::default();
        *probe.status.borrow_mut() = live;
        let clock = FakeClock::default();
        let adapters = Adapters {
            live: Box::new(probe.clone()),
            clock: Box::new(clock.clone()),
            ..adapters(scanner.clone(), FakeStore::default())
        };
        let mut app = App::start(layout(), adapters, || Ok(None)).unwrap();
        app.select(A.into());
        (app, probe, clock, scanner)
    }

    fn header(app: &App) -> Option<LiveView> {
        app.view(&TimeZone::UTC).live
    }

    fn note(app: &App) -> Option<(&'static str, String, bool)> {
        let note = app.view(&TimeZone::UTC).detail?.open_in_live?;
        Some((note.label(), note.reason.clone(), note.sure()))
    }

    #[test]
    fn the_header_shows_live_and_the_project_it_has_loaded() {
        let (app, ..) = app_with(running(Some("/vault/__in_progress/a Project/a.als")));
        assert_eq!(
            header(&app),
            Some(LiveView {
                label: "Live · a".to_owned(),
                hint: "Ableton Live is running since 03.12.25 22:13.\nLoaded: /vault/__in_progress/a Project/a.als"
                    .to_owned(),
                known: true,
            })
        );
    }

    #[test]
    fn a_set_outside_the_vault_is_named_by_its_file() {
        let cases = [
            (
                Some("/elsewhere/sketch Project/sketch 3.als"),
                "Live · sketch 3",
            ),
            (None, "Live"),
        ];
        for (loaded, label) in cases {
            let (app, ..) = app_with(running(loaded));
            assert_eq!(header(&app).unwrap().label, label, "{loaded:?}");
        }
    }

    #[test]
    fn nothing_shows_while_live_is_off() {
        let (app, ..) = app_with(LiveStatus::NotRunning);
        assert_eq!((header(&app), note(&app)), (None, None));
    }

    #[test]
    fn unknown_live_shows_dimmed_with_the_reason() {
        let (app, ..) = app_with(LiveStatus::Unknown("cannot run pgrep".to_owned()));
        assert_eq!(
            header(&app),
            Some(LiveView {
                label: "Live".to_owned(),
                hint: "cannot run pgrep".to_owned(),
                known: false,
            })
        );
    }

    #[test]
    fn live_without_a_start_time_may_have_the_project_open() {
        let (app, ..) = app_with(LiveStatus::Running(LiveLog::default()));
        assert_eq!(
            note(&app),
            Some((
                "Maybe open in Live",
                "Live is running, but its log has no start time.".to_owned(),
                false
            ))
        );
        assert_eq!(
            header(&app).map(|live| live.hint),
            Some("Ableton Live is running.\nNo set loaded since it started.".to_owned())
        );
    }

    #[test]
    fn the_selected_project_says_whether_it_is_open_in_live_and_why() {
        let (app, ..) = app_with(running(Some("/vault/__in_progress/a Project/a.als")));
        assert_eq!(
            note(&app),
            Some(("Open in Live", "Live has its set loaded.".to_owned(), true))
        );
        let (app, ..) = app_with(running(Some("/vault/__done/b Project/b.als")));
        assert_eq!(note(&app), None);
        let (app, ..) = app_with(LiveStatus::Unknown("cannot read the log".to_owned()));
        assert_eq!(
            note(&app),
            Some((
                "Maybe open in Live",
                "cannot read the log".to_owned(),
                false
            ))
        );
    }

    #[test]
    fn a_set_saved_since_live_started_counts_as_open() {
        let (mut app, _probe, _clock, vault) = app_with(running(None));
        vault.0.borrow_mut()[0] = found(1, "a Project", Category::InProgress, STARTED + 60);
        app.refresh();
        let (label, reason, sure) = note(&app).unwrap();
        assert_eq!((label, sure), ("Open in Live", true));
        assert!(
            reason.contains("saved since Live started (03.12.25 22:13)"),
            "{reason}"
        );
    }

    #[test]
    fn live_is_checked_on_refresh_and_every_few_seconds() {
        let (mut app, probe, clock, _vault) = app_with(LiveStatus::NotRunning);
        let after_start = probe.checks.get();
        assert_eq!(after_start, 1, "checked once when the app starts");
        clock.advance_millis(4_000);
        app.tick();
        assert_eq!(probe.checks.get(), 1, "not again within {LIVE_POLL:?}");
        *probe.status.borrow_mut() = running(None);
        clock.advance_millis(1_000);
        app.tick();
        assert_eq!(probe.checks.get(), 2);
        // Live starting shows up without a refresh.
        assert_eq!(header(&app).map(|live| live.label), Some("Live".to_owned()));
        app.refresh();
        assert_eq!(probe.checks.get(), 3);
    }
}
