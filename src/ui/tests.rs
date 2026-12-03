//! UI tests (layer 2): drive the real egui window headlessly through accessibility labels, then check
//! the controller's state. They test the wiring (which click reaches which controller call); the
//! resulting order and filtering are tested in `domain::listing` and `app`. No renderer: they run
//! everywhere, CI included.

use std::path::Path;

use egui_kittest::kittest::Queryable;
use egui_kittest::{Harness, HarnessBuilder};
use jiff::tz::TimeZone;

use super::{list, setup, window_events};
use crate::app::{Adapters, App};
use crate::domain::category::Category;
use crate::domain::ids::Seconds;
use crate::domain::journal::{Journal, ProjectRecord};
use crate::domain::listing::{SortColumn, SortDirection};
use crate::testing::{
    FakeLauncher, FakeNotes, FakeScanner, FakeStore, adapters, found, id, layout, with_files,
};
use crate::vault::ProjectScanner;

const DEC_3_2025_14_02: i64 = 1_764_770_520;
const DAY: i64 = 86_400;

/// Time carried over from `ableton-timer`, per project number.
fn imported(seconds: &[(u128, u64)]) -> Journal {
    Journal::from_records(seconds.iter().map(|(n, seconds)| {
        let record = ProjectRecord {
            last_path: "/old".into(),
            imported_seconds: Seconds::new(*seconds),
        };
        (id(*n), record)
    }))
}

/// A small vault: two projects in progress, one released, with imported time.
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

fn start(adapters: Adapters) -> App {
    App::start(layout(), adapters, || {
        Ok(Some(imported(&[(1, 45_600), (2, 15_300), (3, 111_720)])))
    })
    .unwrap()
}

/// The main window around `app`, built by `builder` (plain for layer 2, rendering for layer 3).
fn harness(builder: HarnessBuilder<App>, app: App) -> Harness<'static, App> {
    let mut harness = builder
        .with_size([1100.0, 700.0])
        .with_context_setup(setup)
        .build_ui_state(
            |ui, app: &mut App| {
                let view = app.view(&TimeZone::UTC);
                list::show(ui, app, &view);
            },
            app,
        );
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
    const ORC: &str = "/vault/__in_progress/orc clouds Project";
    // On screen: the project folder, then sets newest first, then bounces latest first.
    let cases = [
        (0, ""),
        (1, "orc clouds.als"),
        (2, "orc clouds before drop rework.als"),
        (3, "mixanite - orc clouds v5.mp3"),
        (5, "mixanite - orc clouds (wip v3).mp3"),
    ];
    for (button, file) in cases {
        let (mut harness, launcher) = window_launching(ORC);
        harness
            .query_all_by_label("Open")
            .nth(button)
            .unwrap()
            .click();
        harness.run();
        // An empty file name opens the folder itself.
        let expected = Path::new(ORC).join(file);
        assert_eq!(
            launcher.opened.borrow().as_slice(),
            [expected.components().collect::<std::path::PathBuf>()],
            "{file:?}"
        );
    }
}

#[test]
fn hovering_says_what_each_open_button_does_and_shows_the_full_path() {
    const ORC: &str = "/vault/__in_progress/orc clouds Project";
    let cases = [
        ("Open", 0, "Open in Finder"),
        ("Open", 1, "Open in Ableton"),
        ("Open", 3, "Open in Default Media App"),
        ("orc clouds Project", 0, ORC),
    ];
    for (label, nth, hint) in cases {
        let (mut harness, _launcher) = window_launching(ORC);
        let target = harness
            .query_all_by_label(label)
            .nth(nth)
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
            1,
            "{label} #{nth}"
        );
    }
}

/// Where the header `label` starts, horizontally.
fn header_left(harness: &Harness<'_, App>, label: &str) -> f32 {
    harness.get_by_label(label).rect().left()
}

#[test]
fn dragging_a_column_border_resizes_the_column() {
    let mut harness = window();
    let before = header_left(&harness, "Category");
    // The border between Name and Category sits just left of the Category header.
    let border = eframe::egui::pos2(
        before - 4.0,
        harness.get_by_label("Category").rect().center().y,
    );
    harness.hover_at(border);
    harness.run();
    harness.drag_at(border);
    harness.run();
    harness.hover_at(border + eframe::egui::vec2(-80.0, 0.0));
    harness.run();
    harness.drop_at(border + eframe::egui::vec2(-80.0, 0.0));
    harness.run();
    let moved = before - header_left(&harness, "Category");
    assert!(
        (70.0..=90.0).contains(&moved),
        "Category header moved {moved} px"
    );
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

/// Layer 3: rendered images compared with the PNGs in `tests/snapshots/`. macOS only, so the
/// references match what the app looks like on the Mac it runs on; CI (Linux) skips them. After a
/// deliberate visual change: `UPDATE_SNAPSHOTS=1 cargo test`, then look at the new PNGs.
#[cfg(target_os = "macos")]
mod images {
    use eframe::egui;
    use egui_kittest::SnapshotOptions;

    use super::*;
    use crate::testing::{UnreadableFolder, undated};

    /// Per-pixel colour tolerance and how many pixels may exceed it. Explicit, so a GPU or OS update
    /// that shifts anti-aliasing is tuned here in one place rather than by regenerating every image.
    fn snapshot(harness: &mut Harness<'_, App>, name: &str) {
        let options = SnapshotOptions::new().threshold(0.6).max_failed_pixels(0);
        harness.snapshot_options(name, &options);
    }

    fn rendering() -> HarnessBuilder<App> {
        Harness::builder()
            .wgpu()
            .with_theme(egui::Theme::Dark)
            .with_render_cursor(false)
    }

    #[test]
    fn list_without_selection() {
        let mut harness = harness(rendering(), app_over(sample_scanner()));
        snapshot(&mut harness, "list_without_selection");
    }

    #[test]
    fn list_sorted_by_time_with_a_project_selected() {
        let mut harness = harness(rendering(), app_over(sample_scanner()));
        harness.get_by_label("Time Spent").click();
        harness.run();
        harness.get_by_label("orc clouds").click();
        harness.run();
        snapshot(&mut harness, "list_sorted_by_time_with_a_project_selected");
    }

    /// Everything that needs attention: a copied project, an undated one and a scan problem banner.
    #[test]
    fn problems_are_shown_in_red() {
        let scanner = FakeScanner::default();
        scanner.0.borrow_mut().extend([
            found(1, "summoner", Category::Released, DEC_3_2025_14_02),
            found(
                1,
                "summoner copy",
                Category::Released,
                DEC_3_2025_14_02 - DAY,
            ),
            undated(4, "no sets saved yet Project", Category::Done),
        ]);
        let mut app = app_over(UnreadableFolder {
            inner: scanner,
            folder: "/vault/__in_progress".into(),
        });
        app.select("/vault/__released/summoner copy".into());
        let mut harness = harness(rendering(), app);
        snapshot(&mut harness, "problems_are_shown_in_red");
    }

    /// The note conflict: typed text kept, the problem in red, overwrite and reload offered.
    #[test]
    fn note_changed_in_another_editor() {
        let notes = FakeNotes::default();
        notes.put(SUMMONER, "drop needs a riser");
        let mut app = app_with_notes(&notes);
        app.select(SUMMONER.into());
        app.edit_note("drop needs a riser\n- sidechain the pad".into());
        notes.put(SUMMONER, "drop needs a riser, try white noise");
        app.save_note_now();
        let mut harness = harness(rendering(), app);
        snapshot(&mut harness, "note_changed_in_another_editor");
    }

    /// The faint save status above the editor, while typing.
    #[test]
    fn note_being_typed_is_marked_unsaved() {
        let mut app = app_with_notes(&FakeNotes::default());
        app.select(SUMMONER.into());
        app.edit_note("drop needs a riser".into());
        let mut harness = harness(rendering(), app);
        snapshot(&mut harness, "note_being_typed_is_marked_unsaved");
    }
}
