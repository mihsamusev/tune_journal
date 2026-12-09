//! Durations with fake adapters: a scanner with bounces, a reader answering from a table, and the
//! cache in memory.

use std::cell::Cell;
use std::rc::Rc;

use jiff::Timestamp;
use jiff::tz::TimeZone;

use super::*;
use crate::app::Adapters;
use crate::domain::bounce::Bounce;
use crate::domain::category::{Category, Layout};
use crate::domain::duration::TrackDuration;
use crate::domain::project::ScannedProject;
use crate::testing::{
    FakeDurationReader, FakeDurationStore, FakeLabelStore, FakeScanner, FakeStore, adapters, found,
    id, layout,
};
use crate::vault::{ProjectScanner, Scan, ScanProblem};

const ORC_V5: &str = "/vault/__in_progress/orc clouds Project/orc clouds v5.mp3";
const NEURONS_V2: &str = "/vault/__in_progress/last 2 neurons Project/last 2 neurons v2.mp3";

struct Fixture {
    app: App,
    scanner: FakeScanner,
    /// The next scans miss a stage folder.
    partial: Rc<Cell<bool>>,
    reader: FakeDurationReader,
    cache: FakeDurationStore,
}

fn bounce(file_name: &str, version: u32, modified: i64) -> Bounce {
    Bounce {
        file_name: file_name.to_owned(),
        version,
        modified: Some(Timestamp::from_second(modified).unwrap()),
    }
}

fn with_bounces(mut project: ScannedProject, bounces: &[Bounce]) -> ScannedProject {
    project.bounces = bounces.to_vec();
    project
}

/// The reader of [`fixture`]: orc clouds' v5 lasts 3:40, last 2 neurons' v2 4:00.
fn reader() -> FakeDurationReader {
    let reader = FakeDurationReader::default();
    reader.set(ORC_V5, 220);
    reader.set(NEURONS_V2, 240);
    reader
}

/// Finds what the fake scanner holds and, while `partial` is set, reports a stage folder it could
/// not read, as when the vault's drive is gone for a moment.
struct Flaky {
    inner: FakeScanner,
    partial: Rc<Cell<bool>>,
}

impl ProjectScanner for Flaky {
    fn scan(&self, layout: &Layout) -> Scan {
        let mut scan = self.inner.scan(layout);
        if self.partial.get() {
            scan.projects.clear();
            scan.problems.push(ScanProblem::Io {
                action: "cannot read stage folder",
                path: "/vault/__in_progress".into(),
                source: std::io::Error::other("drive gone"),
            });
        }
        scan
    }
}

/// orc clouds with v4 and v5, last 2 neurons with v2, summoner with no bounce; orc clouds and last
/// 2 neurons are on "Winter EP". Durations come from `reader`, the cache from `cache`.
fn fixture_over(cache: FakeDurationStore, reader: FakeDurationReader) -> Fixture {
    let scanner = FakeScanner::default();
    scanner.0.borrow_mut().extend([
        with_bounces(
            found(1, "orc clouds Project", Category::InProgress, 300),
            &[
                bounce("orc clouds v4.mp3", 4, 100),
                bounce("orc clouds v5.mp3", 5, 200),
            ],
        ),
        with_bounces(
            found(2, "last 2 neurons Project", Category::InProgress, 200),
            &[bounce("last 2 neurons v2.mp3", 2, 100)],
        ),
        found(3, "summoner", Category::Released, 100),
    ]);
    let partial = Rc::new(Cell::new(false));
    let labels = FakeLabelStore::default();
    {
        let mut saved = labels.saved.borrow_mut();
        let winter = saved.create("Winter EP").unwrap();
        for project in [1, 2] {
            saved.assign(id(project), Some(winter)).unwrap();
        }
    }
    let app = App::start(
        layout(),
        Adapters {
            labels: Box::new(labels),
            durations: Box::new(cache.clone()),
            duration_reader: Box::new(reader.clone()),
            ..adapters(
                Flaky {
                    inner: scanner.clone(),
                    partial: Rc::clone(&partial),
                },
                FakeStore::default(),
            )
        },
    )
    .unwrap();
    Fixture {
        app,
        scanner,
        partial,
        reader,
        cache,
    }
}

fn fixture() -> Fixture {
    fixture_over(FakeDurationStore::default(), reader())
}

/// [`fixture`] with answers held back until the test releases them.
fn held() -> Fixture {
    let reader = reader();
    reader.hold.set(true);
    fixture_over(FakeDurationStore::default(), reader)
}

/// Each row's name and duration.
fn durations(app: &App) -> Vec<(String, String)> {
    app.view(&TimeZone::UTC)
        .rows
        .into_iter()
        .map(|row| (row.name, row.duration))
        .collect()
}

fn duration_of(app: &App, name: &str) -> String {
    durations(app)
        .into_iter()
        .find(|(row, _)| row == name)
        .map(|(_, duration)| duration)
        .unwrap()
}

/// orc clouds' v5 is now modified at `second`.
fn orc_v5_modified_at(scanner: &FakeScanner, second: i64) {
    let mut projects = scanner.0.borrow_mut();
    let orc = projects
        .iter_mut()
        .find(|project| project.id == id(1))
        .unwrap();
    orc.bounces[1] = bounce("orc clouds v5.mp3", 5, second);
}

#[test]
fn only_the_latest_bounce_of_each_project_is_read() {
    let f = fixture();
    assert_eq!(
        f.reader.asked_files(),
        [PathBuf::from(ORC_V5), PathBuf::from(NEURONS_V2)]
    );
}

#[test]
fn a_duration_shows_once_it_is_read_and_a_dash_until_then() {
    let mut f = fixture();
    assert_eq!(duration_of(&f.app, "orc clouds"), "—");
    assert!(f.app.durations_pending());
    f.app.tick();
    assert_eq!(duration_of(&f.app, "orc clouds"), "3:40");
    assert!(!f.app.durations_pending());
}

#[test]
fn a_project_without_a_bounce_shows_a_dash() {
    let mut f = fixture();
    f.app.tick();
    assert_eq!(duration_of(&f.app, "summoner"), "—");
}

#[test]
fn an_unreadable_bounce_shows_a_dash_and_is_not_read_again() {
    let mut f = fixture_over(FakeDurationStore::default(), FakeDurationReader::default());
    f.app.tick();
    f.app.refresh();
    assert_eq!(duration_of(&f.app, "orc clouds"), "—");
    assert_eq!(f.reader.asked.borrow().len(), 2, "each read once");
}

#[test]
fn a_file_being_read_is_not_asked_for_again_by_a_rescan() {
    let mut f = held();
    f.app.refresh();
    assert_eq!(f.reader.asked.borrow().len(), 2);
}

#[test]
fn the_cache_is_saved_once_everything_is_read() {
    let mut f = fixture();
    assert_eq!(f.cache.saves.get(), 0);
    f.app.tick();
    assert_eq!(f.cache.saves.get(), 1);
    assert_eq!(
        f.cache
            .saved
            .borrow()
            .get(ORC_V5.as_ref(), Some(Timestamp::from_second(200).unwrap())),
        Cached::Read(Some(TrackDuration::from_secs(220)))
    );
}

#[test]
fn durations_in_the_cache_are_shown_at_start_without_reading() {
    let mut first = fixture();
    first.app.tick();
    let f = fixture_over(first.cache.clone(), reader());
    assert_eq!(f.reader.asked_files(), Vec::<PathBuf>::new());
    assert_eq!(duration_of(&f.app, "orc clouds"), "3:40");
}

#[test]
fn a_bounce_changed_since_it_was_read_is_read_again() {
    let mut f = fixture();
    f.app.tick();
    orc_v5_modified_at(&f.scanner, 900);
    f.reader.set(ORC_V5, 230);
    f.app.refresh();
    assert_eq!(
        duration_of(&f.app, "orc clouds"),
        "—",
        "the old length is not shown"
    );
    f.app.tick();
    assert_eq!(duration_of(&f.app, "orc clouds"), "3:50");
}

#[test]
fn a_reading_of_a_file_that_changed_meanwhile_is_not_shown_for_the_new_version() {
    let mut f = held();
    orc_v5_modified_at(&f.scanner, 900);
    f.reader.set(ORC_V5, 230);
    f.app.refresh();
    f.reader.release(1); // the old version's answer, 3:40
    f.app.tick();
    assert_eq!(duration_of(&f.app, "orc clouds"), "—");
    f.reader.release(2);
    f.app.tick();
    assert_eq!(duration_of(&f.app, "orc clouds"), "3:50");
}

#[test]
fn a_bounce_no_longer_the_latest_is_forgotten() {
    let mut f = fixture();
    f.app.tick();
    {
        let mut projects = f.scanner.0.borrow_mut();
        let orc = projects
            .iter_mut()
            .find(|project| project.id == id(1))
            .unwrap();
        orc.bounces.push(bounce("orc clouds v6.mp3", 6, 300));
    }
    f.app.refresh();
    f.app.tick();
    let saved = f.cache.saved.borrow().clone();
    let at = Some(Timestamp::from_second(200).unwrap());
    assert_eq!(saved.get(ORC_V5.as_ref(), at), Cached::Missing);
}

#[test]
fn a_cache_that_cannot_be_saved_is_shown_in_the_banner() {
    let mut f = fixture();
    f.cache.fail_saves.set(true);
    f.app.tick();
    let problems = f.app.view(&TimeZone::UTC).problems;
    assert!(
        problems
            .iter()
            .any(|problem| problem.starts_with("cannot save duration cache")),
        "{problems:?}"
    );
    assert_eq!(duration_of(&f.app, "orc clouds"), "3:40", "still shown");
}

#[test]
fn a_label_totals_its_tracks_durations() {
    let mut f = fixture();
    f.app.tick();
    f.app.show_mode(crate::app::Mode::Labels);
    let row = f.app.view(&TimeZone::UTC).labels.unwrap().rows.remove(0);
    assert_eq!((row.duration.as_str(), row.duration_hint), ("7:40", None));
}

#[test]
fn a_label_total_with_a_track_of_unknown_length_has_a_plus_and_says_why() {
    let reader = reader();
    reader
        .lengths
        .borrow_mut()
        .remove(&PathBuf::from(NEURONS_V2));
    let mut f = fixture_over(FakeDurationStore::default(), reader);
    f.app.tick();
    f.app.show_mode(crate::app::Mode::Labels);
    let row = f.app.view(&TimeZone::UTC).labels.unwrap().rows.remove(0);
    assert_eq!(row.duration, "3:40+");
    assert!(
        row.duration_hint
            .unwrap()
            .starts_with("1 track has no duration")
    );
}

#[test]
fn the_tracklist_shows_each_tracks_duration_and_the_total() {
    let mut f = fixture();
    f.app.tick();
    f.app.show_mode(crate::app::Mode::Labels);
    let winter = f.app.view(&TimeZone::UTC).labels.unwrap().rows.remove(0).id;
    f.app.select_label(winter);
    let detail = f.app.view(&TimeZone::UTC).labels.unwrap().detail.unwrap();
    let tracks: Vec<_> = detail
        .tracks
        .iter()
        .map(|track| track.duration.as_str())
        .collect();
    assert_eq!(tracks, ["3:40", "4:00"]);
    assert!(
        detail.summary.contains("Duration 7:40"),
        "{}",
        detail.summary
    );
}

#[test]
fn a_result_for_a_bounce_no_longer_the_latest_is_not_kept() {
    let mut f = held();
    {
        let mut projects = f.scanner.0.borrow_mut();
        let orc = projects
            .iter_mut()
            .find(|project| project.id == id(1))
            .unwrap();
        orc.bounces.push(bounce("orc clouds v6.mp3", 6, 300));
    }
    f.app.refresh();
    f.reader.hold.set(false);
    f.app.tick();
    let at = Some(Timestamp::from_second(200).unwrap());
    assert_eq!(
        f.cache.saved.borrow().get(ORC_V5.as_ref(), at),
        Cached::Missing
    );
}

#[test]
fn a_bounce_that_cannot_be_opened_is_asked_for_again_by_the_next_scan() {
    let reader = reader();
    reader.unopenable.borrow_mut().insert(ORC_V5.into());
    let mut f = fixture_over(FakeDurationStore::default(), reader);
    f.app.tick();
    assert!(!f.app.durations_pending(), "nothing left waiting");
    assert_eq!(duration_of(&f.app, "orc clouds"), "—");
    f.reader.unopenable.borrow_mut().clear();
    f.app.refresh();
    f.app.tick();
    assert_eq!(duration_of(&f.app, "orc clouds"), "3:40");
}

#[test]
fn a_scan_with_problems_keeps_the_cache_of_projects_it_missed() {
    let mut f = fixture();
    f.app.tick();
    let saves = f.cache.saves.get();
    f.partial.set(true);
    f.app.refresh();
    assert_eq!(f.cache.saves.get(), saves, "nothing written");
    let at = Some(Timestamp::from_second(200).unwrap());
    assert_eq!(
        f.cache.saved.borrow().get(ORC_V5.as_ref(), at),
        Cached::Read(Some(TrackDuration::from_secs(220)))
    );
}

#[test]
fn a_cache_that_cannot_be_read_is_rebuilt_and_a_notice_says_why() {
    let cache = FakeDurationStore::default();
    cache.fail_loads.set(true);
    let mut f = fixture_over(cache, reader());
    f.app.tick();
    let notices = f.app.view(&TimeZone::UTC).notices;
    assert!(
        notices
            .iter()
            .any(|notice| notice.starts_with("cannot read duration cache")),
        "{notices:?}"
    );
    assert_eq!(duration_of(&f.app, "orc clouds"), "3:40");
}
