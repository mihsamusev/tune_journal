//! UI tests (layer 2): drive the real egui window headlessly through accessibility labels, then check
//! the controller's state. They test the wiring (which click reaches which controller call); the
//! resulting order and filtering are tested in `domain::listing` and `app`. No renderer: they run
//! everywhere, CI included.

use std::path::Path;

use egui_kittest::kittest::Queryable;
use egui_kittest::{Harness, HarnessBuilder};
use jiff::tz::TimeZone;

use super::{main_frame, setup, wake_after, window_events};
use crate::app::{Adapters, App, TimerView};
use crate::domain::category::Category;
use crate::domain::ids::Seconds;
use crate::domain::journal::{Journal, ProjectRecord};
use crate::domain::listing::{SortColumn, SortDirection};
use crate::testing::{
    FakeDurationReader, FakeLabelStore, FakeLauncher, FakeNotes, FakeScanner, FakeStore, adapters,
    found, id, layout, with_files,
};
use crate::vault::ProjectScanner;

const DEC_3_2025_14_02: i64 = 1_764_770_520;
const DAY: i64 = 86_400;

/// A journal with time from before intervals were kept, per project number.
fn earlier(seconds: &[(u128, u64)]) -> Journal {
    Journal::from_records(seconds.iter().map(|(n, seconds)| {
        let record = ProjectRecord::new("/old".into(), Seconds::new(*seconds));
        (id(*n), record)
    }))
}

/// A small vault: two projects in progress, one released.
fn sample_scanner() -> FakeScanner {
    let scanner = FakeScanner::default();
    scanner.0.borrow_mut().extend([
        with_files(
            found(
                1,
                "orc clouds Project",
                Category::InProgress,
                DEC_3_2025_14_02,
            ),
            &[(
                "orc clouds before drop rework.als",
                DEC_3_2025_14_02 - 5 * DAY,
            )],
            &[
                "mixanite - orc clouds (wip v3).mp3",
                "mixanite - orc clouds (wip v4).mp3",
                "mixanite - orc clouds v5.mp3",
            ],
        ),
        found(
            2,
            "last 2 neurons Project",
            Category::InProgress,
            DEC_3_2025_14_02 - 9 * DAY,
        ),
        with_files(
            found(
                3,
                "summoner",
                Category::Released,
                DEC_3_2025_14_02 - 22 * DAY,
            ),
            &[],
            &["summoner v1.mp3", "summoner_v2.mp3"],
        ),
    ]);
    scanner
}

fn app_over(scanner: impl ProjectScanner + 'static) -> App {
    start(adapters(scanner, FakeStore::default()))
}

/// The sample vault with `notes` as its note files.
fn app_with_notes(notes: &FakeNotes) -> App {
    start(Adapters {
        notes: Box::new(notes.clone()),
        ..adapters(sample_scanner(), FakeStore::default())
    })
}

/// The app over `adapters`, with the sample journal's times in place of their store, the projects
/// in progress on a label, and lengths for the latest bounces of orc clouds and summoner (taken on
/// the first tick).
fn start(adapters: Adapters) -> App {
    let reader = FakeDurationReader::default();
    reader.set(
        "/vault/__in_progress/orc clouds Project/mixanite - orc clouds v5.mp3",
        220,
    );
    reader.set("/vault/__released/summoner/summoner_v2.mp3", 252);
    let store = FakeStore::default();
    *store.saved.borrow_mut() = Some(earlier(&[(1, 45_600), (2, 15_300), (3, 111_720)]));
    let labels = FakeLabelStore::default();
    {
        let mut saved = labels.saved.borrow_mut();
        let ep = saved.create("Winter EP").unwrap();
        for project in [1, 2] {
            saved.assign(id(project), Some(ep)).unwrap();
        }
    }
    let mut app = App::start(
        layout(),
        Adapters {
            store: Box::new(store),
            labels: Box::new(labels),
            duration_reader: Box::new(reader),
            ..adapters
        },
    )
    .unwrap();
    // The first frame's tick takes the durations read meanwhile.
    app.tick();
    // Most tests are about the list; the Overview's own say so.
    app.show_mode(crate::app::Mode::Projects);
    app
}

/// The main window around `app`, built by `builder` (plain for layer 2, rendering for layer 3).
fn harness(builder: HarnessBuilder<App>, app: App) -> Harness<'static, App> {
    let mut harness = builder
        .with_size([1100.0, 700.0])
        .with_context_setup(setup)
        .build_ui_state(|ui, app: &mut App| main_frame(ui, app, &TimeZone::UTC), app);
    harness.run();
    harness
}

fn window() -> Harness<'static, App> {
    harness(Harness::builder(), app_over(sample_scanner()))
}

fn row_names(harness: &Harness<'_, App>) -> Vec<String> {
    let view = harness.state().view(&TimeZone::UTC);
    view.rows.into_iter().map(|row| row.name).collect()
}

fn sort(harness: &Harness<'_, App>) -> (SortColumn, SortDirection) {
    harness.state().view(&TimeZone::UTC).sort
}

#[test]
fn each_column_header_sorts_by_its_own_column() {
    use SortDirection::{Ascending, Descending};
    // "Last edited" is the default sort, so its label carries the arrow and a click reverses it.
    let cases = [
        ("Label", (SortColumn::Label, Ascending)),
        ("Name", (SortColumn::Name, Ascending)),
        ("Category", (SortColumn::Category, Ascending)),
        ("Time Spent", (SortColumn::TimeSpent, Descending)),
        ("Last edited ↓", (SortColumn::LastEdited, Ascending)),
        ("Bounce", (SortColumn::LatestBounce, Descending)),
    ];
    for (label, expected) in cases {
        let mut harness = window();
        harness.get_by_label(label).click();
        harness.run();
        assert_eq!(sort(&harness), expected, "{label}");
    }
}

#[test]
fn the_sorted_header_shows_its_direction_and_a_click_reverses_it() {
    let mut harness = window();
    harness.get_by_label("Name").click();
    harness.run();
    harness.get_by_label("Name ↑").click();
    harness.run();
    assert_eq!(
        sort(&harness),
        (SortColumn::Name, SortDirection::Descending)
    );
    assert_eq!(harness.query_all_by_label("Name ↓").count(), 1);
}

#[test]
fn clicking_a_category_tab_shows_that_category() {
    let mut harness = window();
    harness.get_by_label("Released 1").click();
    harness.run();
    assert_eq!(row_names(&harness), ["summoner"]);

    harness.get_by_label("All 3").click();
    harness.run();
    assert_eq!(row_names(&harness).len(), 3);
}

#[test]
fn typing_in_the_filter_narrows_the_list() {
    let mut harness = window();
    harness.get_by_label("Filter").focus();
    harness.run();
    harness.get_by_label("Filter").type_text("neur");
    harness.run();
    assert_eq!(row_names(&harness), ["last 2 neurons"]);
}

#[test]
fn clicking_a_row_shows_the_project_in_the_detail_pane() {
    let mut harness = window();
    assert_eq!(harness.query_all_by_label("Select a project").count(), 1);
    harness.get_by_label("summoner").click();
    harness.run();
    let detail = harness.state().view(&TimeZone::UTC).detail.unwrap();
    assert_eq!(detail.name, "summoner");
    assert_eq!(harness.query_all_by_label("Select a project").count(), 0);
}

#[test]
fn refresh_button_rescans_the_vault() {
    let scanner = sample_scanner();
    let mut harness = harness(Harness::builder(), app_over(scanner.clone()));
    scanner.0.borrow_mut().push(found(
        4,
        "new idea Project",
        Category::InProgress,
        DEC_3_2025_14_02,
    ));
    harness.get_by_label("Refresh").click();
    harness.run();
    assert_eq!(harness.query_all_by_label("new idea").count(), 1);
}

#[test]
fn a_project_with_a_problem_is_marked() {
    let scanner = FakeScanner::default();
    scanner.0.borrow_mut().extend([
        found(1, "summoner", Category::Released, DEC_3_2025_14_02),
        found(
            1,
            "summoner copy",
            Category::Released,
            DEC_3_2025_14_02 - DAY,
        ),
    ]);
    let harness = harness(Harness::builder(), app_over(scanner));
    assert_eq!(harness.query_all_by_label("! summoner copy").count(), 1);
}

/// The sample window with `notes` as the note files, "summoner" selected.
fn window_with_notes(notes: &FakeNotes) -> Harness<'static, App> {
    let mut app = app_with_notes(notes);
    app.select(SUMMONER.into());
    harness(Harness::builder(), app)
}

const SUMMONER: &str = "/vault/__released/summoner";

#[test]
fn typing_in_the_notes_field_edits_the_note() {
    let mut harness = window_with_notes(&FakeNotes::default());
    harness.get_by_label("Notes").focus();
    harness.run();
    harness.get_by_label("Notes").type_text("vocal chop");
    harness.run();
    harness.state_mut().save_note_now();
    assert_eq!(
        harness
            .state()
            .view(&TimeZone::UTC)
            .detail
            .unwrap()
            .note
            .text,
        "vocal chop"
    );
}

#[test]
fn a_note_changed_elsewhere_offers_overwrite_and_reload() {
    let notes = FakeNotes::default();
    let mut harness = window_with_notes(&notes);
    harness.state_mut().edit_note("mine".into());
    notes.put(SUMMONER, "theirs");
    harness.state_mut().save_note_now();
    harness.run();
    harness.get_by_label("Overwrite").click();
    harness.run();
    assert_eq!(notes.get(SUMMONER).as_deref(), Some("mine"));
    assert_eq!(harness.query_all_by_label("Reload").count(), 0);
}

/// The sample window with `project` selected and a recording launcher.
fn window_launching(project: &str) -> (Harness<'static, App>, FakeLauncher) {
    let launcher = FakeLauncher::default();
    let mut app = start(Adapters {
        launcher: Box::new(launcher.clone()),
        ..adapters(sample_scanner(), FakeStore::default())
    });
    app.select(project.into());
    (harness(Harness::builder(), app), launcher)
}

#[test]
fn each_open_button_opens_its_own_file() {
    let orc = Path::new("/vault/__in_progress/orc clouds Project");
    // On screen: the project folder, then sets newest first. Bounces have only Play.
    let cases = [
        ("Open in Finder", 0, orc.to_owned()),
        ("Open in Ableton", 0, orc.join("orc clouds.als")),
        (
            "Open in Ableton",
            1,
            orc.join("orc clouds before drop rework.als"),
        ),
    ];
    let (harness, _launcher) = window_launching(&orc.to_string_lossy());
    let openers = ["Open in Finder", "Open in Ableton"]
        .map(|button| harness.query_all_by_label(button).count());
    assert_eq!(openers, [1, 2], "one folder, two sets");
    for (button, nth, expected) in cases {
        let (mut harness, launcher) = window_launching(&orc.to_string_lossy());
        harness.query_all_by_label(button).nth(nth).unwrap().click();
        harness.run();
        assert_eq!(
            *launcher.opened.borrow(),
            std::slice::from_ref(&expected),
            "{button} #{nth}"
        );
    }
}

#[test]
fn hovering_says_what_each_icon_does_and_the_folder_shows_its_full_path() {
    const ORC: &str = "/vault/__in_progress/orc clouds Project";
    let cases = [
        ("Open in Finder", "Open in Finder"),
        ("Open in Ableton", "Open in Ableton"),
        ("Play", "Play"),
        ("orc clouds Project", ORC),
    ];
    for (label, hint) in cases {
        let (mut harness, _launcher) = window_launching(ORC);
        let before = harness.query_all_by_label(hint).count();
        let target = harness
            .query_all_by_label(label)
            .next()
            .unwrap()
            .rect()
            .center();
        harness.hover_at(target);
        // Tooltips appear after a short delay.
        for _ in 0..60 {
            harness.step();
        }
        assert_eq!(
            harness.query_all_by_label(hint).count(),
            before + 1,
            "{label}"
        );
    }
}

#[test]
fn every_column_fits_beside_the_detail_pane_in_a_narrow_window() {
    let mut harness = window();
    harness.set_size(eframe::egui::vec2(900.0, 700.0));
    harness.run();
    // Duration is the last column.
    let last_right = harness.get_by_label("Duration").rect().right();
    let pane_left = harness.get_by_label("Select a project").rect().left();
    assert!(
        last_right < pane_left,
        "Duration ends at {last_right}, the pane starts at {pane_left}"
    );
}

/// Where the header `label` starts, horizontally.
fn header_left(harness: &Harness<'_, App>, label: &str) -> f32 {
    harness.get_by_label(label).rect().left()
}

#[test]
fn dragging_a_column_border_resizes_the_column() {
    let mut harness = window();
    let category_before = header_left(&harness, "Category");
    let time_spent = harness.get_by_label("Time Spent").rect();
    // The border between Category and Time Spent sits just left of the Time Spent header. Dragging
    // it left narrows Category; Name takes up the slack, so Category starts later.
    let border = eframe::egui::pos2(time_spent.left() - 4.0, time_spent.center().y);
    let to = border + eframe::egui::vec2(-20.0, 0.0);
    harness.hover_at(border);
    harness.run();
    harness.drag_at(border);
    harness.run();
    harness.hover_at(to);
    harness.run();
    harness.drop_at(to);
    harness.run();
    let moved = header_left(&harness, "Category") - category_before;
    assert!(moved > 5.0, "Category header moved {moved} px");
}

#[test]
fn the_vault_is_rescanned_once_when_the_window_comes_to_the_front() {
    let scanner = sample_scanner();
    let mut app = app_over(scanner.clone());
    scanner.0.borrow_mut().push(found(
        4,
        "new idea Project",
        Category::InProgress,
        DEC_3_2025_14_02,
    ));
    window_events(&mut app, true, true, false);
    assert_eq!(
        app.view(&TimeZone::UTC).rows.len(),
        3,
        "rescanned while staying in front"
    );
    window_events(&mut app, false, true, false);
    assert_eq!(app.view(&TimeZone::UTC).rows.len(), 4);
}

#[test]
fn leaving_the_window_saves_the_note_without_waiting() {
    let notes = FakeNotes::default();
    let mut app = app_with_notes(&notes);
    app.select(SUMMONER.into());
    app.edit_note("vocal chop".into());
    window_events(&mut app, true, false, false);
    assert_eq!(notes.get(SUMMONER).as_deref(), Some("vocal chop"));
}

#[test]
fn closing_saves_the_note_or_is_cancelled_while_it_cannot_be_saved() {
    for fail in [false, true] {
        let notes = FakeNotes::default();
        let mut app = app_with_notes(&notes);
        app.select(SUMMONER.into());
        app.edit_note("vocal chop".into());
        notes.fail_writes.set(fail);
        let cancelled = window_events(&mut app, true, true, true);
        let saved = notes.get(SUMMONER).is_some();
        assert_eq!((cancelled, saved), (fail, !fail), "save fails: {fail}");
    }
}

#[test]
fn a_close_held_up_by_the_note_shows_it_from_labels_mode() {
    let notes = FakeNotes::default();
    let mut app = app_with_notes(&notes);
    app.select(SUMMONER.into());
    app.edit_note("vocal chop".into());
    notes.fail_writes.set(true);
    app.show_mode(crate::app::Mode::Labels);
    let cancelled = window_events(&mut app, true, true, true);
    let mode = app.view(&TimeZone::UTC).mode();
    assert_eq!((cancelled, mode), (true, crate::app::Mode::Projects));
}

/// Layer 3: rendered images, macOS only.
#[cfg(target_os = "macos")]
mod images;

mod header;
mod labels;
mod live;
mod markdown;
mod overview;
mod player;
mod relocate;
mod settings;
mod shortcuts;
mod timer;
