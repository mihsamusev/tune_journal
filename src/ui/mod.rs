//! The egui window: draws [`ListView`](crate::app::ListView) and calls the controller. Kept thin;
//! behaviour lives in [`crate::app`].

mod list;
mod palette;

use eframe::egui::{self, RichText, ScrollArea};
use jiff::tz::TimeZone;

use crate::app::App;

/// Opens the main window and runs until it is closed.
pub fn run(app: App, time_zone: TimeZone) -> eframe::Result {
    let window = Window {
        app,
        time_zone,
        was_focused: true,
    };
    eframe::run_native(
        "tune_journal",
        options(),
        Box::new(|creation| {
            setup(&creation.egui_ctx);
            Ok(Box::new(window))
        }),
    )
}

/// Opens a window that shows why the app could not start.
pub fn run_error(message: String) -> eframe::Result {
    eframe::run_native(
        "tune_journal",
        options(),
        Box::new(|creation| {
            setup(&creation.egui_ctx);
            Ok(Box::new(ErrorWindow { message }))
        }),
    )
}

fn options() -> eframe::NativeOptions {
    eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("tune_journal")
            .with_inner_size([1100.0, 700.0]),
        ..Default::default()
    }
}

/// Fonts and the always-dark palette. The theme is pinned to dark so a Mac in light mode does not
/// swap in egui's light visuals.
fn setup(ctx: &egui::Context) {
    ctx.set_fonts(palette::fonts());
    ctx.set_theme(egui::Theme::Dark);
    ctx.set_visuals_of(egui::Theme::Dark, palette::visuals());
}

#[derive(Debug)]
struct Window {
    app: App,
    time_zone: TimeZone,
    was_focused: bool,
}

impl eframe::App for Window {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // Rescan when the window comes back to the front: picks up changes made in Finder or Live.
        let focused = ui.ctx().input(|input| input.focused);
        if gained_focus(self.was_focused, focused) {
            self.app.refresh();
        }
        self.was_focused = focused;

        let view = self.app.view(&self.time_zone);
        list::show(ui, &mut self.app, &view);
    }
}

/// True only on the frame the window comes to the front, so the vault is rescanned once per focus,
/// not on every frame while focused.
fn gained_focus(was_focused: bool, focused: bool) -> bool {
    focused && !was_focused
}

#[derive(Debug)]
struct ErrorWindow {
    message: String,
}

impl eframe::App for ErrorWindow {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default_margins().show(ui, |ui| {
            ui.heading(RichText::new("tune_journal cannot start").color(palette::ERROR));
            ui.add_space(8.0);
            ScrollArea::vertical().show(ui, |ui| {
                ui.label(&self.message);
            });
            ui.add_space(8.0);
            ui.label(
                RichText::new("Fix the file named above and start the app again.")
                    .color(palette::TEXT_DIM),
            );
        });
    }
}

#[cfg(test)]
mod tests;
