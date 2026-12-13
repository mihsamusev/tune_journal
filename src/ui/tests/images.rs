//! Layer 3: rendered images compared with the PNGs in `tests/snapshots/`. macOS only, so the
//! references match what the app looks like on the Mac it runs on; CI (Linux) skips them. After a
//! deliberate visual change: `UPDATE_SNAPSHOTS=1 cargo test`, then look at the new PNGs.

use eframe::egui;
use egui_kittest::SnapshotOptions;

use super::*;
use crate::testing::{UnreadableFolder, undated};

/// Per-pixel colour tolerance and how many pixels may exceed it. Explicit, so a GPU or OS update
/// that shifts anti-aliasing is tuned here in one place rather than by regenerating every image.
fn snapshot<State>(harness: &mut Harness<'_, State>, name: &str) {
    let options = SnapshotOptions::new().threshold(0.6).max_failed_pixels(0);
    harness.snapshot_options(name, &options);
}

fn rendering<State>() -> HarnessBuilder<State> {
    Harness::builder()
        .wgpu()
        .with_theme(egui::Theme::Dark)
        .with_render_cursor(false)
}

/// The app as it opens: the Overview, with a day's time per project on hover.
#[test]
fn overview_with_a_day_hovered() {
    let mut harness = overview::overview_window(rendering());
    let day = harness
        .get_by_label("Tue 2 Dec 2025: 2 h 15 min")
        .rect()
        .center();
    harness.hover_at(day);
    // Tooltips appear after a short delay.
    for _ in 0..60 {
        harness.step();
    }
    snapshot(&mut harness, "overview_with_a_day_hovered");
}

#[test]
fn list_without_selection() {
    let mut harness = harness(rendering(), app_over(sample_scanner()));
    snapshot(&mut harness, "list_without_selection");
}

#[test]
fn list_sorted_by_time_with_a_project_selected() {
    let mut harness = harness(rendering(), app_over(sample_scanner()));
    harness.get_by_label("Time Spent").click();
    harness.run();
    harness.get_by_label("orc clouds").click();
    harness.run();
    snapshot(&mut harness, "list_sorted_by_time_with_a_project_selected");
}

/// Everything that needs attention: a copied project, an undated one and a scan problem banner.
#[test]
fn problems_are_shown_in_red() {
    let scanner = FakeScanner::default();
    scanner.0.borrow_mut().extend([
        found(1, "summoner", Category::Released, DEC_3_2025_14_02),
        found(
            1,
            "summoner copy",
            Category::Released,
            DEC_3_2025_14_02 - DAY,
        ),
        undated(4, "no sets saved yet Project", Category::Done),
    ]);
    let mut app = app_over(UnreadableFolder {
        inner: scanner,
        folder: "/vault/__in_progress".into(),
    });
    app.select("/vault/__released/summoner copy".into());
    let mut harness = harness(rendering(), app);
    snapshot(&mut harness, "problems_are_shown_in_red");
}

/// The note conflict: typed text kept, the problem in red, overwrite and reload offered.
#[test]
fn note_changed_in_another_editor() {
    let notes = FakeNotes::default();
    notes.put(SUMMONER, "drop needs a riser");
    let mut app = app_with_notes(&notes);
    app.select(SUMMONER.into());
    app.edit_note("drop needs a riser\n- sidechain the pad".into());
    notes.put(SUMMONER, "drop needs a riser, try white noise");
    app.save_note_now();
    let mut harness = harness(rendering(), app);
    snapshot(&mut harness, "note_changed_in_another_editor");
}

/// The faint save status above the editor, while typing.
#[test]
fn note_being_typed_is_marked_unsaved() {
    let mut app = app_with_notes(&FakeNotes::default());
    app.select(SUMMONER.into());
    app.edit_note("drop needs a riser".into());
    let mut harness = harness(rendering(), app);
    snapshot(&mut harness, "note_being_typed_is_marked_unsaved");
}

/// A bounce playing 1:12 into 3:40: Stop next to it, the bar under the bounces, and the header.
#[test]
fn bounce_playing() {
    let player = crate::testing::FakePlayer::default();
    player
        .duration
        .set(Some(std::time::Duration::from_secs(220)));
    let mut app = start(Adapters {
        player: Box::new(player.clone()),
        ..adapters(sample_scanner(), FakeStore::default())
    });
    app.select("/vault/__in_progress/orc clouds Project".into());
    app.play_or_pause_bounce("mixanite - orc clouds v5.mp3");
    player.position.set(std::time::Duration::from_secs(72));
    let mut harness = harness(rendering(), app);
    snapshot(&mut harness, "bounce_playing");
}

/// Live running with the selected project loaded: the header's top right and the note under the
/// category.
#[test]
fn live_running_with_the_project_loaded() {
    let mut harness = harness(rendering(), live::app_with_live_loading_orc());
    snapshot(&mut harness, "live_running_with_the_project_loaded");
}

/// The name being edited to one that is taken: the reason in red under the field.
#[test]
fn renaming_to_a_taken_name() {
    let (mut app, _mover) = relocate::app_with_mover();
    app.start_renaming();
    app.edit_name("last 2 neurons".to_owned());
    app.confirm_rename();
    let mut harness = harness(rendering(), app);
    snapshot(&mut harness, "renaming_to_a_taken_name");
}

/// The timer running on orc clouds: in the header and next to its time, both in green.
#[test]
fn timer_running() {
    let (mut app, clock) = timer::app_with_clock();
    app.start_timer();
    clock.advance_millis(65_000);
    let mut harness = harness(rendering(), app);
    snapshot(&mut harness, "timer_running");
}

#[test]
fn settings_dialog() {
    let store = crate::testing::FakeConfigStore::over_vault();
    let mut harness = harness(rendering(), settings::app_with_config(&store));
    harness.get_by_label("Settings").click();
    harness.run();
    snapshot(&mut harness, "settings_dialog");
}

/// First run, nothing on disk yet: the defaults, with the folders to create.
#[test]
fn settings_on_first_run() {
    let store = crate::testing::FakeConfigStore::default();
    let form = crate::app::SettingsForm::first_run(&store);
    let opener = settings::opener(0, &std::rc::Rc::default());
    let mut harness = settings::setup_harness(rendering(), &store, form, opener);
    snapshot(&mut harness, "settings_on_first_run");
}

/// The note rendered: headings, bullets, open and ticked checkboxes, inline styles and a link.
#[test]
fn note_preview() {
    let notes = FakeNotes::default();
    notes.put(
        SUMMONER,
        "# Mix v5\nOn the **monitors**, *not* headphones.\n## Drop\n- kick too loud\n  - sidechain the bass\n- [ ] re-bounce\n- [x] fix the intro\n- [ ]\n## Master\n1. `-14 LUFS`, see https://example.com",
    );
    let mut app = app_with_notes(&notes);
    app.select(SUMMONER.into());
    let mut harness = harness(rendering(), app);
    snapshot(&mut harness, "note_preview");
}

/// The app icon, 1024 px square: `scripts/bundle.sh` makes the bundle's `.icns` from this image.
#[test]
fn app_icon() {
    let mut harness = rendering()
        .with_size([1024.0, 1024.0])
        .with_pixels_per_point(1.0)
        .build_ui(|ui| {
            let canvas = ui.ctx().content_rect();
            crate::ui::app_icon::paint(ui.painter(), canvas);
        });
    harness.run();
    snapshot(&mut harness, "app_icon");
}

/// Labels mode: the labels, and Winter EP's tracklist and note.
#[test]
fn labels_mode_with_a_label_selected() {
    let mut app = app_over(sample_scanner());
    app.show_mode(crate::app::Mode::Labels);
    let mut harness = harness(rendering(), app);
    harness.get_by_label("Winter EP").click();
    harness.run();
    harness.state_mut().edit_note(
        "## Release\n- [x] masters\n- [ ] artwork\n- [ ] send to the label by **March**".to_owned(),
    );
    harness.state_mut().switch_note_mode();
    harness.run();
    snapshot(&mut harness, "labels_mode_with_a_label_selected");
}

#[test]
fn delete_label_asks_first() {
    let mut app = app_over(sample_scanner());
    app.show_mode(crate::app::Mode::Labels);
    let mut harness = harness(rendering(), app);
    harness.get_by_label("Winter EP").click();
    harness.run();
    harness.get_by_label("Delete").click();
    harness.run();
    snapshot(&mut harness, "delete_label_asks_first");
}

/// The Label drop-down open on a project with no label.
#[test]
fn label_drop_down_open() {
    let mut app = app_over(sample_scanner());
    app.select("/vault/__released/summoner".into());
    let mut harness = harness(rendering(), app);
    harness
        .get_by_role_and_label(egui::accesskit::Role::ComboBox, "Label")
        .click();
    harness.run();
    snapshot(&mut harness, "label_drop_down_open");
}
