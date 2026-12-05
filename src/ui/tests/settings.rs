//! The settings form: a dialog over the list from the Settings button, and the screen before the
//! app starts (design 4.1).

use eframe::egui::{self, accesskit::Role};
use egui_kittest::kittest::NodeT;

use super::*;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use crate::app::{Opener, SettingsForm, Setup};
use crate::store::config::Config;
use crate::testing::FakeConfigStore;
use crate::ui::{Screen, Shell};

/// The sample vault, its config in `store`.
pub(super) fn app_with_config(store: &FakeConfigStore) -> App {
    start(Adapters {
        config: Box::new(store.clone()),
        ..adapters(sample_scanner(), FakeStore::default())
    })
}

fn window_with_settings_open(store: &FakeConfigStore) -> Harness<'static, App> {
    let mut harness = harness(Harness::builder(), app_with_config(store));
    harness.get_by_label("Settings").click();
    harness.run();
    harness
}

/// Puts the cursor in `field` (a `role` text input) and types `text` at the end of its line.
fn type_into<State>(harness: &mut Harness<'_, State>, role: Role, field: &str, text: &str) {
    harness.get_by_role_and_label(role, field).focus();
    harness.run();
    harness.key_press(egui::Key::End);
    harness.get_by_role_and_label(role, field).type_text(text);
    harness.run();
}

fn save_enabled<State>(harness: &Harness<'_, State>) -> bool {
    !harness
        .get_by_role_and_label(Role::Button, "Save")
        .accesskit_node()
        .is_disabled()
}

#[test]
fn the_settings_button_opens_the_form_and_cancel_closes_it() {
    let store = FakeConfigStore::over_vault();
    let mut harness = window_with_settings_open(&store);
    harness.get_by_label("Vault folder");
    assert!(save_enabled(&harness));
    harness.get_by_label("Cancel").click();
    harness.run();
    assert!(harness.query_by_label("Vault folder").is_none());
    assert_eq!(store.saves.get(), 0);
}

#[test]
fn a_new_vault_needs_its_folders_created_then_saves_and_rescans() {
    let store = FakeConfigStore::over_vault();
    let mut harness = window_with_settings_open(&store);
    type_into(&mut harness, Role::TextInput, "Vault folder", "2");
    harness.get_by_label("These stage folders do not exist yet:");
    harness.get_by_label("/vault2/__done");
    assert!(!save_enabled(&harness));

    harness.get_by_label("Create missing folders").click();
    harness.run();
    assert!(save_enabled(&harness));
    harness.get_by_label("Save").click();
    harness.run();
    assert!(harness.query_by_label("Vault folder").is_none(), "closed");
    let saved = store.file.borrow().clone().unwrap();
    assert_eq!(saved.vault_root, "/vault2");
}

#[test]
fn a_problem_shows_under_its_field_and_save_is_disabled() {
    let store = FakeConfigStore::over_vault();
    let mut harness = window_with_settings_open(&store);
    type_into(
        &mut harness,
        Role::MultilineTextInput,
        "Patterns",
        "\n{name}.wav",
    );
    harness.get_by_label("bounce pattern \"{name}.wav\": needs {version}");
    assert!(!save_enabled(&harness));
}

/// The window on the setup screen around `form`; `open` starts the app when it saves.
pub(super) fn setup_harness(
    builder: HarnessBuilder<Shell<'static>>,
    store: &FakeConfigStore,
    form: SettingsForm,
    open: Opener<'static>,
) -> Harness<'static, Shell<'static>> {
    let shell = Shell {
        screen: Screen::Setup {
            setup: Box::new(Setup {
                form,
                store: Box::new(store.clone()),
            }),
            open,
            time_zone: TimeZone::UTC,
        },
    };
    let mut harness = builder
        .with_size([1100.0, 700.0])
        .with_context_setup(setup)
        .build_ui_state(|ui, shell: &mut Shell<'static>| shell.show(ui), shell);
    harness.run();
    harness
}

/// Starts the sample vault, failing the first `failures` times with a journal error; records
/// each vault it was asked to open.
pub(super) fn opener(failures: usize, opened: &Rc<RefCell<Vec<PathBuf>>>) -> Opener<'static> {
    let opened = Rc::clone(opened);
    let mut failures = failures;
    Box::new(move |config: Config| {
        opened.borrow_mut().push(config.layout.root().to_owned());
        if failures > 0 {
            failures -= 1;
            return Err("cannot read journal /x/journal.json: invalid JSON".to_owned());
        }
        Ok(app_over(sample_scanner()))
    })
}

fn first_run_window(
    failures: usize,
) -> (
    Harness<'static, Shell<'static>>,
    FakeConfigStore,
    Rc<RefCell<Vec<PathBuf>>>,
) {
    let store = FakeConfigStore::default();
    let opened = Rc::default();
    let form = SettingsForm::first_run(&store);
    let harness = setup_harness(Harness::builder(), &store, form, opener(failures, &opened));
    (harness, store, opened)
}

fn create_folders_and_save(harness: &mut Harness<'_, Shell<'static>>) {
    harness.get_by_label("Create missing folders").click();
    harness.run();
    harness.get_by_label("Save").click();
    harness.run();
}

#[test]
fn first_run_creates_the_folders_saves_and_starts_the_app() {
    let (mut harness, store, opened) = first_run_window(0);
    harness.get_by_label("Set up tune_journal");
    harness.get_by_label(&format!("tune_journal {}", env!("CARGO_PKG_VERSION")));
    assert!(
        harness.query_by_label("Cancel").is_none(),
        "nothing to go back to"
    );
    assert!(!save_enabled(&harness));
    assert_eq!(
        harness.state_mut().app_mut().map(|app| app.timer_running()),
        None
    );

    create_folders_and_save(&mut harness);
    assert_eq!(
        *opened.borrow(),
        [PathBuf::from("/Users/me/Music/Ableton/Projects")]
    );
    assert_eq!(store.saves.get(), 1);
    harness.get_by_label("orc clouds");
    assert_eq!(
        harness.state_mut().app_mut().map(|app| app.timer_running()),
        Some(false),
        "the app runs, so quitting would save it"
    );
}

/// Regression: the config was written before the app started, so an app that could not start
/// (then, a bad import path) made every later start skip the form and fail.
#[test]
fn an_app_that_cannot_start_writes_nothing_and_keeps_the_form() {
    let (mut harness, store, opened) = first_run_window(1);
    create_folders_and_save(&mut harness);
    harness.get_by_label("cannot read journal /x/journal.json: invalid JSON");
    harness.get_by_label("Set up tune_journal");
    assert_eq!(store.saves.get(), 0, "nothing written");

    harness.get_by_label("Save").click();
    harness.run();
    assert_eq!(opened.borrow().len(), 2, "tried again");
    assert_eq!(store.saves.get(), 1);
    harness.get_by_label("orc clouds");
}
