//! The timer in the window: Start next to the time, Pause/Resume and Stop in the header and the
//! detail pane, and notices dismissed with OK.

use eframe::egui::accesskit::Role;

use super::*;
use crate::testing::FakeClock;

const ORC: &str = "/vault/__in_progress/orc clouds Project";

/// The sample vault with orc clouds selected, on a clock the test moves.
pub(super) fn app_with_clock() -> (App, FakeClock) {
    let clock = FakeClock::default();
    let mut app = start(Adapters {
        clock: Box::new(clock.clone()),
        ..adapters(sample_scanner(), FakeStore::default())
    });
    app.select(ORC.into());
    (app, clock)
}

/// [`app_with_clock`] in a window.
fn window_with_clock() -> (Harness<'static, App>, FakeClock) {
    let (app, clock) = app_with_clock();
    (harness(Harness::builder(), app), clock)
}

fn timer(harness: &Harness<'_, App>) -> Option<TimerView> {
    harness.state().view(&TimeZone::UTC).timer
}

#[test]
fn start_puts_the_timer_in_the_header_and_it_counts() {
    let (mut harness, clock) = window_with_clock();
    harness.get_by_label("Start timer").click();
    harness.run();
    clock.advance_millis(5_000);
    harness.run();
    let shown = [
        harness.get_all_by_label("12:40:05").count(),
        harness.get_all_by_label("Pause timer").count(),
    ];
    assert_eq!(shown, [2, 2], "in the header and next to the time");
}

#[test]
fn the_header_pauses_and_stops_the_timer() {
    let (mut harness, _clock) = window_with_clock();
    harness.get_by_label("Start timer").click();
    harness.run();
    harness
        .get_all_by_label("Pause timer")
        .next()
        .unwrap()
        .click();
    harness.run();
    assert_eq!(timer(&harness).map(|timer| timer.running), Some(false));
    harness
        .get_all_by_label("Stop timer")
        .next()
        .unwrap()
        .click();
    harness.run();
    assert_eq!(timer(&harness), None);
}

#[test]
fn ok_dismisses_a_notice() {
    let (mut harness, _clock) = window_with_clock();
    harness.get_by_label("Start timer").click();
    harness.run();
    harness
        .state_mut()
        .select("/vault/__released/summoner".into());
    harness.run();
    harness.get_by_label("Start timer").click();
    harness.run();
    harness.get_by_role_and_label(Role::Button, "OK").click();
    harness.run();
    assert_eq!(
        harness
            .query_all_by_label_contains("Stopped the timer")
            .count(),
        0
    );
}

#[test]
fn a_running_timer_wakes_the_window_every_quarter_second() {
    let (mut harness, _clock) = window_with_clock();
    harness.get_by_label("Start timer").click();
    harness.run();
    assert_eq!(
        wake_after(harness.state()),
        std::time::Duration::from_millis(250)
    );
}
