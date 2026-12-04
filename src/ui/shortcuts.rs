//! Keyboard shortcuts (design 5.4), taken before any widget sees the keys, so a focused button
//! does not also react to Space. ←→ seek the player. While a text field has the cursor, Space and the arrows type and
//! move it; ⌘E types nothing, so it always works. Esc leaves a text field (egui does that).

use std::time::Duration;

use eframe::egui::{self, Key, Modifiers};

use crate::app::App;

/// The hints shown faintly in the footer, as Live shows them in its status bar.
pub const HINTS: &str = "Space  play/pause    ↑↓  select    ←→  ±5 s    ⌘E  edit/preview note";

/// How far ← and → move in the song.
const SEEK_STEP: Duration = Duration::from_secs(5);

/// Applies this frame's shortcut keys to `app`; returns whether the selection moved, so the list
/// scrolls to it.
pub fn handle(ui: &egui::Ui, app: &mut App) -> bool {
    if app.settings().is_some() {
        // The settings dialog is modal: its fields get the keys.
        return false;
    }
    let typing = ui.ctx().text_edit_focused();
    let (edit, space, up, down, left, right) = ui.input_mut(|input| {
        (
            consume_press(input, Modifiers::COMMAND, Key::E),
            !typing && consume_press(input, Modifiers::NONE, Key::Space),
            !typing && input.consume_key(Modifiers::NONE, Key::ArrowUp),
            !typing && input.consume_key(Modifiers::NONE, Key::ArrowDown),
            !typing && input.consume_key(Modifiers::NONE, Key::ArrowLeft),
            !typing && input.consume_key(Modifiers::NONE, Key::ArrowRight),
        )
    });
    if edit {
        app.switch_note_mode();
    }
    if space {
        app.play_or_pause_selected();
    }
    if up {
        app.select_previous();
    }
    if down {
        app.select_next();
    }
    if left {
        app.seek_back(SEEK_STEP);
    }
    if right {
        app.seek_forward(SEEK_STEP);
    }
    if up || down || left || right {
        // egui read the arrows before this to move keyboard focus to a neighbouring widget; the
        // key went to the list or the player, so the focus stays where the user put it.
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
