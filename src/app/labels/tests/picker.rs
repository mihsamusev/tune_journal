//! The detail pane's Label drop-down and its → to the label.

use super::*;
use crate::app::PickerState;

fn picker(app: &App) -> crate::app::LabelPickerView {
    view(app).detail.unwrap().label
}

#[test]
fn the_drop_down_offers_none_and_every_label_a_to_z() {
    let Fixture { mut app, .. } = fixture();
    app.select("/vault/__in_progress/a Project".into());
    let shown = picker(&app);
    let options: Vec<_> = shown
        .options
        .iter()
        .map(|(_, name)| name.as_str())
        .collect();
    assert_eq!(
        (shown.chosen_name.as_str(), options, shown.state),
        (
            "Winter EP",
            vec!["Autumn", "Winter EP"],
            PickerState::Enabled
        )
    );
}

#[test]
fn choosing_a_label_puts_the_project_at_the_end_of_its_tracklist() {
    let Fixture {
        mut app,
        store,
        winter,
    } = fixture();
    app.select("/vault/__done/c Project".into());
    app.assign_selected_label(Some(winter));
    assert_eq!(picker(&app).chosen_name, "Winter EP");
    assert_eq!(
        store.saved.borrow().get(winter).unwrap().tracks(),
        [id(1), id(2), id(3)]
    );
}

#[test]
fn choosing_none_takes_the_project_off_its_label() {
    let Fixture { mut app, .. } = fixture();
    app.select("/vault/__in_progress/a Project".into());
    app.assign_selected_label(None);
    assert_eq!(picker(&app).chosen_name, "None");
    assert_eq!(project_labels(&app)[0], ("a".to_owned(), "—".to_owned()));
}

#[test]
fn without_labels_the_drop_down_says_where_they_are_made() {
    let scanner = FakeScanner::default();
    scanner
        .0
        .borrow_mut()
        .push(found(1, "a Project", Category::InProgress, 0));
    let mut app = App::start(layout(), adapters(scanner, FakeStore::default())).unwrap();
    app.select("/vault/__in_progress/a Project".into());
    let shown = picker(&app);
    assert_eq!(
        (shown.options.len(), shown.state.hint()),
        (0, Some("Labels are made in Labels mode."))
    );
}

/// Project 1 in two folders, a and its copy, with the copy selected; labels from `store`.
fn copied_project_selected(store: &FakeLabelStore) -> App {
    let scanner = FakeScanner::default();
    scanner.0.borrow_mut().extend([
        found(1, "a Project", Category::InProgress, 0),
        found(1, "a copy Project", Category::InProgress, 0),
    ]);
    let mut app = App::start(
        layout(),
        Adapters {
            labels: Box::new(store.clone()),
            ..adapters(scanner, FakeStore::default())
        },
    )
    .unwrap();
    app.select("/vault/__in_progress/a copy Project".into());
    app
}

#[test]
fn a_copied_projects_drop_down_is_disabled_and_says_why() {
    // No labels either: the copy's reason is the one that counts.
    let app = copied_project_selected(&FakeLabelStore::default());
    assert_eq!(
        picker(&app).state,
        PickerState::Refused("It is a copied project: delete one copy's .tune_journal-id first.")
    );
}

#[test]
fn a_copied_project_is_not_given_a_label() {
    let store = FakeLabelStore::default();
    let ep = store.saved.borrow_mut().create("EP").unwrap();
    let mut app = copied_project_selected(&store);
    app.assign_selected_label(Some(ep));
    assert_eq!(store.saves.get(), 0);
}

#[test]
fn show_label_opens_the_projects_label_in_labels_mode() {
    let Fixture {
        mut app, winter, ..
    } = fixture();
    app.show_mode(Mode::Labels);
    app.set_filter_text("autumn".to_owned());
    app.show_mode(Mode::Projects);
    app.select("/vault/__in_progress/b Project".into());
    app.show_label();
    let shown = labels_view(&app);
    assert_eq!(shown.detail.unwrap().name, "Winter EP");
    assert!(
        shown
            .rows
            .iter()
            .any(|row| row.id == winter && row.selected)
    );
    assert!(app.take_scroll_to_selection());
}
