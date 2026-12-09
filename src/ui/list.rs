//! Main window: tabs and filter on top, the project table, the detail pane on the right.

use eframe::egui::{self, Align, Frame, Label, Layout, Margin, Panel, RichText, Sense, TextEdit};
use egui_extras::{Column, TableBuilder};

use super::{detail, icons, palette, settings, shortcuts};
use crate::app::{App, ListView, LiveView, RowView};
use crate::domain::listing::{SortColumn, SortDirection};

const ROW_HEIGHT: f32 = 22.0;

/// Draws the whole window for `view`, sending clicks to `app`.
/// `scroll_to_selection` brings the selected row into view (it was moved by a key).
pub fn show(ui: &mut egui::Ui, app: &mut App, view: &ListView, scroll_to_selection: bool) {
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
        .show(ui, |ui| footer(ui, app, view));
    Panel::right("detail")
        .resizable(true)
        .default_size(340.0)
        .min_size(300.0)
        .frame(
            Frame::new()
                .fill(palette::DETAIL)
                .inner_margin(Margin::same(12)),
        )
        .show(ui, |ui| {
            // Many sets and bounces must not push the notes off the window.
            egui::ScrollArea::vertical().show(ui, |ui| detail::show(ui, app, view));
        });
    egui::CentralPanel::default_margins()
        .frame(
            Frame::new()
                .fill(palette::SURFACE)
                .inner_margin(Margin::same(6)),
        )
        .show(ui, |ui| table(ui, app, view, scroll_to_selection));
    settings::dialog(ui, app);
}

fn toolbar(ui: &mut egui::Ui, app: &mut App, view: &ListView) {
    ui.horizontal(|ui| {
        for tab in &view.tabs {
            if ui.selectable_label(tab.active, &tab.label).clicked() {
                app.show_category(tab.category);
            }
        }
        if let Some(timer) = &view.timer {
            // The timer, wherever you are in the list: its project, total time and controls.
            ui.separator();
            let pause_or_resume = if timer.running {
                icons::Icon::PauseTimer
            } else {
                icons::Icon::ResumeTimer
            };
            if icons::button(ui, pause_or_resume).clicked() {
                app.pause_or_resume_timer();
            }
            let mut name = RichText::new(&timer.project_name);
            let mut time = RichText::new(&timer.time).color(palette::TEXT_DIM);
            if timer.running {
                name = name.color(palette::PLAYING);
                time = time.color(palette::PLAYING);
            }
            ui.label(name);
            ui.label(time);
            if icons::button(ui, icons::Icon::StopTimer).clicked() {
                app.stop_timer();
            }
        }
        if let Some(player) = &view.player {
            // What plays, wherever you are in the list, with a button to stop or resume it.
            ui.separator();
            if icons::button(ui, icons::play_or_pause(player.playing)).clicked() {
                app.play_or_pause();
            }
            let mut name = RichText::new(&player.project_name);
            if player.playing {
                name = name.color(palette::PLAYING);
            }
            ui.label(name).on_hover_text(&player.file_name);
            ui.label(RichText::new(&player.time).color(palette::TEXT_DIM));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            // Top right corner, the trailing end where status sits on macOS: Live, while it runs.
            if let Some(live) = &view.live {
                live_status(ui, live);
                ui.separator();
            }
            if ui.button("Settings").clicked() {
                app.open_settings();
            }
            if ui.button("Refresh").clicked() {
                app.refresh();
            }
            let mut text = app.filter_text().to_owned();
            let edit = TextEdit::singleline(&mut text)
                .hint_text("name or label")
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

/// A dot and "Live · <loaded project>"; green when known, dimmed when what Live has is unknown.
/// Hovering gives since when it runs and the loaded set, or why that is unknown.
fn live_status(ui: &mut egui::Ui, live: &LiveView) {
    let colour = if live.known {
        palette::PLAYING
    } else {
        palette::TEXT_DIM
    };
    // Right to left: the label is added first so the dot lands before it.
    let label = ui.label(RichText::new(&live.label).color(colour));
    let dot = icons::dot(ui, colour);
    label.union(dot).on_hover_text(&live.hint);
}

fn footer(ui: &mut egui::Ui, app: &mut App, view: &ListView) {
    for problem in &view.problems {
        ui.label(RichText::new(problem).color(palette::ERROR));
    }
    for (index, notice) in view.notices.iter().enumerate() {
        ui.horizontal(|ui| {
            if ui.small_button("OK").clicked() {
                app.dismiss_notice(index);
            }
            ui.add(Label::new(RichText::new(notice).color(palette::ACCENT)).wrap());
        });
    }
    ui.horizontal(|ui| {
        ui.label(RichText::new(&view.footer).color(palette::TEXT_DIM));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(shortcuts::HINTS).color(palette::TEXT_DIM.gamma_multiply(0.8)));
        });
    });
}

fn table(ui: &mut egui::Ui, app: &mut App, view: &ListView, scroll_to_selection: bool) {
    let columns = [
        ("Label", SortColumn::Label),
        ("Name", SortColumn::Name),
        ("Category", SortColumn::Category),
        ("Time Spent", SortColumn::TimeSpent),
        ("Last edited", SortColumn::LastEdited),
        ("Bounce", SortColumn::LatestBounce),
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
        // Name takes what the others leave, so a narrow window shrinks names, not the columns
        // around them; the other borders can be dragged. Name itself must not be resizable: egui_extras
        // only recomputes a remainder column that is not, otherwise it keeps its old width.
        .resizable(true)
        .column(Column::initial(90.0).at_least(50.0).clip(true))
        .column(
            Column::remainder()
                .at_least(80.0)
                .clip(true)
                .resizable(false),
        )
        .column(Column::initial(100.0).at_least(60.0).clip(true))
        .column(Column::initial(90.0).at_least(60.0).clip(true))
        .column(Column::initial(120.0).at_least(60.0).clip(true))
        .column(Column::initial(70.0).at_least(50.0).clip(true))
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
        ui.add(Label::new(&row.label).truncate().selectable(false));
    });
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
        row.latest_bounce.as_str(),
    ] {
        table_row.col(|ui| {
            ui.add(Label::new(text).selectable(false));
        });
    }
}
