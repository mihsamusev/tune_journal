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
