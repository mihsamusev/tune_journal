//! The egui window: draws [`ListView`](crate::app::ListView) and calls the controller. Kept thin;
//! behaviour lives in [`crate::app`].

mod detail;
mod icons;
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
        let (focused, close_requested) = ui
            .ctx()
            .input(|input| (input.focused, input.viewport().close_requested()));
        let cancel_close = window_events(&mut self.app, self.was_focused, focused, close_requested);
        self.was_focused = focused;
        if cancel_close {
            // The note's problem is on screen; quitting now would drop the typed text.
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        ui.ctx().request_repaint_after(wake_after(&self.app));

        let view = self.app.view(&self.time_zone);
        list::show(ui, &mut self.app, &view);
    }

    /// Last chance to save if the app ends without a close request the frame loop saw; a running
    /// timer is paused here so no time is lost.
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.app.quit();
    }
}

/// When the next frame must run even without input, since egui only redraws on input.
///
/// - While a bounce plays, the slider and the clock move: about 30 redraws a second.
/// - While the timer runs, its clock ticks every second (and the heartbeat is saved).
/// - While the note is unsaved, to save it once typing has paused.
/// - Otherwise, to check on Live (it starts, quits and loads sets while this window sits idle).
fn wake_after(app: &App) -> std::time::Duration {
    if app.is_playing() {
        std::time::Duration::from_millis(33)
    } else if app.timer_running() || app.note_unsaved() {
        std::time::Duration::from_millis(250)
    } else {
        crate::app::LIVE_POLL.unsigned_abs()
    }
}

/// What a frame does with focus changes and a close request, kept out of egui so it is tested.
/// Returns whether the close must be cancelled.
///
/// - Coming to the front rescans once (changes made in Finder or Live), not on every focused frame.
/// - Leaving for Live or Finder is a natural pause: the note saves without waiting.
/// - Closing saves the note; it is cancelled if the note still holds unsaved text.
fn window_events(app: &mut App, was_focused: bool, focused: bool, close_requested: bool) -> bool {
    if focused && !was_focused {
        app.refresh();
    }
    if was_focused && !focused {
        app.save_note_now();
    }
    app.tick();
    if close_requested {
        app.save_note_now();
        return !app.can_quit();
    }
    false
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
