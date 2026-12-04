//! The note preview: rendered by default, checkboxes that tick with a click, the Edit/Preview
//! button, and Enter continuing a list in the editor.

use eframe::egui::{self, accesskit::Role};
use egui_kittest::kittest::NodeT;

use super::*;

const LISTENING: &str = "# Mix v5\n## Drop\n- kick too loud\n- [ ] re-bounce\n- [x] fix intro";

fn note_text(harness: &Harness<'_, App>) -> String {
    harness
        .state()
        .view(&TimeZone::UTC)
        .detail
        .unwrap()
        .note
        .text
}

/// Summoner selected, its note `text`.
fn window_with_note(text: &str) -> (Harness<'static, App>, FakeNotes) {
    let notes = FakeNotes::default();
    notes.put(SUMMONER, text);
    (window_with_notes(&notes), notes)
}

fn is_checked(harness: &Harness<'_, App>, label: &str) -> bool {
    harness
        .get_by_role_and_label(Role::CheckBox, label)
        .accesskit_node()
        .toggled()
        == Some(egui::accesskit::Toggled::True)
}

#[test]
fn a_note_opens_rendered_and_edit_shows_the_text() {
    let (mut harness, _notes) = window_with_note(LISTENING);
    harness.get_by_label("Mix v5");
    harness.get_by_label("kick too loud");
    assert!(is_checked(&harness, "fix intro"));
    assert!(!is_checked(&harness, "re-bounce"));
    assert_eq!(
        harness.query_all_by_role(Role::MultilineTextInput).count(),
        0
    );

    harness.get_by_label("Edit").click();
    harness.run();
    let editor = harness.get_by_role_and_label(Role::MultilineTextInput, "Notes");
    assert_eq!(editor.accesskit_node().value().as_deref(), Some(LISTENING));
    harness.get_by_label("Preview").click();
    harness.run();
    harness.get_by_label("Mix v5");
}

#[test]
fn clicking_a_checkbox_ticks_it_and_saves() {
    let (mut harness, notes) = window_with_note(LISTENING);
    harness.get_by_label("re-bounce").click();
    harness.run();
    assert!(is_checked(&harness, "re-bounce"));
    harness.get_by_label("fix intro").click();
    harness.run();
    harness.state_mut().save_note_now();
    assert_eq!(
        notes.get(SUMMONER).as_deref(),
        Some("# Mix v5\n## Drop\n- kick too loud\n- [x] re-bounce\n- [ ] fix intro")
    );
}

#[test]
fn enter_continues_a_checklist_and_ends_it_on_an_empty_item() {
    let mut harness = window_with_notes(&FakeNotes::default());
    harness.get_by_label("Notes").focus();
    harness.run();
    harness.get_by_label("Notes").type_text("- [ ] kick");
    harness.run();
    // Enter starts the next item; Enter on that empty item ends the list on the same line.
    for typed in ["snare", "", "done"] {
        harness.key_press(egui::Key::Enter);
        harness.run();
        harness.get_by_label("Notes").type_text(typed);
        harness.run();
    }
    assert_eq!(note_text(&harness), "- [ ] kick\n- [ ] snare\ndone");
}

#[test]
fn empty_checkboxes_are_named_and_tick() {
    let (mut harness, notes) = window_with_note("- [x]\n- [ ]");
    let ticked: Vec<_> = harness
        .get_all_by_role_and_label(Role::CheckBox, "Empty item")
        .map(|node| node.accesskit_node().toggled() == Some(egui::accesskit::Toggled::True))
        .collect();
    assert_eq!(ticked, [true, false]);
    harness
        .get_all_by_role_and_label(Role::CheckBox, "Empty item")
        .next()
        .unwrap()
        .click();
    harness.run();
    harness.state_mut().save_note_now();
    assert_eq!(notes.get(SUMMONER).as_deref(), Some("- [ ]\n- [ ]"));
}
