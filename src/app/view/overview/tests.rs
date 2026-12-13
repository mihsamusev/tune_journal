//! The Overview's view model, from a journal with timed work and a fake clock.

use std::path::PathBuf;

use jiff::Timestamp;
use jiff::tz::TimeZone;

use crate::app::Adapters;
use crate::app::{App, OverviewView};
use crate::domain::category::Category;
use crate::domain::ids::Seconds;
use crate::domain::journal::{Journal, ProjectRecord};
use crate::testing::{FakeClock, FakeScanner, FakeStore, adapters, found, id, layout};

/// The fake clock's now: Wednesday 3 December 2025, 14:02 UTC.
const NOW: i64 = 1_764_770_520;
const HOUR: i64 = 3_600;
const DAY: i64 = 24 * HOUR;

fn at(second: i64) -> Timestamp {
    Timestamp::from_second(second).unwrap()
}

/// Project 1 (orc clouds) is in the vault; project 2 was last seen in a folder the scan no longer
/// finds. Both have earlier time, which has no date.
fn journal() -> Journal {
    let mut journal = Journal::from_records([
        (
            id(1),
            ProjectRecord::new(
                "/vault/__in_progress/orc clouds Project".into(),
                Seconds::new(2 * HOUR.unsigned_abs()),
            ),
        ),
        (
            id(2),
            ProjectRecord::new(
                PathBuf::from("/vault/__done/gone Project"),
                Seconds::new(1_800),
            ),
        ),
    ]);
    let mut work = |project: u128, start: i64, seconds: i64| {
        journal.start_timer(id(project), at(start)).unwrap();
        journal.stop_timer(at(start + seconds));
    };
    // Yesterday: 45 min on orc clouds, then 1 h 30 min on the gone project.
    work(1, NOW - DAY, 45 * 60);
    work(2, NOW - DAY + HOUR, 90 * 60);
    // Today, earlier on: 20 s.
    work(1, NOW - HOUR, 20);
    // A year ago, outside the grid.
    work(1, NOW - 400 * DAY, HOUR);
    journal
}

/// The app on the Overview at [`NOW`], over that journal.
fn app(clock: &FakeClock) -> App {
    let scanner = FakeScanner::default();
    scanner
        .0
        .borrow_mut()
        .push(found(1, "orc clouds Project", Category::InProgress, NOW));
    let store = FakeStore::default();
    *store.saved.borrow_mut() = Some(journal());
    App::start(
        layout(),
        Adapters {
            clock: Box::new(clock.clone()),
            ..adapters(scanner, store)
        },
    )
    .unwrap()
}

fn overview(app: &App) -> OverviewView {
    app.view(&TimeZone::UTC).overview.unwrap()
}

/// The grid's shape and every day with time, for a readable snapshot (most of 364 days are empty).
#[derive(Debug)]
#[expect(dead_code, reason = "read through Debug, for the snapshot")]
struct Worked {
    weeks: usize,
    first_day: String,
    days_this_week: usize,
    months: Vec<(usize, String)>,
    summary: String,
    undated: Option<String>,
    /// "date · total · level: project time, …"
    days: Vec<String>,
}

fn worked(view: &OverviewView) -> Worked {
    Worked {
        weeks: view.weeks.len(),
        first_day: view.weeks[0].days[0].date.clone(),
        days_this_week: view.weeks.last().unwrap().days.len(),
        months: view
            .months
            .iter()
            .map(|month| (month.week, month.name.clone()))
            .collect(),
        summary: view.summary.clone(),
        undated: view.undated.clone(),
        days: view
            .weeks
            .iter()
            .flat_map(|week| &week.days)
            .filter(|day| !day.projects.is_empty())
            .map(|day| {
                let projects: Vec<String> = day
                    .projects
                    .iter()
                    .map(|project| format!("{} {}", project.name, project.time))
                    .collect();
                format!(
                    "{} · {} · {:?}: {}",
                    day.date,
                    day.total,
                    day.level,
                    projects.join(", ")
                )
            })
            .collect(),
    }
}

#[test]
fn overview_snapshot() {
    let app = app(&FakeClock::default());
    insta::assert_debug_snapshot!(worked(&overview(&app)));
}

#[test]
fn todays_square_counts_the_running_timer() {
    let clock = FakeClock::default();
    let mut app = app(&clock);
    app.select("/vault/__in_progress/orc clouds Project".into());
    app.start_timer();
    clock.advance_millis(40 * 60 * 1_000);

    let today = overview(&app)
        .weeks
        .last()
        .unwrap()
        .days
        .last()
        .unwrap()
        .clone();

    assert_eq!(today.total, "40 min");
}
