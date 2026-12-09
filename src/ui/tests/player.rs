//! The player in the window: Play/Stop next to each bounce, the slider, and the header.

use std::path::PathBuf;
use std::time::Duration;

use eframe::egui::{self, accesskit::Role};

use super::*;
use crate::testing::FakePlayer;

const ORC: &str = "/vault/__in_progress/orc clouds Project";
const V5: &str = "mixanite - orc clouds v5.mp3";

/// The sample window with orc clouds selected and a recording player; files are 3:40 long.
fn window_playing() -> (Harness<'static, App>, FakePlayer) {
    let player = FakePlayer::default();
    player.duration.set(Some(Duration::from_secs(220)));
    let mut app = start(Adapters {
        player: Box::new(player.clone()),
        ..adapters(sample_scanner(), FakeStore::default())
    });
    app.select(ORC.into());
    (harness(Harness::builder(), app), player)
}

fn starts(player: &FakePlayer) -> Vec<(PathBuf, Duration)> {
    player.plays.borrow().clone()
}

#[test]
fn play_next_to_a_bounce_plays_it_and_turns_into_pause() {
    let (mut harness, player) = window_playing();
    // Bounces are listed latest first: v5 is the first Play.
    harness.query_all_by_label("Play").next().unwrap().click();
    harness.run();
    assert_eq!(starts(&player), [(Path::new(ORC).join(V5), Duration::ZERO)]);
    // One Pause next to the bounce, one in the header.
    assert_eq!(harness.query_all_by_label("Pause").count(), 2);
    // The time is in the header and in the bar under the bounces.
    assert_eq!(harness.query_all_by_label("0:00 / 3:40").count(), 2);
    harness.query_all_by_label("Pause").next().unwrap().click();
    harness.run();
    assert!(!harness.state().is_playing());
}

#[test]
fn dragging_the_slider_seeks_once_where_it_is_let_go() {
    let (mut harness, player) = window_playing();
    harness.query_all_by_label("Play").next().unwrap().click();
    harness.run();
    let track = harness.get_by_role(Role::Slider).rect();
    let from = track.left_center() + egui::vec2(2.0, 0.0);
    let to = track.left_center() + egui::vec2(track.width() * 0.75, 0.0);
    harness.hover_at(from);
    harness.run();
    harness.drag_at(from);
    harness.run();
    for part in [1.0 / 3.0, 2.0 / 3.0, 1.0] {
        harness.hover_at(from + (to - from) * part);
        harness.run();
    }
    assert_eq!(starts(&player).len(), 1, "playback moved while dragging");
    harness.drop_at(to);
    harness.run();
    let seeks: Vec<_> = starts(&player).into_iter().skip(1).collect();
    assert_eq!(seeks.len(), 1, "{seeks:?}");
    let at = seeks[0].1.as_secs();
    assert!((150..=180).contains(&at), "seeked to {at} s");
}

#[test]
fn the_header_shows_what_plays_from_another_project_and_pauses_it() {
    let (mut harness, _player) = window_playing();
    harness.query_all_by_label("Play").next().unwrap().click();
    harness.run();
    harness
        .state_mut()
        .select("/vault/__released/summoner".into());
    harness.run();
    assert_eq!(
        harness.query_all_by_role(Role::Slider).count(),
        0,
        "no bar under summoner's bounces"
    );
    // Its name is in the header's second row, by the filter, above the list where it also is.
    let row = harness.get_by_label("Filter").rect().center().y;
    let in_header = harness
        .query_all_by_label("orc clouds")
        .filter(|node| (node.rect().center().y - row).abs() < 4.0)
        .count();
    assert_eq!(in_header, 1);
    harness.get_by_label("Pause").click();
    harness.run();
    assert!(!harness.state().is_playing());
}
