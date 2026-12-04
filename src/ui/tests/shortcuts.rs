//! Keyboard shortcuts in the window: arrows, Space, ⌘E, and text fields keeping their keys until
//! Esc. The hints in the footer.

use std::time::Duration;

use eframe::egui::{self, Key, Modifiers, accesskit::Role};

use super::*;
use crate::app::NoteBody;
use crate::testing::FakePlayer;
use crate::ui::shortcuts::HINTS;

fn selected(harness: &Harness<'_, App>) -> Option<String> {
    harness
        .state()
        .view(&TimeZone::UTC)
        .rows
        .into_iter()
        .find(|row| row.selected)
        .map(|row| row.name)
}

fn press(harness: &mut Harness<'_, App>, key: Key) {
    harness.key_press(key);
    harness.run();
}

#[test]
fn arrows_move_the_selection_and_the_detail_pane_follows() {
    let mut harness = window();
    press(&mut harness, Key::ArrowDown);
    assert_eq!(selected(&harness).as_deref(), Some("orc clouds"));
    press(&mut harness, Key::ArrowDown);
    assert_eq!(selected(&harness).as_deref(), Some("last 2 neurons"));
    assert_eq!(
        harness
            .get_all_by_role_and_label(Role::Label, "last 2 neurons")
            .count(),
        2,
        "in the row and the detail pane"
    );
    press(&mut harness, Key::ArrowUp);
    assert_eq!(selected(&harness).as_deref(), Some("orc clouds"));
}

#[test]
fn space_plays_the_selected_projects_latest_bounce_and_pauses_it() {
    let mut harness = window();
    press(&mut harness, Key::ArrowUp);
    assert_eq!(selected(&harness).as_deref(), Some("summoner"));
    press(&mut harness, Key::Space);
    assert!(harness.state().is_playing());
    press(&mut harness, Key::Space);
    assert!(!harness.state().is_playing());
}

fn in_player(harness: &Harness<'_, App>) -> Option<(String, bool, Duration)> {
    harness
        .state()
        .view(&TimeZone::UTC)
        .player
        .map(|player| (player.project_name, player.playing, player.position))
}

#[test]
fn walking_the_list_and_pressing_space_switches_the_song() {
    let mut harness = window();
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::Space);
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::Space);
    assert_eq!(
        in_player(&harness),
        Some(("summoner".to_owned(), true, Duration::ZERO))
    );
}

/// The sample window with a player whose bounces are 3:40 long, so → has an end to stop at.
fn window_with_lengths() -> Harness<'static, App> {
    let player = FakePlayer::default();
    player.duration.set(Some(Duration::from_secs(220)));
    let app = start(Adapters {
        player: Box::new(player),
        ..adapters(sample_scanner(), FakeStore::default())
    });
    harness(Harness::builder(), app)
}

#[test]
fn left_and_right_move_the_text_cursor_in_a_text_field() {
    let mut harness = window_with_lengths();
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::Space);
    press(&mut harness, Key::Space);
    harness.get_by_label("Filter").focus();
    harness.run();
    press(&mut harness, Key::ArrowRight);
    let position = |harness: &Harness<'_, App>| in_player(harness).map(|(_, _, at)| at);
    assert_eq!(position(&harness), Some(Duration::ZERO), "not seeked");
    press(&mut harness, Key::Escape);
    press(&mut harness, Key::ArrowRight);
    assert_eq!(position(&harness), Some(Duration::from_secs(5)));
}

#[test]
fn left_and_right_seek_five_seconds() {
    let mut harness = window_with_lengths();
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::Space);
    press(&mut harness, Key::Space);
    press(&mut harness, Key::ArrowRight);
    press(&mut harness, Key::ArrowRight);
    press(&mut harness, Key::ArrowLeft);
    assert_eq!(
        in_player(&harness),
        Some(("orc clouds".to_owned(), false, Duration::from_secs(5))),
        "paused, 5 s in"
    );
}

#[test]
fn a_text_field_keeps_its_keys_until_esc() {
    let mut harness = window();
    harness.get_by_label("Filter").focus();
    harness.run();
    press(&mut harness, Key::ArrowDown);
    assert_eq!(selected(&harness), None, "the arrow moves the text cursor");
    press(&mut harness, Key::Escape);
    press(&mut harness, Key::ArrowDown);
    assert_eq!(selected(&harness).as_deref(), Some("orc clouds"));
}

#[test]
fn command_e_switches_the_note_even_while_typing_in_it() {
    let notes = FakeNotes::default();
    notes.put(SUMMONER, "# Mix");
    let mut harness = window_with_notes(&notes);
    let body = |harness: &Harness<'_, App>| {
        harness
            .state()
            .view(&TimeZone::UTC)
            .detail
            .unwrap()
            .note
            .body
    };
    harness.key_press_modifiers(Modifiers::COMMAND, Key::E);
    harness.run();
    assert_eq!(body(&harness), NoteBody::Edit);
    harness.get_by_label("Notes").focus();
    harness.run();
    harness.get_by_label("Notes").type_text(" v5");
    harness.run();
    harness.key_press_modifiers(Modifiers::COMMAND, Key::E);
    harness.run();
    assert!(matches!(body(&harness), NoteBody::Preview(_)));
    assert_eq!(
        notes.get(SUMMONER).as_deref(),
        Some("# Mix v5"),
        "saved on leaving"
    );
}

#[test]
fn the_footer_shows_the_shortcuts() {
    window().get_by_label(HINTS);
}

/// Regression: egui reads the arrows to move keyboard focus before the shortcuts take them, so a
/// focused button handed its focus ring to another widget while the list moved.
#[test]
fn arrows_leave_a_focused_button_focused() {
    let mut harness = window();
    harness.get_by_label("Refresh").focus();
    harness.run();
    for key in [Key::ArrowDown, Key::ArrowRight] {
        press(&mut harness, key);
        assert!(
            harness.get_by_label("Refresh").is_focused(),
            "{key:?}: the focus ring stays where the user put it"
        );
    }
    assert_eq!(selected(&harness).as_deref(), Some("orc clouds"));
}

/// Regression: a held key repeats, and each repeat counted as a press, so holding Space started,
/// paused and started playback again.
#[test]
fn holding_space_toggles_once() {
    let mut harness = window();
    press(&mut harness, Key::ArrowUp);
    let space = |pressed| egui::Event::Key {
        key: Key::Space,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    // Held down: one press, the OS repeats it (egui marks those as repeats), then the release.
    for _ in 0..4 {
        harness.event(space(true));
        harness.run();
    }
    harness.event(space(false));
    harness.run();
    assert!(
        harness.state().is_playing(),
        "started once, not toggled by the repeats"
    );
}

#[test]
fn the_settings_dialog_keeps_the_keys() {
    let mut harness = window();
    harness.get_by_label("Settings").click();
    harness.run();
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::Space);
    assert_eq!(selected(&harness), None);
    assert!(!harness.state().is_playing());
}

#[test]
fn the_list_scrolls_to_a_row_chosen_by_key() {
    // More projects than the window shows.
    let scanner = FakeScanner::default();
    scanner.0.borrow_mut().extend((1..=40).map(|n| {
        found(
            n,
            &format!("song {n:02} Project"),
            Category::InProgress,
            DEC_3_2025_14_02 - i64::try_from(n).unwrap() * DAY,
        )
    }));
    let mut harness = harness(Harness::builder(), app_over(scanner));
    // The list is on the left; the detail pane on the right names the project too.
    let row_shown = |harness: &Harness<'_, App>, name: &str| {
        harness
            .query_all_by_label(name)
            .any(|node| node.rect().min.x < 400.0)
    };
    assert!(
        !row_shown(&harness, "song 40"),
        "the last row starts out of view"
    );
    press(&mut harness, Key::ArrowUp);
    assert_eq!(selected(&harness).as_deref(), Some("song 40"));
    assert!(row_shown(&harness, "song 40"), "scrolled into view");
}
