//! The egui window: draws [`ListView`](crate::app::ListView) and calls the controller. Kept thin;
//! behaviour lives in [`crate::app`].

/// Drawn only to render the bundle's icon image (a macOS image test).
#[cfg(all(test, target_os = "macos"))]
mod app_icon;
mod detail;
mod icons;
mod labels;
mod list;
mod markdown;
mod overview;
mod palette;
mod settings;
mod shortcuts;

use eframe::egui::{self, RichText, ScrollArea};
use jiff::tz::TimeZone;

use crate::app::{App, Launch, Opener, Setup};

/// Opens the window on `launch` and runs until it is closed.
pub fn run(launch: Launch, open: Opener<'_>, time_zone: TimeZone) -> eframe::Result {
    let screen = match launch {
        Launch::Ready(app) => Screen::Main(Box::new(Window::new(*app, time_zone))),
        Launch::Setup(setup) => Screen::Setup {
            setup,
            open,
            time_zone,
        },
    };
    run_screen(screen)
}

/// Opens a window that shows why the app could not start.
pub fn run_error(message: String) -> eframe::Result {
    run_screen(Screen::Error(message))
}

fn run_screen(screen: Screen<'_>) -> eframe::Result {
    eframe::run_native(
        "tune_journal",
        options(),
        Box::new(|creation| {
            setup(&creation.egui_ctx);
            Ok(Box::new(Shell { screen }))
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

/// What the window shows: the settings form before the app can start, the app, or why it cannot.
enum Screen<'a> {
    Setup {
        setup: Box<Setup>,
        /// Starts the app when the form saves.
        open: Opener<'a>,
        time_zone: TimeZone,
    },
    Main(Box<Window>),
    Error(String),
}

struct Shell<'a> {
    screen: Screen<'a>,
}

impl Shell<'_> {
    /// One frame of whichever screen is up; Save on the setup form moves on to the app.
    fn show(&mut self, ui: &mut egui::Ui) {
        match &mut self.screen {
            Screen::Main(window) => window.ui(ui),
            Screen::Error(message) => error_screen(ui, message),
            Screen::Setup {
                setup,
                open,
                time_zone,
            } => {
                if let Some(app) = settings::setup_screen(ui, setup, open) {
                    self.screen = Screen::Main(Box::new(Window::new(app, time_zone.clone())));
                    ui.ctx().request_repaint();
                }
            }
        }
    }

    /// The app, once it runs.
    fn app_mut(&mut self) -> Option<&mut App> {
        match &mut self.screen {
            Screen::Main(window) => Some(&mut window.app),
            Screen::Setup { .. } | Screen::Error(_) => None,
        }
    }
}

impl eframe::App for Shell<'_> {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }

    /// Last chance to save if the app ends without a close request the frame loop saw; a running
    /// timer is paused here so no time is lost. Before the app runs there is nothing to save.
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some(app) = self.app_mut() {
            app.quit();
        }
    }
}

#[derive(Debug)]
struct Window {
    app: App,
    time_zone: TimeZone,
    was_focused: bool,
}

impl Window {
    fn new(app: App, time_zone: TimeZone) -> Self {
        Self {
            app,
            time_zone,
            was_focused: true,
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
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

        main_frame(ui, &mut self.app, &self.time_zone);
    }
}

/// The main window's content for one frame: shortcut keys first, then the list for the state they
/// leave.
fn main_frame(ui: &mut egui::Ui, app: &mut App, time_zone: &TimeZone) {
    // A key moved the selection, or a label's → chose a project: either way, scroll to it.
    let moved = shortcuts::handle(ui, app) | app.take_scroll_to_selection();
    let view = app.view(time_zone);
    list::show(ui, app, &view, moved);
}

/// When the next frame must run even without input, since egui only redraws on input.
///
/// - While a bounce plays, the slider and the clock move: about 30 redraws a second.
/// - While the timer runs, its clock ticks every second (and the heartbeat is saved).
/// - While the note is unsaved, to save it once typing has paused; while durations are being read,
///   to show them as they come.
/// - Otherwise, to check on Live (it starts, quits and loads sets while this window sits idle).
fn wake_after(app: &App) -> std::time::Duration {
    if app.is_playing() {
        std::time::Duration::from_millis(33)
    } else if app.timer_running() || app.note_unsaved() || app.durations_pending() {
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
/// - Closing saves the note and labels; it is cancelled while either still holds unsaved changes,
///   and shows why.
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
        app.save_labels();
        if !app.can_quit() {
            app.show_why_quit_waits();
            return true;
        }
    }
    false
}

/// Why the app cannot start (the journal, the lock, the arguments).
fn error_screen(ui: &mut egui::Ui, message: &str) {
    egui::CentralPanel::default_margins().show(ui, |ui| {
        ui.heading(RichText::new("tune_journal cannot start").color(palette::ERROR));
        ui.add_space(8.0);
        ScrollArea::vertical().show(ui, |ui| {
            ui.label(message);
        });
        ui.add_space(8.0);
        ui.label(
            RichText::new("Fix the problem above and start the app again.")
                .color(palette::TEXT_DIM),
        );
    });
}

#[cfg(test)]
mod tests;
