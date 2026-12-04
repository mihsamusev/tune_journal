//! The settings form (design 4.1): a screen of its own before the app can start, and a dialog over
//! the list afterwards. Drawing only; [`SettingsForm`] checks and saves.

use eframe::egui::{self, Frame, Margin, RichText, ScrollArea, TextEdit};

use super::palette;
use crate::app::{App, Opener, SettingsField, SettingsForm, SettingsView, Setup};
use crate::store::config_file::ConfigStore;

const FORM_WIDTH: f32 = 600.0;

/// What a click on the form's buttons asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Save,
    Cancel,
}

/// The form filling the window, before the app runs. Returns the app once Save has started it.
pub fn setup_screen(ui: &mut egui::Ui, setup: &mut Setup, open: &mut Opener<'_>) -> Option<App> {
    let mut saved = None;
    egui::CentralPanel::default_margins()
        .frame(
            Frame::new()
                .fill(palette::WINDOW)
                .inner_margin(Margin::same(24)),
        )
        .show(ui, |ui| {
            ui.set_max_width(FORM_WIDTH);
            let fields_height = ui.available_height() - 220.0;
            if form(ui, &mut setup.form, &*setup.store, fields_height) == Some(Action::Save) {
                saved = setup.save(open);
            }
            ui.add_space(8.0);
            ui.label(
                RichText::new("Nothing is written until you save. Closing the window quits.")
                    .color(palette::TEXT_DIM),
            );
        });
    saved
}

/// The form as a dialog over the list, while it is open.
pub fn dialog(ui: &mut egui::Ui, app: &mut App) {
    let fields_height = ui.ctx().content_rect().height() - 300.0;
    let Some((settings, store)) = app.settings() else {
        return;
    };
    let action = egui::Modal::new(egui::Id::unique("settings"))
        .show(ui.ctx(), |ui| {
            ui.set_width(FORM_WIDTH);
            form(ui, settings, store, fields_height)
        })
        .inner;
    match action {
        Some(Action::Save) => app.save_settings(),
        Some(Action::Cancel) => app.cancel_settings(),
        None => {}
    }
}

/// The heading, the fields scrolling within `fields_height`, then what blocks Save and the
/// buttons, always in view.
fn form(
    ui: &mut egui::Ui,
    form: &mut SettingsForm,
    store: &dyn ConfigStore,
    fields_height: f32,
) -> Option<Action> {
    let view = form.view(store);
    ui.heading(view.title);
    if let Some(problem) = &view.problem {
        ui.label(RichText::new(problem).color(palette::ERROR));
    }
    ui.add_space(12.0);
    ScrollArea::vertical()
        .max_height(fields_height.max(120.0))
        .auto_shrink([false, true])
        .show(ui, |ui| fields(ui, form, store, &view));

    if !view.missing.is_empty() {
        ui.add_space(12.0);
        ui.label(RichText::new("These stage folders do not exist yet:").color(palette::ERROR));
        for folder in &view.missing {
            ui.monospace(folder);
        }
        if ui.button("Create missing folders").clicked() {
            form.create_missing(store);
        }
    }
    if let Some((None, message)) = &view.error {
        ui.label(RichText::new(message).color(palette::ERROR));
    }
    if let Some(message) = &view.disk_error {
        ui.label(RichText::new(message).color(palette::ERROR));
    }

    ui.add_space(12.0);
    let mut action = None;
    ui.horizontal(|ui| {
        if ui
            .add_enabled(view.can_save, egui::Button::new("Save"))
            .clicked()
        {
            action = Some(Action::Save);
        }
        if view.can_cancel && ui.button("Cancel").clicked() {
            action = Some(Action::Cancel);
        }
    });
    action
}

fn fields(
    ui: &mut egui::Ui,
    form: &mut SettingsForm,
    store: &dyn ConfigStore,
    view: &SettingsView,
) {
    section(ui, "Vault");
    path_field(ui, form, store, view, SettingsField::Vault, Pick::Folder);
    hint(ui, "The folder that holds the stage folders below.");
    ui.add_space(12.0);

    section(ui, "Stage folders");
    hint(
        ui,
        "Folder names inside the vault, one per line. Projects moved to a category go to its first.",
    );
    egui::Grid::new("stage folders")
        .num_columns(2)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            for (category, label, text) in &view.folders {
                let label = ui.label(*label);
                let field = SettingsField::Folders(*category);
                ui.vertical(|ui| {
                    text_field(ui, form, store, field, text, label.id, true);
                    field_error(ui, view, field);
                });
                ui.end_row();
            }
        });
    ui.add_space(12.0);

    section(ui, "Bounce patterns");
    hint(
        ui,
        "Bounce file names, one per line, most preferred first: {name} is the project, {version} its number.",
    );
    let label = ui.label("Patterns");
    text_field(
        ui,
        form,
        store,
        SettingsField::Patterns,
        &view.patterns,
        label.id,
        true,
    );
    field_error(ui, view, SettingsField::Patterns);

    if view.legacy_store.is_some() {
        ui.add_space(12.0);
        section(ui, "Import from ableton-timer");
        path_field(
            ui,
            form,
            store,
            view,
            SettingsField::LegacyStore,
            Pick::File,
        );
        hint(
            ui,
            "Optional: its store.json. Its times are imported once, when there is no journal yet.",
        );
    }
}

fn section(ui: &mut egui::Ui, title: &str) {
    ui.label(RichText::new(title).strong());
}

fn hint(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).color(palette::TEXT_DIM));
}

/// Shown under `field` when the form's problem is about it.
fn field_error(ui: &mut egui::Ui, view: &SettingsView, field: SettingsField) {
    if let Some((Some(about), message)) = &view.error
        && *about == field
    {
        ui.label(RichText::new(message).color(palette::ERROR));
    }
}

/// What the Choose… button picks.
#[derive(Debug, Clone, Copy)]
enum Pick {
    Folder,
    File,
}

/// A one-line path, a Choose… button for the system dialog, and its problem under it.
fn path_field(
    ui: &mut egui::Ui,
    form: &mut SettingsForm,
    store: &dyn ConfigStore,
    view: &SettingsView,
    field: SettingsField,
    pick: Pick,
) {
    let (name, text) = match field {
        SettingsField::Vault => ("Vault folder", view.vault.as_str()),
        SettingsField::LegacyStore => (
            "ableton-timer store",
            view.legacy_store.as_deref().unwrap_or_default(),
        ),
        SettingsField::Folders(_) | SettingsField::Patterns => return,
    };
    ui.horizontal(|ui| {
        let label = ui.label(name);
        text_field(ui, form, store, field, text, label.id, false);
        if ui.button("Choose…").clicked() {
            choose(form, store, field, pick);
        }
    });
    field_error(ui, view, field);
}

fn text_field(
    ui: &mut egui::Ui,
    form: &mut SettingsForm,
    store: &dyn ConfigStore,
    field: SettingsField,
    text: &str,
    label: egui::Id,
    multiline: bool,
) {
    let mut text = text.to_owned();
    let edit = if multiline {
        TextEdit::multiline(&mut text).desired_rows(2)
    } else {
        TextEdit::singleline(&mut text)
    };
    let response = ui.add(edit.desired_width(420.0));
    if response.labelled_by(label).changed() {
        form.edit_field(field, text, store);
    }
}

/// Opens the macOS dialog where the field points (or its folder, for a file), and fills the field
/// with what is chosen. Blocks the frame while the dialog is open, as a sheet would.
fn choose(form: &mut SettingsForm, store: &dyn ConfigStore, field: SettingsField, pick: Pick) {
    let mut dialog = rfd::FileDialog::new();
    if let Some(path) = form.chosen_path(field, store) {
        let folder = match pick {
            Pick::Folder => Some(path.as_path()),
            Pick::File => path.parent(),
        };
        if let Some(folder) = folder {
            dialog = dialog.set_directory(folder);
        }
    }
    let chosen = match pick {
        Pick::Folder => dialog.pick_folder(),
        Pick::File => dialog.add_filter("JSON", &["json"]).pick_file(),
    };
    if let Some(path) = chosen {
        form.choose(field, &path, store);
    }
}
