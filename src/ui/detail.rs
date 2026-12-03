//! The detail pane: the selected project's fields, sets, bounces, the player and the note.

use std::time::Duration;

use eframe::egui::{self, Align, Label, Layout, RichText, Slider, TextEdit};

use super::palette;
use crate::app::{App, BounceView, ListView, NoteView, NoteViewProblem, PlayerView};

/// The selected project: its fields, files, the player if it plays one of its bounces, and the note.
pub fn show(ui: &mut egui::Ui, app: &mut App, view: &ListView) {
    let Some(detail) = &view.detail else {
        ui.label(RichText::new("Select a project").color(palette::TEXT_DIM));
        return;
    };
    ui.heading(&detail.name);
    ui.label(RichText::new(detail.category).color(palette::ACCENT));
    ui.add_space(8.0);
    egui::Grid::new("detail_fields")
        .num_columns(2)
        .spacing([12.0, 4.0])
        .show(ui, |ui| {
            ui.label(RichText::new("Time Spent").color(palette::TEXT_DIM));
            ui.label(&detail.time_spent);
            ui.end_row();
            ui.label(RichText::new("Last edited").color(palette::TEXT_DIM));
            ui.label(&detail.last_edited);
            ui.end_row();
        });
    ui.add_space(12.0);
    ui.label(RichText::new("Project Path").color(palette::TEXT_DIM));
    let open = file_row(
        ui,
        RichText::new(&detail.folder),
        Some(&detail.path),
        None,
        &[("Open", "Open in Finder")],
    );
    if open.is_some() {
        app.open_selected_folder();
    }
    if let Some(issue) = &detail.issue {
        ui.add_space(8.0);
        ui.add(Label::new(RichText::new(issue).color(palette::ERROR)).wrap());
    }
    ui.add_space(12.0);
    let sets = detail
        .sets
        .iter()
        .map(|set| (set.file_name.as_str(), set.modified.as_str()));
    files(ui, app, "Ableton Sets", "Open in Ableton", sets);
    ui.add_space(8.0);
    bounces(ui, app, &detail.bounces);
    if let Some(player) = view
        .player
        .as_ref()
        .filter(|player| player.in_selected_project)
    {
        ui.add_space(8.0);
        player_bar(ui, app, player);
    }
    ui.add_space(12.0);
    note(ui, app, &detail.note);
}

/// A titled list of the project's files, each with what describes it (date or version) and an Open
/// button that hands it to its default app; `open_hint` says which, on hover.
fn files<'a>(
    ui: &mut egui::Ui,
    app: &mut App,
    title: &str,
    open_hint: &str,
    files: impl ExactSizeIterator<Item = (&'a str, &'a str)>,
) {
    ui.label(RichText::new(title).color(palette::TEXT_DIM));
    if files.len() == 0 {
        ui.label(RichText::new("none").color(palette::TEXT_DIM).small());
        return;
    }
    for (file_name, about) in files {
        let row = file_row(
            ui,
            RichText::new(file_name),
            None,
            Some(about),
            &[("Open", open_hint)],
        );
        if row.is_some() {
            app.open_project_file(file_name);
        }
    }
}

/// The bounces, each with Open (default app) and Play/Stop (the player here).
fn bounces(ui: &mut egui::Ui, app: &mut App, bounces: &[BounceView]) {
    ui.label(RichText::new("Bounces").color(palette::TEXT_DIM));
    if bounces.is_empty() {
        ui.label(RichText::new("none").color(palette::TEXT_DIM).small());
        return;
    }
    for bounce in bounces {
        let buttons = [
            ("Open", "Open in Default Media App"),
            play_button(bounce.playing),
        ];
        let mut name = RichText::new(&bounce.file_name);
        if bounce.playing {
            name = name.color(palette::PLAYING);
        }
        match file_row(ui, name, None, Some(&bounce.version), &buttons) {
            Some(0) => app.open_project_file(&bounce.file_name),
            Some(_) => app.play_or_stop_bounce(&bounce.file_name),
            None => {}
        }
    }
}

/// Play or Stop, with what it does on hover.
pub fn play_button(playing: bool) -> (&'static str, &'static str) {
    if playing {
        ("Stop", "Stop playing")
    } else {
        ("Play", "Play in tune_journal")
    }
}

/// The position slider and `elapsed / length`. Dragging shows the new position at once and moves
/// playback when let go, so the audio does not stutter through every point on the way.
fn player_bar(ui: &mut egui::Ui, app: &mut App, player: &PlayerView) {
    let label = ui.label(RichText::new("Player").color(palette::TEXT_DIM));
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(&player.time);
            let Some(length) = player.length else {
                return;
            };
            let mut seconds = player.position.as_secs_f32();
            ui.spacing_mut().slider_width = ui.available_width();
            let slider = Slider::new(&mut seconds, 0.0..=length.as_secs_f32())
                .show_value(false)
                .trailing_fill(true);
            let response = ui.add(slider).labelled_by(label.id);
            let to = Duration::from_secs_f32(seconds.max(0.0));
            if response.dragged() {
                app.scrub(to);
            }
            if response.drag_stopped() || (response.changed() && !response.dragged()) {
                app.seek(to);
            }
        });
    });
}

/// One line: `name` (truncated, in its own colour; on hover `name_hint`, or the full name), `about` dimmed, and
/// `buttons` from the right edge inwards, each a label and what it does on hover. Returns which
/// button was clicked.
fn file_row(
    ui: &mut egui::Ui,
    name: RichText,
    name_hint: Option<&str>,
    about: Option<&str>,
    buttons: &[(&str, &str)],
) -> Option<usize> {
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let mut clicked = None;
            for (index, (label, hint)) in buttons.iter().enumerate() {
                if ui.button(*label).on_hover_text(*hint).clicked() {
                    clicked = Some(index);
                }
            }
            if let Some(about) = about {
                ui.label(RichText::new(about).color(palette::TEXT_DIM));
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let label = ui.add(Label::new(name).truncate());
                if let Some(hint) = name_hint {
                    label.on_hover_text(hint);
                }
            });
            clicked
        })
        .inner
    })
    .inner
}

/// The note editor. Every change goes to the controller, which decides when to save.
fn note(ui: &mut egui::Ui, app: &mut App, note: &NoteView) {
    let label = ui
        .horizontal(|ui| {
            let label = ui.label(RichText::new("Notes").color(palette::TEXT_DIM));
            if let Some(status) = note.status {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(status.label())
                            .color(palette::TEXT_DIM)
                            .small(),
                    );
                });
            }
            label
        })
        .inner;
    if let Some(problem) = &note.problem {
        ui.add(Label::new(RichText::new(problem.message()).color(palette::ERROR)).wrap());
    }
    if matches!(note.problem, Some(NoteViewProblem::ChangedOnDisk(_))) {
        ui.horizontal(|ui| {
            if ui.button("Overwrite").clicked() {
                app.overwrite_note();
            }
            if ui.button("Reload").clicked() {
                app.reload_note();
            }
        });
    }
    let mut text = note.text.clone();
    let editor = TextEdit::multiline(&mut text)
        .interactive(note.editable())
        .desired_width(f32::INFINITY)
        .desired_rows(16);
    let response = ui.add(editor).labelled_by(label.id);
    if response.changed() {
        app.edit_note(text);
    }
}
