//! UI tests (layer 2): drive the real egui window headlessly through accessibility labels, then check
//! the controller's state. No renderer, no pixels: they run everywhere, CI included.

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use jiff::tz::TimeZone;

use super::{list, setup};
use crate::app::App;
use crate::domain::category::Category;
use crate::domain::ids::Seconds;
use crate::domain::journal::{Journal, ProjectRecord};
use crate::domain::listing::{SortColumn, SortDirection};
use crate::testing::{FakeScanner, FakeStore, found, id, layout};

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

/// The window over a small vault: two projects in progress, one released.
fn window() -> Harness<'static, App> {
    window_with(Harness::builder())
}

fn window_with(builder: egui_kittest::HarnessBuilder<App>) -> Harness<'static, App> {
    let scanner = FakeScanner::default();
    scanner.0.borrow_mut().extend([
        found(
            1,
            "orc clouds Project",
            Category::InProgress,
            DEC_3_2025_14_02,
        ),
        found(
            2,
            "last 2 neurons Project",
            Category::InProgress,
            DEC_3_2025_14_02 - 9 * DAY,
        ),
        found(
            3,
            "summoner",
            Category::Released,
            DEC_3_2025_14_02 - 22 * DAY,
        ),
    ]);
    let app = App::start(
        layout(),
        Box::new(scanner),
        Box::new(FakeStore::default()),
        || Ok(Some(imported(&[(1, 45_600), (2, 15_300), (3, 111_720)]))),
    )
    .unwrap();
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

fn row_names(harness: &Harness<'_, App>) -> Vec<String> {
    let view = harness.state().view(&TimeZone::UTC);
    view.rows.into_iter().map(|row| row.name).collect()
}

#[test]
fn clicking_a_column_header_sorts_by_it_and_again_reverses() {
    let mut harness = window();
    harness.get_by_label("Name").click();
    harness.run();
    assert_eq!(
        harness.state().view(&TimeZone::UTC).sort,
        (SortColumn::Name, SortDirection::Ascending)
    );
    assert_eq!(
        row_names(&harness),
        ["last 2 neurons", "orc clouds", "summoner"]
    );

    harness.get_by_label("Name ↑").click();
    harness.run();
    assert_eq!(
        row_names(&harness),
        ["summoner", "orc clouds", "last 2 neurons"]
    );
}

#[test]
fn clicking_a_category_tab_shows_only_that_category() {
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

/// Layer 3: rendered images compared with the PNGs in `tests/snapshots/`. macOS only, so the
/// references match what the app looks like on the Mac it runs on; CI (Linux) skips them. After a
/// deliberate visual change: `UPDATE_SNAPSHOTS=1 cargo test`, then look at the new PNGs.
#[cfg(target_os = "macos")]
mod images {
    use eframe::egui;

    use super::*;
    use crate::testing::{FakeScanner, FakeStore, found, layout};

    fn rendered() -> Harness<'static, App> {
        window_with(
            Harness::builder()
                .wgpu()
                .with_theme(egui::Theme::Dark)
                .with_render_cursor(false),
        )
    }

    #[test]
    fn list_without_selection() {
        let mut harness = rendered();
        harness.snapshot("list_without_selection");
    }

    #[test]
    fn list_sorted_by_time_with_a_project_selected() {
        let mut harness = rendered();
        harness.get_by_label("Time").click();
        harness.run();
        harness.get_by_label("orc clouds").click();
        harness.run();
        harness.snapshot("list_sorted_by_time_with_a_project_selected");
    }

    #[test]
    fn duplicate_project_is_flagged_in_red() {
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
        let mut app = App::start(
            layout(),
            Box::new(scanner),
            Box::new(FakeStore::default()),
            || Ok(None),
        )
        .unwrap();
        app.select("/vault/__released/summoner copy".into());
        let mut harness = Harness::builder()
            .wgpu()
            .with_theme(egui::Theme::Dark)
            .with_render_cursor(false)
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
        harness.snapshot("duplicate_project");
    }
}
