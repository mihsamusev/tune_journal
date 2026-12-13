//! The Overview: its place in the header, and a day's time per project on hover.

use super::*;
use crate::app::Mode;

/// The sample vault, with 45 min on orc clouds and 1 h 30 min on summoner the day before the fake
/// clock's now (Wednesday 3 December 2025), opened as the app opens: on the Overview.
pub(super) fn overview_window(builder: HarnessBuilder<App>) -> Harness<'static, App> {
    let mut journal = earlier(&[(1, 45_600), (3, 111_720)]);
    let yesterday = DEC_3_2025_14_02 - DAY;
    for (project, start, minutes) in [(1, yesterday, 45), (3, yesterday + 3_600, 90)] {
        journal
            .start_timer(id(project), jiff::Timestamp::from_second(start).unwrap())
            .unwrap();
        journal.stop_timer(jiff::Timestamp::from_second(start + minutes * 60).unwrap());
    }
    let store = FakeStore::default();
    *store.saved.borrow_mut() = Some(journal);
    let app = App::start(layout(), adapters(sample_scanner(), store)).unwrap();
    harness(builder, app)
}

#[test]
fn the_overview_has_the_window_without_list_filter_or_detail_pane() {
    let harness = overview_window(Harness::builder());

    assert_eq!(harness.state().view(&TimeZone::UTC).mode(), Mode::Overview);
    for gone in ["Filter", "Name", "All 3"] {
        assert_eq!(harness.query_all_by_label(gone).count(), 0, "{gone}");
    }
}

#[test]
fn the_mode_switch_goes_to_projects_and_back() {
    let mut harness = overview_window(Harness::builder());

    harness.get_by_label("Projects").click();
    harness.run();
    assert_eq!(harness.state().view(&TimeZone::UTC).mode(), Mode::Projects);

    harness.get_by_label("Overview").click();
    harness.run();
    assert_eq!(harness.state().view(&TimeZone::UTC).mode(), Mode::Overview);
}

#[test]
fn hovering_a_day_lists_its_projects_with_their_time() {
    let mut harness = overview_window(Harness::builder());
    let day = harness
        .get_by_label("Tue 2 Dec 2025: 2 h 15 min")
        .rect()
        .center();

    harness.hover_at(day);
    // Tooltips appear after a short delay.
    for _ in 0..60 {
        harness.step();
    }

    for shown in [
        "Tue 2 Dec 2025 · 2 h 15 min",
        "summoner",
        "1 h 30 min",
        "orc clouds",
        "45 min",
    ] {
        assert_eq!(harness.query_all_by_label(shown).count(), 1, "{shown}");
    }
}
