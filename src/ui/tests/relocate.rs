//! Moving and renaming the selected project from the detail pane.

use std::path::PathBuf;

use eframe::egui::{self, accesskit::Role};
use egui_kittest::kittest::NodeT;

use super::live::app_with_live_loading_orc;
use super::*;
use crate::testing::FakeMover;

const ORC: &str = "/vault/__in_progress/orc clouds Project";

/// The sample vault with orc clouds selected, its folders moved by the returned fake.
pub(super) fn app_with_mover() -> (App, FakeMover) {
    let mover = FakeMover {
        vault: sample_scanner(),
        ..FakeMover::default()
    };
    let mut app = start(Adapters {
        mover: Box::new(mover.clone()),
        notes: Box::new(mover.notes.clone()),
        ..adapters(mover.vault.clone(), FakeStore::default())
    });
    app.select(ORC.into());
    (app, mover)
}

/// [`app_with_mover`] in a window.
fn window_with_mover() -> (Harness<'static, App>, FakeMover) {
    let (app, mover) = app_with_mover();
    (harness(Harness::builder(), app), mover)
}

fn moves(mover: &FakeMover) -> Vec<(PathBuf, PathBuf)> {
    mover.moves.borrow().clone()
}

#[test]
fn move_to_done_moves_the_project() {
    let (mut harness, mover) = window_with_mover();
    harness.get_by_role_and_label(Role::Button, "Done").click();
    harness.run();
    let to = PathBuf::from("/vault/__done/orc clouds Project");
    assert_eq!(moves(&mover), [(PathBuf::from(ORC), to)]);
}

#[test]
fn a_project_moved_to_raw_ideas_and_back_returns_to_its_stage_folder() {
    let (mut harness, mover) = window_with_mover();
    harness
        .get_by_role_and_label(Role::Button, "Raw ideas")
        .click();
    harness.run();
    let raw = PathBuf::from("/vault/__raw_ideas/orc clouds Project");
    harness
        .get_by_role_and_label(Role::Button, "In progress")
        .click();
    harness.run();
    assert_eq!(
        moves(&mover),
        [(PathBuf::from(ORC), raw.clone()), (raw, PathBuf::from(ORC))]
    );
}

/// Clicks Rename and types `typed` after the name.
fn type_after_the_name(harness: &mut Harness<'_, App>, typed: &str) {
    harness.get_by_label("Rename").click();
    harness.run();
    let field = harness
        .get_all_by_role(Role::TextInput)
        .find(egui_kittest::Node::is_focused)
        .unwrap();
    field.type_text(typed);
    harness.run();
}

#[test]
fn enter_in_the_name_field_renames_the_folder() {
    let (mut harness, mover) = window_with_mover();
    type_after_the_name(&mut harness, " 2");
    harness.key_press(egui::Key::Enter);
    harness.run();
    let to = PathBuf::from("/vault/__in_progress/orc clouds 2 Project");
    assert_eq!(moves(&mover), [(PathBuf::from(ORC), to)]);
}

#[test]
fn escape_in_the_name_field_keeps_the_name() {
    let (mut harness, mover) = window_with_mover();
    type_after_the_name(&mut harness, " 2");
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert_eq!(moves(&mover), []);
    harness.get_by_label("Rename");
}

#[test]
fn a_refused_name_keeps_the_field_open_for_typing() {
    let (mut harness, mover) = window_with_mover();
    // The name typed below is taken.
    mover
        .vault
        .0
        .borrow_mut()
        .push(found(9, "orc clouds 2 Project", Category::InProgress, 0));
    harness.state_mut().refresh();
    type_after_the_name(&mut harness, " 2");
    harness.key_press(egui::Key::Enter);
    harness.run();
    assert_eq!(moves(&mover), []);
    harness.get_by_label("There is already a \"orc clouds 2 Project\" in __in_progress.");
    let field = harness.get_by_role_and_label(Role::TextInput, "Name");
    assert!(field.is_focused(), "still typing");
}

#[test]
fn clicking_elsewhere_keeps_the_name() {
    let (mut harness, mover) = window_with_mover();
    type_after_the_name(&mut harness, " 2");
    harness.get_by_label("Notes").click();
    harness.run();
    assert_eq!(moves(&mover), []);
    harness.get_by_label("Rename");
}

#[test]
fn move_and_rename_are_disabled_while_live_has_the_project() {
    let harness = harness(Harness::builder(), app_with_live_loading_orc());
    let disabled = [
        harness
            .get_by_role_and_label(Role::Button, "Done")
            .accesskit_node()
            .is_disabled(),
        harness
            .get_by_label("Rename")
            .accesskit_node()
            .is_disabled(),
    ];
    assert_eq!(disabled, [true, true]);
}
