//! Main window: a two-row toolbar (mode switch and tabs; filter and what runs) on top, then the
//! Overview, or the project table or the labels with the detail pane on the right.

use eframe::egui::{self, Align, Frame, Label, Layout, Margin, Panel, RichText, Sense, TextEdit};
use egui_extras::{Column, TableBuilder};

use super::{detail, icons, labels, overview, palette, settings, shortcuts};
use crate::app::{App, ListView, LiveView, Mode, RowView};
use crate::domain::listing::{SortColumn, SortDirection};

/// Height of a list row, and of the header.
pub const ROW_HEIGHT: f32 = 22.0;

/// Room kept free right of the detail pane's content for its scroll bar (egui's floating bar is 10
/// wide when hovered), so the bar never sits over the buttons at the right edge.
const SCROLL_GUTTER: i8 = 14;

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
    if let Some(overview_view) = &view.overview {
        // No list, so no detail pane: the grid has the window.
        egui::CentralPanel::default_margins()
            .frame(
                Frame::new()
                    .fill(palette::SURFACE)
                    .inner_margin(Margin::same(12)),
            )
            .show(ui, |ui| overview::show(ui, overview_view));
        settings::dialog(ui, app);
        return;
    }
    // Each mode has its own pane, so each keeps its width: a tracklist needs more room than a
    // project's fields, and the labels list less than the project list.
    let (pane, width) = match view.mode() {
        Mode::Overview | Mode::Projects => ("detail", 340.0),
        Mode::Labels => ("label_detail", 480.0),
    };
    Panel::right(pane)
        .resizable(true)
        .default_size(width)
        .min_size(300.0)
        .frame(
            Frame::new()
                .fill(palette::DETAIL)
                // The right side's room is the scroll gutter, inside the scroll area.
                .inner_margin(Margin {
                    left: 12,
                    right: 4,
                    top: 12,
                    bottom: 12,
                }),
        )
        .show(ui, |ui| {
            // Many sets and bounces must not push the notes off the window.
            let scroll = egui::ScrollArea::vertical().content_margin(Margin {
                right: SCROLL_GUTTER,
                ..Margin::ZERO
            });
            match &view.labels {
                // Filling the pane keeps its width: the tracklist's names take what is there.
                Some(labels_view) => scroll
                    .auto_shrink([false, true])
                    .show(ui, |ui| labels::detail(ui, app, labels_view)),
                None => scroll.show(ui, |ui| detail::show(ui, app, view)),
            };
        });
    egui::CentralPanel::default_margins()
        .frame(
            Frame::new()
                .fill(palette::SURFACE)
                .inner_margin(Margin::same(6)),
        )
        .show(ui, |ui| match &view.labels {
            Some(labels_view) => labels::table(ui, app, labels_view, scroll_to_selection),
            None => table(ui, app, view, scroll_to_selection),
        });
    if let Some(labels_view) = &view.labels {
        labels::delete_dialog(ui, app, labels_view);
    }
    settings::dialog(ui, app);
}

/// Two rows: what to look at (mode, categories) with Refresh and Settings; then the filter and what
/// runs now (the timer, the player, Live).
fn toolbar(ui: &mut egui::Ui, app: &mut App, view: &ListView) {
    ui.horizontal(|ui| navigation(ui, app, view));
    ui.add_space(4.0);
    ui.horizontal(|ui| activity(ui, app, view));
}

/// The first row: Overview | Projects | Labels, the category tabs (or New label), and Refresh and
/// Settings on the right.
fn navigation(ui: &mut egui::Ui, app: &mut App, view: &ListView) {
    let modes = [
        (Mode::Overview, "Overview"),
        (Mode::Projects, "Projects"),
        (Mode::Labels, "Labels"),
    ];
    for (mode, title) in modes {
        if ui.selectable_label(view.mode() == mode, title).clicked() {
            app.show_mode(mode);
        }
    }
    match view.mode() {
        Mode::Overview => {}
        Mode::Projects => {
            ui.separator();
            for tab in &view.tabs {
                if ui.selectable_label(tab.active, &tab.label).clicked() {
                    app.show_category(tab.category);
                }
            }
        }
        Mode::Labels => {
            ui.separator();
            if ui.button("New label").clicked() {
                app.start_new_label();
            }
        }
    }
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        if ui.button("Settings").clicked() {
            app.open_settings();
        }
        if ui.button("Refresh").clicked() {
            app.refresh();
        }
    });
}

/// The second row: the filter (not on the Overview, which has no list), then the timer and the
/// player, and Live's status on the right.
fn activity(ui: &mut egui::Ui, app: &mut App, view: &ListView) {
    let hint = match view.mode() {
        Mode::Overview => None,
        Mode::Projects => Some("name or label"),
        Mode::Labels => Some("label"),
    };
    if let Some(hint) = hint {
        let label = ui.label("Filter");
        let mut text = app.filter_text().to_owned();
        let edit = TextEdit::singleline(&mut text)
            .hint_text(hint)
            .desired_width(200.0);
        if ui.add(edit).labelled_by(label.id).changed() {
            app.set_filter_text(text);
        }
    }
    if let Some(timer) = &view.timer {
        // The timer, wherever you are in the list: its project, total time and controls.
        if hint.is_some() {
            ui.separator();
        }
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
    if let Some(live) = &view.live {
        // The trailing end, where status sits on macOS: Live, while it runs.
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            live_status(ui, live);
        });
    }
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
        // The Overview's own total is over its grid.
        let footer = match (&view.overview, &view.labels) {
            (Some(_), _) => "",
            (None, Some(labels_view)) => labels_view.footer.as_str(),
            (None, None) => view.footer.as_str(),
        };
        ui.label(RichText::new(footer).color(palette::TEXT_DIM));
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
        ("Duration", SortColumn::Duration),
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
        .column(Column::initial(75.0).at_least(50.0).clip(true))
        .column(
            Column::remainder()
                .at_least(70.0)
                .clip(true)
                .resizable(false),
        )
        .column(Column::initial(85.0).at_least(60.0).clip(true))
        .column(Column::initial(80.0).at_least(60.0).clip(true))
        .column(Column::initial(105.0).at_least(60.0).clip(true))
        .column(Column::initial(60.0).at_least(50.0).clip(true))
        .column(Column::initial(65.0).at_least(50.0).clip(true))
        .header(ROW_HEIGHT, |mut header| {
            for (title, column) in columns {
                header.col(|ui| {
                    let sort = (view.sort.0 == column).then_some(view.sort.1);
                    if ui.add(header_label(title, sort)).clicked() {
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

/// A column header to click; `sort` is its direction when the list is sorted on it.
pub fn header_label(title: &str, sort: Option<SortDirection>) -> Label {
    let text = match sort {
        Some(SortDirection::Ascending) => format!("{title} ↑"),
        Some(SortDirection::Descending) => format!("{title} ↓"),
        None => title.to_owned(),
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
        row.duration.as_str(),
    ] {
        table_row.col(|ui| {
            ui.add(Label::new(text).selectable(false));
        });
    }
}
