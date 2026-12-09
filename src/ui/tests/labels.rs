//! Labels mode in the window: the sample vault has orc clouds then last 2 neurons on "Winter EP".

use eframe::egui::{self, accesskit::Role};

use super::*;
use crate::app::Mode;

/// The window in Labels mode with "Winter EP" selected.
fn winter_ep() -> Harness<'static, App> {
    let mut harness = window();
    harness
        .get_by_role_and_label(Role::Button, "Labels")
        .click();
    harness.run();
    harness.get_by_label("Winter EP").click();
    harness.run();
    harness
}

fn tracks(harness: &Harness<'_, App>) -> Vec<String> {
    let view = harness.state().view(&TimeZone::UTC);
    let detail = view.labels.and_then(|labels| labels.detail);
    detail.map_or_else(Vec::new, |detail| {
        detail.tracks.into_iter().map(|track| track.name).collect()
    })
}

#[test]
fn new_label_takes_the_typed_name_on_enter_and_selects_it() {
    let mut harness = window();
    harness
        .get_by_role_and_label(Role::Button, "Labels")
        .click();
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "New label")
        .click();
    harness.run();
    harness
        .get_by_role_and_label(Role::TextInput, "New label")
        .type_text("Spring single");
    harness.run();
    harness.key_press(egui::Key::Enter);
    harness.run();
    let detail = harness.state().view(&TimeZone::UTC).labels.unwrap().detail;
    assert_eq!(detail.unwrap().name, "Spring single");
}

#[test]
fn a_taken_name_is_explained_and_the_field_stays_for_typing() {
    let mut harness = window();
    harness
        .get_by_role_and_label(Role::Button, "Labels")
        .click();
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "New label")
        .click();
    harness.run();
    harness
        .get_by_role_and_label(Role::TextInput, "New label")
        .type_text("winter ep");
    harness.run();
    harness.key_press(egui::Key::Enter);
    harness.run();
    harness.get_by_label("there is a label \"Winter EP\" already");
    let field = harness.get_by_role_and_label(Role::TextInput, "New label");
    assert!(field.is_focused(), "still typing");
}

#[test]
fn delete_removes_the_label_only_once_confirmed() {
    let mut harness = winter_ep();
    harness
        .get_by_role_and_label(Role::Button, "Delete")
        .click();
    harness.run();
    harness.get_by_label("Delete Winter EP? Its 2 tracks stay, without a label.");
    harness
        .get_by_role_and_label(Role::Button, "Cancel")
        .click();
    harness.run();
    assert_eq!(tracks(&harness), ["orc clouds", "last 2 neurons"]);
    harness
        .get_by_role_and_label(Role::Button, "Delete")
        .click();
    harness.run();
    // The dialog's Delete: the one drawn last, over the detail pane's.
    harness
        .get_all_by_role_and_label(Role::Button, "Delete")
        .last()
        .unwrap()
        .click();
    harness.run();
    harness.get_by_label("Select a label");
}

#[test]
fn track_buttons_reorder_and_remove() {
    let mut harness = winter_ep();
    harness
        .get_all_by_label("Move down")
        .next()
        .unwrap()
        .click();
    harness.run();
    assert_eq!(tracks(&harness), ["last 2 neurons", "orc clouds"]);
    harness
        .get_all_by_label("Remove from label")
        .next()
        .unwrap()
        .click();
    harness.run();
    assert_eq!(tracks(&harness), ["orc clouds"]);
}

#[test]
fn show_project_opens_it_in_projects_mode() {
    let mut harness = winter_ep();
    harness
        .get_all_by_label("Show project")
        .nth(1)
        .unwrap()
        .click();
    harness.run();
    let view = harness.state().view(&TimeZone::UTC);
    assert_eq!(view.mode(), Mode::Projects);
    assert_eq!(view.detail.unwrap().name, "last 2 neurons");
}

#[test]
fn escape_in_the_new_label_field_makes_nothing() {
    let mut harness = window();
    harness
        .get_by_role_and_label(Role::Button, "Labels")
        .click();
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "New label")
        .click();
    harness.run();
    harness
        .get_by_role_and_label(Role::TextInput, "New label")
        .type_text("Spring single");
    harness.run();
    harness.key_press(egui::Key::Escape);
    harness.run();
    let labels = harness.state().view(&TimeZone::UTC).labels.unwrap();
    assert_eq!((labels.new_label, labels.rows.len()), (None, 1));
}

#[test]
fn the_pencil_renames_the_label() {
    let mut harness = winter_ep();
    harness.get_by_label("Rename").click();
    harness.run();
    harness
        .get_by_role_and_label(Role::TextInput, "Name")
        .type_text(" 2");
    harness.run();
    harness.key_press(egui::Key::Enter);
    harness.run();
    let detail = harness.state().view(&TimeZone::UTC).labels.unwrap().detail;
    assert_eq!(detail.unwrap().name, "Winter EP 2");
}

#[test]
fn the_detail_drop_down_puts_the_project_on_a_label() {
    let mut harness = window();
    harness.get_by_label("summoner").click();
    harness.run();
    harness
        .get_by_role_and_label(Role::ComboBox, "Label")
        .click();
    harness.run();
    // The option in the open drop-down, drawn after the list's "Winter EP" cells.
    harness
        .get_all_by_label("Winter EP")
        .last()
        .unwrap()
        .click();
    harness.run();
    let detail = harness.state().view(&TimeZone::UTC).detail.unwrap();
    assert_eq!(detail.label.chosen_name, "Winter EP");
}

#[test]
fn show_label_opens_the_label_in_labels_mode() {
    let mut harness = window();
    harness.get_by_label("orc clouds").click();
    harness.run();
    harness.get_by_label("Show label").click();
    harness.run();
    let labels = harness.state().view(&TimeZone::UTC).labels.unwrap();
    assert_eq!(labels.detail.unwrap().name, "Winter EP");
}

#[test]
fn a_project_without_a_label_has_no_show_label() {
    let mut harness = window();
    harness.get_by_label("summoner").click();
    harness.run();
    assert!(harness.query_by_label("Show label").is_none());
}

#[test]
fn the_label_pane_has_a_note_under_the_tracklist_that_takes_typing() {
    let mut harness = winter_ep();
    let notes = harness.get_by_label("Notes").rect();
    let last_track = harness.get_by_label("last 2 neurons").rect();
    assert!(notes.top() > last_track.bottom(), "under the tracklist");
    harness.get_by_label("Notes").focus();
    harness.run();
    harness.get_by_label("Notes").type_text("artwork due");
    harness.run();
    let view = harness.state().view(&TimeZone::UTC);
    assert_eq!(
        view.labels.unwrap().detail.unwrap().note.text,
        "artwork due"
    );
}

#[test]
fn hovering_a_total_with_a_plus_says_how_many_tracks_have_no_duration() {
    let mut harness = winter_ep();
    let target = harness.get_by_label("3:40+").rect().center();
    harness.hover_at(target);
    for _ in 0..60 {
        harness.step();
    }
    let hint = "1 track has no duration: no bounce, or one that cannot be read.";
    assert_eq!(harness.query_all_by_label(hint).count(), 1);
}
