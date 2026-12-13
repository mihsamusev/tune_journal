//! The Overview (design 5.6): one square per day over the last 52 weeks, greener the more time was
//! worked, with the day's time per project on hover.

use eframe::egui::{
    self, Align, Align2, FontId, Grid, Layout, Rect, RichText, Role, Sense, Stroke, StrokeKind,
    Vec2, WidgetInfo, pos2, vec2,
};

use super::palette;
use crate::app::{DayView, OverviewView};
use crate::domain::activity::Level;

/// A day's square.
const CELL: f32 = 12.0;
/// From one square to the next, across and down.
const STEP: f32 = 15.0;
/// Room left of the grid for the weekday names.
const WEEKDAYS: f32 = 30.0;
/// Room over the grid for the month names.
const MONTHS: f32 = 16.0;
/// A square's corner.
const ROUNDING: f32 = 2.0;

/// The whole Overview, in the window's middle.
pub fn show(ui: &mut egui::Ui, view: &OverviewView) {
    egui::ScrollArea::both().show(ui, |ui| {
        ui.add_space(12.0);
        ui.label(RichText::new(&view.summary).color(palette::TEXT_STRONG));
        ui.add_space(10.0);
        let grid = grid(ui, view);
        ui.add_space(6.0);
        // The legend ends under the grid's right edge, as on a calendar.
        ui.allocate_ui_with_layout(
            vec2(grid.width(), STEP),
            Layout::right_to_left(Align::Center),
            legend,
        );
        if let Some(undated) = &view.undated {
            ui.add_space(10.0);
            ui.label(RichText::new(undated).color(palette::TEXT_DIM));
        }
    });
}

/// The squares, with month names over them and Mon, Wed and Fri to their left. Returns where it is.
fn grid(ui: &mut egui::Ui, view: &OverviewView) -> Rect {
    let size = vec2(
        WEEKDAYS + STEP * columns(view.weeks.len()) - (STEP - CELL),
        MONTHS + STEP * 7.0 - (STEP - CELL),
    );
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    // Not clipped to the grid: the last month's name may reach past its column.
    let painter = ui.painter();
    let font = FontId::proportional(11.0);
    for month in &view.months {
        painter.text(
            rect.min + vec2(WEEKDAYS + STEP * columns(month.week), 0.0),
            Align2::LEFT_TOP,
            &month.name,
            font.clone(),
            palette::TEXT_DIM,
        );
    }
    for (row, name) in [(0.0, "Mon"), (2.0, "Wed"), (4.0, "Fri")] {
        painter.text(
            pos2(rect.min.x, rect.min.y + MONTHS + STEP * row + CELL / 2.0),
            Align2::LEFT_CENTER,
            name,
            font.clone(),
            palette::TEXT_DIM,
        );
    }
    for (week, x) in view.weeks.iter().zip(steps()) {
        for (day, y) in week.days.iter().zip(steps()) {
            let cell =
                Rect::from_min_size(rect.min + vec2(WEEKDAYS + x, MONTHS + y), Vec2::splat(CELL));
            square(ui, cell, day);
        }
    }
    rect
}

/// One day: its shade, an outline while hovered, and its time per project on hover.
fn square(ui: &mut egui::Ui, cell: Rect, day: &DayView) {
    let response = ui.interact(cell, ui.scope_id().with(&day.date), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(cell, ROUNDING, palette::activity(day.level));
    if response.hovered() {
        painter.rect_stroke(
            cell,
            ROUNDING,
            Stroke::new(1.0, palette::TEXT_STRONG),
            StrokeKind::Inside,
        );
    }
    let label = format!("{}: {}", day.date, day.total);
    response.widget_info(|| WidgetInfo::labeled(Role::Cell, true, &label));
    response.on_hover_ui(|ui| day_hint(ui, day));
}

/// "Sat 12 Dec 2026 · 2 h 15 min", then each project's time.
fn day_hint(ui: &mut egui::Ui, day: &DayView) {
    ui.label(RichText::new(format!("{} · {}", day.date, day.total)).color(palette::TEXT_STRONG));
    if day.projects.is_empty() {
        return;
    }
    ui.add_space(2.0);
    Grid::new("day_projects")
        .num_columns(2)
        .spacing([16.0, 2.0])
        .show(ui, |ui| {
            for project in &day.projects {
                ui.label(&project.name);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(&project.time).color(palette::TEXT_DIM));
                });
                ui.end_row();
            }
        });
}

/// "Less", a square per level, "More"; each square says what it means on hover. Laid out right
/// to left.
fn legend(ui: &mut egui::Ui) {
    ui.spacing_mut().item_spacing.x = STEP - CELL;
    ui.label(RichText::new("More").color(palette::TEXT_DIM).size(11.0));
    for level in Level::ALL.into_iter().rev() {
        let (cell, response) = ui.allocate_exact_size(Vec2::splat(CELL), Sense::hover());
        ui.painter()
            .rect_filled(cell, ROUNDING, palette::activity(level));
        response.on_hover_text(level.label());
    }
    ui.label(RichText::new("Less").color(palette::TEXT_DIM).size(11.0));
}

/// Offsets of successive squares: 0, 15, 30, …
fn steps() -> impl Iterator<Item = f32> {
    (0_u16..).map(|n| STEP * f32::from(n))
}

/// `count` squares' worth of steps, for widths; a grid never holds more than a few hundred.
fn columns(count: usize) -> f32 {
    u16::try_from(count).map_or(f32::from(u16::MAX), f32::from)
}
