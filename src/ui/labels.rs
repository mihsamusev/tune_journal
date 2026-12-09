//! Labels mode (design 5.5): the labels list, the selected label with its tracklist, the name
//! field for a new or renamed label, and the question Delete asks.

use eframe::egui::{self, Align, Label, Layout, RichText, Sense, TextEdit};
use egui_extras::{Column, TableBuilder};

use super::icons::{self, Icon};
use super::{list, palette};
use crate::app::{App, LabelDetailView, LabelNameView, LabelsView, TrackView};
use crate::domain::labels::Step;
use crate::domain::labels::listing::LabelColumn;

/// The labels, sortable, with the New label field on top while it is open. `scroll_to_selection`
/// brings the selected row into view (it was moved by a key).
pub fn table(ui: &mut egui::Ui, app: &mut App, view: &LabelsView, scroll_to_selection: bool) {
    if let Some(field) = &view.new_label {
        name_field(ui, app, "New label", field);
        ui.add_space(8.0);
    }
    let columns = [
        ("Name", LabelColumn::Name),
        ("Tracks", LabelColumn::Tracks),
        ("Time Spent", LabelColumn::TimeSpent),
        ("Duration", LabelColumn::Duration),
    ];
    let mut clicked_header = None;
    let mut clicked_row = None;
    let mut builder = TableBuilder::new(ui);
    if scroll_to_selection && let Some(index) = view.rows.iter().position(|row| row.selected) {
        builder = builder.scroll_to_row(index, None);
    }
    builder
        .striped(true)
        .sense(Sense::click())
        .cell_layout(Layout::left_to_right(Align::Center))
        .resizable(true)
        // As in the project list: the name takes what the others leave and is not resizable.
        .column(
            Column::remainder()
                .at_least(120.0)
                .clip(true)
                .resizable(false),
        )
        .column(Column::initial(70.0).at_least(50.0).clip(true))
        .column(Column::initial(90.0).at_least(60.0).clip(true))
        .column(Column::initial(80.0).at_least(60.0).clip(true))
        .header(list::ROW_HEIGHT, |mut header| {
            for (title, column) in columns {
                header.col(|ui| {
                    let sort = (view.sort.0 == column).then_some(view.sort.1);
                    if ui.add(list::header_label(title, sort)).clicked() {
                        clicked_header = Some(column);
                    }
                });
            }
        })
        .body(|body| {
            body.rows(list::ROW_HEIGHT, view.rows.len(), |mut table_row| {
                let Some(row) = view.rows.get(table_row.index()) else {
                    return;
                };
                table_row.set_selected(row.selected);
                for text in [&row.name, &row.tracks, &row.time_spent] {
                    table_row.col(|ui| {
                        ui.add(Label::new(text.as_str()).truncate().selectable(false));
                    });
                }
                table_row.col(|ui| {
                    let duration = ui.add(Label::new(row.duration.as_str()).selectable(false));
                    if let Some(hint) = &row.duration_hint {
                        duration.on_hover_text(hint);
                    }
                });
                if table_row.response().clicked() {
                    clicked_row = Some(row.id);
                }
            });
        });
    if let Some(column) = clicked_header {
        app.sort_labels_by(column);
    }
    if let Some(id) = clicked_row {
        app.select_label(id);
    }
}

/// The selected label: its name (or the rename field), Delete, the summary and the tracklist.
pub fn detail(ui: &mut egui::Ui, app: &mut App, view: &LabelsView) {
    let Some(detail) = &view.detail else {
        ui.label(RichText::new("Select a label").color(palette::TEXT_DIM));
        return;
    };
    if let Some(field) = &detail.rename {
        name_field(ui, app, "Name", field);
    } else {
        ui.horizontal(|ui| {
            ui.heading(&detail.name);
            if icons::button(ui, Icon::Rename).clicked() {
                app.start_renaming_label();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Delete").clicked() {
                    app.request_delete_label();
                }
            });
        });
    }
    ui.label(RichText::new(&detail.summary).color(palette::TEXT_DIM));
    ui.add_space(12.0);
    tracklist(ui, app, detail);
    ui.add_space(12.0);
    super::detail::note(ui, app, &detail.note);
}

fn tracklist(ui: &mut egui::Ui, app: &mut App, detail: &LabelDetailView) {
    if detail.tracks.is_empty() {
        ui.label(
            RichText::new("No tracks yet: give projects this label in Projects mode.")
                .color(palette::TEXT_DIM),
        );
        return;
    }
    let mut clicked = None;
    TableBuilder::new(ui)
        .id_salt("tracklist")
        .vscroll(false)
        .cell_layout(Layout::left_to_right(Align::Center))
        .column(Column::auto().at_least(18.0))
        // The name takes what the others leave, so the buttons stay in the pane.
        .column(Column::remainder().at_least(60.0).clip(true))
        .column(Column::auto())
        .column(Column::auto())
        .column(Column::auto())
        .header(list::ROW_HEIGHT, |mut header| {
            for title in ["#", "Name", "Category", "Duration", ""] {
                header.col(|ui| {
                    ui.label(RichText::new(title).color(palette::TEXT_DIM));
                });
            }
        })
        .body(|body| {
            body.rows(
                list::ROW_HEIGHT + 4.0,
                detail.tracks.len(),
                |mut table_row| {
                    let Some(track) = detail.tracks.get(table_row.index()) else {
                        return;
                    };
                    if let Some(action) = track_row(&mut table_row, track) {
                        clicked = Some((track.project, action));
                    }
                },
            );
        });
    match clicked {
        Some((project, TrackAction::Move(step))) => app.move_in_label(project, step),
        Some((project, TrackAction::Show)) => app.show_project(project),
        Some((project, TrackAction::Remove)) => app.remove_from_label(project),
        None => {}
    }
}

/// What a track's buttons ask for.
#[derive(Debug, Clone, Copy)]
enum TrackAction {
    Move(Step),
    Show,
    Remove,
}

/// A track's cells: number, name, category, duration and its buttons. Tracks the scan did not find
/// are dimmed and have no →. (Time spent is only the label's total, in the summary.)
fn track_row(
    table_row: &mut egui_extras::TableRow<'_, '_>,
    track: &TrackView,
) -> Option<TrackAction> {
    let dim = |text: &str| RichText::new(text).color(palette::TEXT_DIM);
    let text = |text: &str| {
        if track.found {
            RichText::new(text)
        } else {
            dim(text)
        }
    };
    table_row.col(|ui| {
        ui.label(dim(&track.number.to_string()));
    });
    table_row.col(|ui| {
        ui.add(Label::new(text(&track.name)).truncate());
    });
    table_row.col(|ui| {
        ui.label(text(track.category));
    });
    table_row.col(|ui| {
        ui.label(text(&track.duration));
    });
    let mut action = None;
    table_row.col(|ui| {
        let enabled_button = |ui: &mut egui::Ui, enabled: bool, icon: Icon| {
            ui.add_enabled_ui(enabled, |ui| icons::button(ui, icon))
                .inner
                .clicked()
        };
        if enabled_button(ui, track.can_move_up, Icon::MoveUp) {
            action = Some(TrackAction::Move(Step::Up));
        }
        if enabled_button(ui, track.can_move_down, Icon::MoveDown) {
            action = Some(TrackAction::Move(Step::Down));
        }
        if track.found && icons::button(ui, Icon::ShowProject).clicked() {
            action = Some(TrackAction::Show);
        }
        if icons::button(ui, Icon::RemoveFromLabel).clicked() {
            action = Some(TrackAction::Remove);
        }
    });
    action
}

/// A label's name as a text field: Enter takes it, Escape or a click elsewhere cancels. Why the
/// last Enter did not take it shows in red under it.
fn name_field(ui: &mut egui::Ui, app: &mut App, title: &str, field: &LabelNameView) {
    let label = ui.label(RichText::new(title).color(palette::TEXT_DIM));
    let mut text = field.text.clone();
    let edit = TextEdit::singleline(&mut text)
        .font(egui::TextStyle::Heading)
        .desired_width(f32::INFINITY);
    let response = ui.add(edit).labelled_by(label.id);
    if response.changed() {
        app.edit_label_name(text);
    }
    if response.lost_focus() {
        if ui.input(|input| input.key_pressed(egui::Key::Enter)) {
            app.confirm_label_name();
            // Refused: keep typing in it. Taken: the field is gone and this does nothing.
            response.request_focus();
        } else {
            app.cancel_label_name();
        }
    } else if !response.has_focus() {
        // Just opened: type in it.
        response.request_focus();
    }
    if let Some(problem) = &field.problem {
        ui.add(Label::new(RichText::new(problem).color(palette::ERROR)).wrap());
    }
}

/// Delete's question, over everything, until it is answered.
pub fn delete_dialog(ui: &mut egui::Ui, app: &mut App, view: &LabelsView) {
    let Some(question) = &view.delete_question else {
        return;
    };
    let answer = egui::Modal::new(egui::Id::unique("delete_label"))
        .show(ui.ctx(), |ui| {
            ui.label(question);
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if ui.button("Delete").clicked() {
                    Some(true)
                } else if ui.button("Cancel").clicked() {
                    Some(false)
                } else {
                    None
                }
            })
            .inner
        })
        .inner;
    match answer {
        Some(true) => app.confirm_delete_label(),
        Some(false) => app.cancel_delete_label(),
        None => {}
    }
}
