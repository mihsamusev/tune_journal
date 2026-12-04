//! Keyboard shortcuts (design 5.4), taken before any widget sees the keys, so a focused button
//! does not also react to Space. While a text field has the cursor, Space and the arrows type and
//! move it; ⌘E types nothing, so it always works. Esc leaves a text field (egui does that).

use eframe::egui::{self, Key, Modifiers};

use crate::app::App;

/// The hints shown faintly in the footer, as Live shows them in its status bar.
pub const HINTS: &str = "Space  play/pause    ↑↓  select    ⌘E  edit/preview note";

/// Applies this frame's shortcut keys to `app`; returns whether the selection moved, so the list
/// scrolls to it.
pub fn handle(ui: &egui::Ui, app: &mut App) -> bool {
    if app.settings().is_some() {
        // The settings dialog is modal: its fields get the keys.
        return false;
    }
    let typing = ui.ctx().text_edit_focused();
    let (edit, space, up, down) = ui.input_mut(|input| {
        (
            consume_press(input, Modifiers::COMMAND, Key::E),
            !typing && consume_press(input, Modifiers::NONE, Key::Space),
            !typing && input.consume_key(Modifiers::NONE, Key::ArrowUp),
            !typing && input.consume_key(Modifiers::NONE, Key::ArrowDown),
        )
    });
    if edit {
        app.switch_note_mode();
    }
    if space {
        app.play_or_pause_player_or_latest();
    }
    if up {
        app.select_previous();
    }
    if down {
        app.select_next();
    }
    if up || down {
        // egui read the arrows before this to move keyboard focus to a neighbouring widget; the
        // key went to the list, so the focus stays where the user put it.
        ui.memory_mut(|memory| memory.move_focus(egui::FocusDirection::None));
    }
    up || down
}

/// Takes `key` so no widget sees it, but answers true only for a fresh press: a held key repeats,
/// and a toggle (play/pause, edit/preview) must not flip back and forth while it is held. The
/// arrows do repeat, so holding ↓ walks down the list.
fn consume_press(input: &mut egui::InputState, modifiers: Modifiers, key: Key) -> bool {
    let fresh = input.events.iter().any(|event| {
        matches!(
            event,
            egui::Event::Key { key: pressed, pressed: true, repeat: false, modifiers: held, .. }
                if *pressed == key && held.matches_logically(modifiers)
        )
    });
    input.consume_key(modifiers, key) && fresh
}
