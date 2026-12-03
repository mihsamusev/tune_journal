//! UI tests (layer 2): drive the real egui window headlessly through accessibility labels, then check
//! the controller's state. No renderer, no pixels: they run everywhere, CI included.

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use jiff::tz::TimeZone;

use super::{list, setup};
use crate::app::App;
use crate::domain::category::Category;
use crate::domain::listing::{SortColumn, SortDirection};
use crate::testing::{FakeScanner, FakeStore, found, layout};

/// The window over a small vault: two projects in progress, one released.
fn window() -> Harness<'static, App> {
    let scanner = FakeScanner::default();
    scanner.0.borrow_mut().extend([
        found(1, "orc clouds Project", Category::InProgress, 3_000),
        found(2, "last 2 neurons Project", Category::InProgress, 2_000),
        found(3, "summoner", Category::Released, 1_000),
    ]);
    let app = App::start(
        layout(),
        Box::new(scanner),
        Box::new(FakeStore::default()),
        || Ok(None),
    )
    .unwrap();
    let mut harness = Harness::builder()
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
