use std::path::Path;

use super::*;
use crate::app::Adapters;
use crate::testing::{FakeConfigStore, FakeScanner, FakeStore, adapters, layout};

const DEFAULT_VAULT: &str = "/Users/me/Music/Ableton/Projects";

/// A first run with nothing on disk: no config, no folders.
fn empty() -> FakeConfigStore {
    FakeConfigStore::default()
}

fn defaults_present(store: &FakeConfigStore) {
    store.folders.borrow_mut().extend(
        ["__raw_ideas", "__in_progress", "__done", "__released"]
            .map(|name| Path::new(DEFAULT_VAULT).join(name)),
    );
}

#[test]
fn first_run_offers_the_defaults_but_no_cancel() {
    let store = empty();
    let view = SettingsForm::first_run(&store).view(&store);
    assert_eq!(view.title, "Set up tune_journal");
    assert_eq!(view.vault, "~/Music/Ableton/Projects");
    assert_eq!(view.patterns.lines().count(), 3);
    assert!(!view.can_cancel);
    assert_eq!(view.problem, None);
}

#[test]
fn missing_folders_block_save_until_they_are_created() {
    let store = empty();
    let mut form = SettingsForm::first_run(&store);
    let view = form.view(&store);
    assert_eq!(
        view.missing,
        [
            "~/Music/Ableton/Projects/__raw_ideas",
            "~/Music/Ableton/Projects/__in_progress",
            "~/Music/Ableton/Projects/__done",
            "~/Music/Ableton/Projects/__released"
        ]
    );
    assert!(!view.can_save);
    assert_eq!(form.save(&store), None, "saved with folders missing");
    assert_eq!(store.saves.get(), 0);

    form.create_missing(&store);
    let view = form.view(&store);
    assert_eq!(view.missing, Vec::<String>::new());
    assert!(view.can_save);
    let config = form.save(&store).unwrap();
    assert_eq!(config.layout.root(), Path::new(DEFAULT_VAULT));
    assert_eq!(store.file.borrow().as_ref(), Some(&ConfigFile::default()));
}

#[test]
fn a_folder_removed_after_the_check_is_caught_at_save() {
    let store = empty();
    defaults_present(&store);
    let mut form = SettingsForm::first_run(&store);
    assert!(form.view(&store).can_save);
    store.folders.borrow_mut().clear();
    assert_eq!(form.save(&store), None);
    assert_eq!(form.view(&store).missing.len(), 4);
}

#[test]
fn each_problem_is_shown_under_its_field() {
    let store = empty();
    let cases = [
        (
            SettingsField::Vault,
            "Music",
            Some(SettingsField::Vault),
            "vault \"Music\" is not a full path",
        ),
        (
            SettingsField::Folders(Category::Done),
            " \n ",
            Some(SettingsField::Folders(Category::Done)),
            "category \"done\" lists no folder",
        ),
        (
            SettingsField::Folders(Category::Released),
            "__released\n__done",
            Some(SettingsField::Folders(Category::Released)),
            "folder \"__done\" is listed more than once",
        ),
        (
            SettingsField::Folders(Category::InProgress),
            "a/b",
            Some(SettingsField::Folders(Category::InProgress)),
            "\"a/b\" is not a folder name directly under the vault root",
        ),
        (
            SettingsField::Patterns,
            "{name}.mp3",
            Some(SettingsField::Patterns),
            "bounce pattern \"{name}.mp3\": needs {version}",
        ),
    ];
    for (field, text, shown_under, message) in cases {
        let mut form = SettingsForm::first_run(&store);
        form.edit_field(field, text.to_owned(), &store);
        let view = form.view(&store);
        let (under, shown) = view.error.unwrap();
        assert_eq!(under, shown_under, "{text}");
        assert!(shown.contains(message), "{shown} should say {message}");
        assert!(!view.can_save, "{text}");
        assert_eq!(view.missing, Vec::<String>::new(), "{text}");
    }
}

#[test]
fn lines_are_trimmed_and_blank_ones_dropped() {
    let store = empty();
    store.folders.borrow_mut().extend(
        ["__raw_ideas", "wip", "ideas", "__done", "__released"]
            .map(|name| Path::new("/v").join(name)),
    );
    let mut form = SettingsForm::first_run(&store);
    form.edit_field(SettingsField::Vault, " /v ".to_owned(), &store);
    form.edit_field(
        SettingsField::Folders(Category::InProgress),
        "  wip \n\n ideas\n".to_owned(),
        &store,
    );
    form.edit_field(
        SettingsField::Patterns,
        "\n{name} v{version}.wav \n".to_owned(),
        &store,
    );
    form.save(&store).unwrap();
    let saved = store.file.borrow().clone().unwrap();
    assert_eq!(saved.vault_root, "/v");
    assert_eq!(saved.categories.in_progress, ["wip", "ideas"]);
    assert_eq!(saved.bounce_patterns, ["{name} v{version}.wav"]);
}

#[test]
fn a_chosen_path_under_home_is_written_with_a_tilde() {
    let store = empty();
    let mut form = SettingsForm::first_run(&store);
    form.choose(
        SettingsField::Vault,
        Path::new("/Users/me/Projects"),
        &store,
    );
    assert_eq!(form.view(&store).vault, "~/Projects");
    assert_eq!(
        form.chosen_path(SettingsField::Vault, &store),
        Some("/Users/me/Projects".into())
    );
    form.choose(SettingsField::Vault, Path::new("/Volumes/Music"), &store);
    assert_eq!(form.view(&store).vault, "/Volumes/Music");
    form.edit_field(SettingsField::Vault, " ".to_owned(), &store);
    assert_eq!(
        form.chosen_path(SettingsField::Vault, &store),
        None,
        "blank"
    );
}

#[test]
fn failures_on_disk_are_shown_and_the_form_stays() {
    let store = empty();
    let mut form = SettingsForm::first_run(&store);
    store.fail_next.set(true);
    form.create_missing(&store);
    let view = form.view(&store);
    assert_eq!(
        view.disk_error.as_deref(),
        Some("cannot use folder /Users/me/Music/Ableton/Projects/__raw_ideas: disk full")
    );
    assert_eq!(view.missing.len(), 4);

    form.create_missing(&store);
    store.fail_next.set(true);
    assert_eq!(form.save(&store), None);
    assert_eq!(
        form.view(&store).disk_error.as_deref(),
        Some("cannot save config /app/config.json: disk full")
    );
    assert_eq!(
        form.save(&store)
            .map(|config| config.layout.root().to_owned()),
        Some(DEFAULT_VAULT.into())
    );
}

#[test]
fn launch_opens_the_app_only_with_a_usable_config() {
    fn launch(store: FakeConfigStore) -> (Launch, bool) {
        let mut opened = false;
        let launch = Launch::from_config(Box::new(store), |config| {
            opened = true;
            Ok::<_, ()>(start_app(config))
        })
        .unwrap();
        (launch, opened)
    }
    fn setup_view(launch: Launch) -> SettingsView {
        let Launch::Setup(setup) = launch else {
            panic!("the app opened");
        };
        setup.form.view(&*setup.store)
    }

    let (ready, opened) = launch(FakeConfigStore::over_vault());
    assert!(matches!(ready, Launch::Ready(_)) && opened);

    let (first_run, opened) = launch(empty());
    assert!(!opened);
    assert_eq!(setup_view(first_run).title, "Set up tune_journal");

    let gone = FakeConfigStore::over_vault();
    gone.folders.borrow_mut().clear();
    let (fix, opened) = launch(gone);
    assert!(!opened);
    let view = setup_view(fix);
    assert_eq!(view.title, "Fix the settings");
    assert_eq!(
        view.problem.as_deref(),
        Some("config /app/config.json: stage folder /vault/__raw_ideas does not exist")
    );
    assert_eq!(view.vault, "/vault", "the form keeps what was read");
}

/// A config from before Raw ideas, with `__raw_ideas` under In progress (as the first ones were).
fn before_raw_ideas() -> FakeConfigStore {
    let store = FakeConfigStore::over_vault();
    let mut guard = store.file.borrow_mut();
    let file = guard.as_mut().unwrap();
    file.categories.raw_ideas.clear();
    file.categories.in_progress.push("__raw_ideas".to_owned());
    drop(guard);
    store
}

#[test]
fn a_config_from_before_raw_ideas_opens_the_form_with_its_folder_moved() {
    let store = before_raw_ideas();
    let launch = Launch::from_config(Box::new(store.clone()), |config| {
        Ok::<_, ()>(start_app(config))
    })
    .unwrap();
    let Launch::Setup(mut setup) = launch else {
        panic!("the app opened with no Raw ideas folder");
    };
    let view = setup.form.view(&*setup.store);
    assert_eq!(view.title, "Fix the settings");
    assert!(
        view.problem
            .as_deref()
            .unwrap()
            .starts_with("Raw ideas lists no folder"),
        "{:?}",
        view.problem
    );
    let folders = |category| {
        view.folders
            .iter()
            .find(|(listed, ..)| *listed == category)
            .map(|(.., text)| text.clone())
    };
    assert_eq!(folders(Category::RawIdeas).as_deref(), Some("__raw_ideas"));
    assert_eq!(
        folders(Category::InProgress).as_deref(),
        Some("__in_progress")
    );
    assert_eq!(store.saves.get(), 0, "nothing written before Save");

    let config = setup.form.save(&*setup.store).unwrap();
    assert_eq!(
        config.layout.move_target(Category::RawIdeas),
        Some("/vault/__raw_ideas".into())
    );
    let saved = store.file.borrow().clone().unwrap();
    assert_eq!(saved.categories.raw_ideas, ["__raw_ideas"]);
    assert_eq!(saved.categories.in_progress, ["__in_progress"]);
}

#[test]
fn settings_opened_on_a_config_from_before_raw_ideas_suggest_its_folder() {
    let store = before_raw_ideas();
    let mut app = app_with(&store);
    app.open_settings();
    let (form, config_store) = app.settings().unwrap();
    let view = form.view(config_store);
    assert!(view.can_save, "{:?}", view.error);
    assert!(view.problem.unwrap().contains("taken from In progress"));
}

/// The form a launch on `store` opens.
fn launch_form(store: &FakeConfigStore) -> SettingsView {
    let launch = Launch::from_config(Box::new(store.clone()), |config| {
        Ok::<_, ()>(start_app(config))
    })
    .unwrap();
    let Launch::Setup(setup) = launch else {
        panic!("the app opened");
    };
    setup.form.view(&*setup.store)
}

#[test]
fn a_problem_left_after_the_raw_ideas_suggestion_is_shown_under_its_field() {
    let store = before_raw_ideas();
    store
        .file
        .borrow_mut()
        .as_mut()
        .unwrap()
        .categories
        .in_progress = vec!["__raw_ideas".into()];
    let view = launch_form(&store);
    assert_eq!(
        view.error,
        Some((
            Some(SettingsField::Folders(Category::InProgress)),
            "category \"in_progress\" lists no folder".to_owned()
        ))
    );
    assert!(!view.can_save);
}

#[test]
fn a_raw_ideas_folder_missing_on_disk_is_offered_for_creation() {
    let store = before_raw_ideas();
    store
        .folders
        .borrow_mut()
        .remove(Path::new("/vault/__raw_ideas"));
    let launch =
        Launch::from_config(Box::new(store), |config| Ok::<_, ()>(start_app(config))).unwrap();
    let Launch::Setup(mut setup) = launch else {
        panic!("the app opened");
    };
    let view = setup.form.view(&*setup.store);
    assert_eq!(view.missing, ["/vault/__raw_ideas"]);
    assert!(!view.can_save);
    setup.form.create_missing(&*setup.store);
    assert!(setup.form.view(&*setup.store).can_save);
}

fn start_app(config: Config) -> App {
    App::start(
        config.layout,
        adapters(FakeScanner::default(), FakeStore::default()),
    )
    .unwrap()
}

fn app_with(store: &FakeConfigStore) -> App {
    App::start(
        layout(),
        Adapters {
            config: Box::new(store.clone()),
            ..adapters(FakeScanner::default(), FakeStore::default())
        },
    )
    .unwrap()
}

fn edit(app: &mut App, field: SettingsField, text: &str) {
    let (form, store) = app.settings().unwrap();
    form.edit_field(field, text.to_owned(), store);
}

#[test]
fn saved_settings_apply_at_once() {
    let store = FakeConfigStore::over_vault();
    store.folders.borrow_mut().insert("/vault/__ideas".into());
    let mut app = app_with(&store);
    app.open_settings();
    let (form, config_store) = app.settings().unwrap();
    let view = form.view(config_store);
    assert_eq!((view.title, view.can_cancel), ("Settings", true));

    edit(
        &mut app,
        SettingsField::Folders(Category::InProgress),
        "__in_progress\n__ideas",
    );
    app.save_settings();
    assert!(app.settings().is_none(), "the form closes");
    assert_eq!(
        app.layout.stage_paths().count(),
        5,
        "the app scans the new folder"
    );
    let saved = store.file.borrow().clone().unwrap();
    assert_eq!(saved.categories.in_progress, ["__in_progress", "__ideas"]);
}

#[test]
fn an_invalid_form_does_not_save_or_close() {
    let store = FakeConfigStore::over_vault();
    let mut app = app_with(&store);
    app.open_settings();
    edit(&mut app, SettingsField::Vault, "relative");
    app.save_settings();
    let (form, config_store) = app.settings().expect("still open");
    assert_eq!(form.view(config_store).vault, "relative", "with the edit");
    assert_eq!(
        (store.saves.get(), app.layout.root()),
        (0, Path::new("/vault"))
    );
}

#[test]
fn cancel_keeps_the_config() {
    let store = FakeConfigStore::over_vault();
    let mut app = app_with(&store);
    app.open_settings();
    edit(&mut app, SettingsField::Vault, "/elsewhere");
    app.cancel_settings();
    assert!(app.settings().is_none());
    assert_eq!(
        (store.saves.get(), app.layout.root()),
        (0, Path::new("/vault"))
    );
    app.open_settings();
    let (form, config_store) = app.settings().unwrap();
    assert_eq!(form.view(config_store).vault, "/vault", "edits are dropped");
}

#[test]
fn settings_opened_on_a_config_broken_by_hand_say_why() {
    let store = FakeConfigStore::over_vault();
    let mut app = app_with(&store);
    store
        .file
        .borrow_mut()
        .as_mut()
        .unwrap()
        .categories
        .done
        .clear();
    app.open_settings();
    let (form, config_store) = app.settings().unwrap();
    let view = form.view(config_store);
    assert_eq!(
        view.problem.as_deref(),
        Some("config /app/config.json: category \"done\" lists no folder")
    );
    assert!(view.can_cancel);
}
