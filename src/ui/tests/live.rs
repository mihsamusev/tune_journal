//! Live in the window: the header's top right corner and the selected project's note.

use std::path::PathBuf;

use jiff::Timestamp;

use super::*;
use crate::domain::live::{LiveLog, LiveStatus};
use crate::testing::{FakeDurationReader, FakeLive};

const ORC: &str = "/vault/__in_progress/orc clouds Project";

/// The sample window with orc clouds selected and Live running with orc clouds loaded.
pub(super) fn app_with_live_loading_orc() -> App {
    let probe = FakeLive::default();
    *probe.status.borrow_mut() = LiveStatus::Running(LiveLog {
        started: Some(Timestamp::from_second(DEC_3_2025_14_02).unwrap()),
        loaded_set: Some(PathBuf::from(ORC).join("orc clouds.als")),
    });
    let mut app = start(Adapters {
        live: Box::new(probe),
        ..adapters(sample_scanner(), FakeStore::default())
    });
    app.select(ORC.into());
    app
}

#[test]
fn running_live_shows_at_the_right_of_the_second_header_row_with_what_it_has_loaded() {
    let harness = harness(Harness::builder(), app_with_live_loading_orc());
    let live = harness.get_by_label("Live · orc clouds").rect();
    let filter = harness.get_by_label("Filter").rect();
    let settings = harness.get_by_label("Settings").rect();
    assert!(
        (live.center().y - filter.center().y).abs() < 4.0,
        "in the filter's row"
    );
    assert!(live.top() > settings.bottom(), "under Refresh and Settings");
    assert!(
        (live.right() - settings.right()).abs() < 2.0,
        "at the right edge, as Settings above it"
    );
}

#[test]
fn hovering_live_tells_since_when_and_which_set() {
    let mut harness = harness(Harness::builder(), app_with_live_loading_orc());
    let target = harness.get_by_label("Live · orc clouds").rect().center();
    harness.hover_at(target);
    for _ in 0..60 {
        harness.step();
    }
    let hint =
        format!("Ableton Live is running since 03.12.25 14:02.\nLoaded: {ORC}/orc clouds.als");
    assert_eq!(harness.query_all_by_label(&hint).count(), 1);
}

#[test]
fn the_selected_project_open_in_live_says_so() {
    let harness = harness(Harness::builder(), app_with_live_loading_orc());
    harness.get_by_label("Open in Live");
}

#[test]
fn nothing_about_live_shows_while_it_is_off() {
    let harness = window();
    assert_eq!(harness.query_all_by_label_contains("Live").count(), 0);
}

#[test]
fn an_idle_window_still_wakes_up_to_check_on_live() {
    let app = start(adapters(sample_scanner(), FakeStore::default()));
    assert_eq!(wake_after(&app), crate::app::LIVE_POLL.unsigned_abs());
}

#[test]
fn the_window_redraws_often_while_durations_are_being_read() {
    let reader = FakeDurationReader::default();
    reader.hold.set(true);
    let app = App::start(
        layout(),
        Adapters {
            duration_reader: Box::new(reader),
            ..adapters(sample_scanner(), FakeStore::default())
        },
    )
    .unwrap();
    assert_eq!(wake_after(&app), std::time::Duration::from_millis(250));
}
