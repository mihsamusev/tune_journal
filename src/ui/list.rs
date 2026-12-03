//! Main window: tabs and filter on top, the project table, the detail pane on the right.

use eframe::egui::{self, Align, Frame, Label, Layout, Margin, Panel, RichText, Sense, TextEdit};
use egui_extras::{Column, TableBuilder};

use super::palette;
use crate::app::{App, DetailView, ListView, NoteView, NoteViewProblem, RowView};
use crate::domain::listing::{SortColumn, SortDirection};

const ROW_HEIGHT: f32 = 22.0;

/// Draws the whole window for `view`, sending clicks to `app`.
pub fn show(ui: &mut egui::Ui, app: &mut App, view: &ListView) {
    Panel::top("toolbar")
        .frame(
            Frame::new()
                .fill(palette::WINDOW)
                .inner_margin(Margin::same(8)),
        )
        .show(ui, |ui| toolbar(ui, app, view));
    Panel::bottom("footer")
        .frame(
            Frame::new()
                .fill(palette::WINDOW)
                .inner_margin(Margin::same(6)),
        )
        .show(ui, |ui| footer(ui, view));
    Panel::right("detail")
        .resizable(true)
        .default_size(340.0)
        .min_size(300.0)
        .frame(
            Frame::new()
                .fill(palette::DETAIL)
                .inner_margin(Margin::same(12)),
        )
        .show(ui, |ui| detail(ui, app, view.detail.as_ref()));
    egui::CentralPanel::default_margins()
        .frame(
            Frame::new()
                .fill(palette::SURFACE)
                .inner_margin(Margin::same(6)),
        )
        .show(ui, |ui| table(ui, app, view));
}

fn toolbar(ui: &mut egui::Ui, app: &mut App, view: &ListView) {
    ui.horizontal(|ui| {
        for tab in &view.tabs {
            if ui.selectable_label(tab.active, &tab.label).clicked() {
                app.show_category(tab.category);
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.button("Refresh").clicked() {
                app.refresh();
            }
            let mut text = app.filter_text().to_owned();
            let edit = TextEdit::singleline(&mut text)
                .hint_text("name")
                .desired_width(200.0);
            // Right-to-left: the field is added first so its label lands to its left.
            let field = ui.add(edit);
            let label = ui.label("Filter");
            if field.labelled_by(label.id).changed() {
                app.set_filter_text(text);
            }
        });
    });
}

fn footer(ui: &mut egui::Ui, view: &ListView) {
    for problem in &view.problems {
        ui.label(RichText::new(problem).color(palette::ERROR));
    }
    ui.label(RichText::new(&view.footer).color(palette::TEXT_DIM));
}

fn table(ui: &mut egui::Ui, app: &mut App, view: &ListView) {
    let columns = [
        ("Name", SortColumn::Name),
        ("Category", SortColumn::Category),
        ("Time", SortColumn::TimeSpent),
        ("Last edited", SortColumn::LastEdited),
    ];
    let mut clicked_header = None;
    let mut clicked_row = None;
    TableBuilder::new(ui)
        .striped(true)
        .sense(Sense::click())
        .cell_layout(Layout::left_to_right(Align::Center))
        .column(Column::remainder().at_least(160.0).clip(true))
        .column(Column::exact(100.0))
        .column(Column::exact(70.0))
        .column(Column::exact(120.0))
        .header(ROW_HEIGHT, |mut header| {
            for (title, column) in columns {
                header.col(|ui| {
                    if ui.add(header_label(title, column, view.sort)).clicked() {
                        clicked_header = Some(column);
                    }
                });
            }
        })
        .body(|body| {
            body.rows(ROW_HEIGHT, view.rows.len(), |mut table_row| {
                let Some(row) = view.rows.get(table_row.index()) else {
                    return;
                };
                table_row.set_selected(row.selected);
                cells(&mut table_row, row);
                if table_row.response().clicked() {
                    clicked_row = Some(row.path.clone());
                }
            });
        });
    if let Some(column) = clicked_header {
        app.sort_by(column);
    }
    if let Some(path) = clicked_row {
        app.select(path);
    }
}

fn header_label(title: &str, column: SortColumn, sort: (SortColumn, SortDirection)) -> Label {
    let text = match sort {
        (sorted, SortDirection::Ascending) if sorted == column => format!("{title} ↑"),
        (sorted, SortDirection::Descending) if sorted == column => format!("{title} ↓"),
        (_, SortDirection::Ascending | SortDirection::Descending) => title.to_owned(),
    };
    Label::new(RichText::new(text).strong()).sense(Sense::click())
}

fn cells(table_row: &mut egui_extras::TableRow<'_, '_>, row: &RowView) {
    table_row.col(|ui| {
        let name = if row.issue.is_some() {
            RichText::new(format!("! {}", row.name)).color(palette::ERROR)
        } else {
            RichText::new(&row.name)
        };
        ui.add(Label::new(name).truncate().selectable(false));
    });
    for text in [
        row.category,
        row.time_spent.as_str(),
        row.last_edited.as_str(),
    ] {
        table_row.col(|ui| {
            ui.add(Label::new(text).selectable(false));
        });
    }
}

fn detail(ui: &mut egui::Ui, app: &mut App, detail: Option<&DetailView>) {
    let Some(detail) = detail else {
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
            ui.label(RichText::new("Time").color(palette::TEXT_DIM));
            ui.label(&detail.time_spent);
            ui.end_row();
            ui.label(RichText::new("Last edited").color(palette::TEXT_DIM));
            ui.label(&detail.last_edited);
            ui.end_row();
        });
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        // Button first from the right, so a long path wraps in the space left of it.
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.button("Open Folder").clicked() {
                app.open_selected_folder();
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(
                    Label::new(RichText::new(&detail.path).color(palette::TEXT_DIM).small()).wrap(),
                );
            });
        });
    });
    if let Some(issue) = &detail.issue {
        ui.add_space(8.0);
        ui.add(Label::new(RichText::new(issue).color(palette::ERROR)).wrap());
    }
    ui.add_space(12.0);
    note(ui, app, &detail.note);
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
