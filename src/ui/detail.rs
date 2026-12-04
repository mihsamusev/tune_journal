//! The detail pane: the selected project's fields, sets, bounces, the player and the note.

use std::time::Duration;

use eframe::egui::{self, Align, Label, Layout, RichText, Slider, TextEdit};

use super::icons::{self, Icon};
use super::palette;
use crate::app::{
    App, BounceView, DetailView, ListView, NoteView, NoteViewProblem, PlayerView, RenameView,
    TimerControls,
};

/// The selected project: its fields, files, the player if it plays one of its bounces, and the note.
pub fn show(ui: &mut egui::Ui, app: &mut App, view: &ListView) {
    let Some(detail) = &view.detail else {
        ui.label(RichText::new("Select a project").color(palette::TEXT_DIM));
        return;
    };
    if let Some(rename) = &detail.rename {
        name_field(ui, app, rename);
    } else {
        ui.horizontal(|ui| {
            ui.heading(&detail.name);
            let clicked = ui
                .add_enabled_ui(detail.relocation_refused.is_none(), |ui| {
                    let button = icons::button(ui, Icon::Rename);
                    match &detail.relocation_refused {
                        Some(reason) => button.on_disabled_hover_text(reason),
                        None => button,
                    }
                    .clicked()
                })
                .inner;
            if clicked {
                app.start_renaming();
            }
        });
    }
    ui.horizontal(|ui| {
        ui.label(RichText::new(detail.category).color(palette::ACCENT));
        if let Some(note) = &detail.open_in_live {
            let colour = if note.sure() {
                palette::PLAYING
            } else {
                palette::TEXT_DIM
            };
            ui.label(RichText::new("·").color(palette::TEXT_DIM));
            ui.label(RichText::new(note.label()).color(colour))
                .on_hover_text(&note.reason);
        }
    });
    move_to(ui, app, detail);
    ui.add_space(8.0);
    egui::Grid::new("detail_fields")
        .num_columns(2)
        .spacing([12.0, 4.0])
        .show(ui, |ui| {
            ui.label(RichText::new("Time Spent").color(palette::TEXT_DIM));
            ui.horizontal(|ui| timer(ui, app, detail));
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
        Icon::Folder,
    );
    if open {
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
    files(ui, app, "Ableton Sets", Icon::Set, sets);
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

/// The project's name as a text field: Enter renames, Escape or a click elsewhere cancels. Under it
/// the folder name it will get, or why it cannot be renamed to that.
fn name_field(ui: &mut egui::Ui, app: &mut App, rename: &RenameView) {
    let label = ui.label(RichText::new("Name").color(palette::TEXT_DIM));
    let mut text = rename.text.clone();
    let field = TextEdit::singleline(&mut text)
        .font(egui::TextStyle::Heading)
        .desired_width(f32::INFINITY);
    let response = ui.add(field).labelled_by(label.id);
    if response.changed() {
        app.edit_name(text);
    }
    if response.lost_focus() {
        if ui.input(|input| input.key_pressed(egui::Key::Enter)) {
            app.confirm_rename();
            // If it was refused the field stays: take the focus back now, or the next frame sees it
            // lost and cancels. If it renamed, the field is gone and this does nothing.
            response.request_focus();
        } else {
            app.cancel_renaming();
        }
    } else if !response.has_focus() {
        // Just opened: type in it.
        response.request_focus();
    }
    if let Some(problem) = &rename.problem {
        ui.add(Label::new(RichText::new(problem).color(palette::ERROR)).wrap());
    } else if let Some(folder) = &rename.folder {
        ui.label(RichText::new(format!("Folder: {folder}")).color(palette::TEXT_DIM));
    }
}

/// The project's time and its timer buttons: Start, or Pause/Resume and Stop while its timer is on.
/// The time is green while it counts.
fn timer(ui: &mut egui::Ui, app: &mut App, detail: &DetailView) {
    let mut time = RichText::new(&detail.time_spent);
    if detail.timer == TimerControls::Running {
        time = time.color(palette::PLAYING);
    }
    ui.label(time);
    match &detail.timer {
        TimerControls::Start { refused } => {
            let clicked = ui
                .add_enabled_ui(refused.is_none(), |ui| {
                    let button = icons::button(ui, Icon::StartTimer);
                    match refused {
                        Some(reason) => button.on_disabled_hover_text(reason),
                        None => button,
                    }
                    .clicked()
                })
                .inner;
            if clicked {
                app.start_timer();
            }
        }
        TimerControls::Running | TimerControls::Paused => {
            let pause_or_resume = if detail.timer == TimerControls::Running {
                Icon::PauseTimer
            } else {
                Icon::ResumeTimer
            };
            if icons::button(ui, pause_or_resume).clicked() {
                app.pause_or_resume_timer();
            }
            if icons::button(ui, Icon::StopTimer).clicked() {
                app.stop_timer();
            }
        }
    }
}

/// "Move to" and a button per other category; disabled, with the reason on hover, when refused.
fn move_to(ui: &mut egui::Ui, app: &mut App, detail: &DetailView) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Move to").color(palette::TEXT_DIM));
        ui.add_enabled_ui(detail.relocation_refused.is_none(), |ui| {
            for category in &detail.move_to {
                let button = ui.button(category.label());
                let button = match &detail.relocation_refused {
                    Some(reason) => button.on_disabled_hover_text(reason),
                    None => button,
                };
                if button.clicked() {
                    app.move_selected_to(*category);
                }
            }
        });
    });
}

/// A titled list of the project's files, each with what describes it (a date) and an `open` icon
/// button that hands it to its default app.
fn files<'a>(
    ui: &mut egui::Ui,
    app: &mut App,
    title: &str,
    open: Icon,
    files: impl ExactSizeIterator<Item = (&'a str, &'a str)>,
) {
    ui.label(RichText::new(title).color(palette::TEXT_DIM));
    if files.len() == 0 {
        ui.label(RichText::new("none").color(palette::TEXT_DIM).small());
        return;
    }
    for (file_name, about) in files {
        if file_row(ui, RichText::new(file_name), None, Some(about), open) {
            app.open_project_file(file_name);
        }
    }
}

/// The bounces, each with Play/Pause. (To hand one to another app, open the project folder.)
fn bounces(ui: &mut egui::Ui, app: &mut App, bounces: &[BounceView]) {
    ui.label(RichText::new("Bounces").color(palette::TEXT_DIM));
    if bounces.is_empty() {
        ui.label(RichText::new("none").color(palette::TEXT_DIM).small());
        return;
    }
    for bounce in bounces {
        let mut name = RichText::new(&bounce.file_name);
        if bounce.playing {
            name = name.color(palette::PLAYING);
        }
        let button = icons::play_or_pause(bounce.playing);
        if file_row(ui, name, None, Some(&bounce.version), button) {
            app.play_or_pause_bounce(&bounce.file_name);
        }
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

/// One line: `name` (truncated, in its own colour; on hover `name_hint`, or the full name), `about`
/// dimmed, and the icon `button` at the right edge. Returns whether it was clicked.
fn file_row(
    ui: &mut egui::Ui,
    name: RichText,
    name_hint: Option<&str>,
    about: Option<&str>,
    button: Icon,
) -> bool {
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let clicked = icons::button(ui, button).clicked();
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
