use jiff::civil::date;
use proptest::prelude::*;

use super::*;
use crate::domain::ids::Seconds;
use crate::domain::journal::ProjectRecord;

fn id(n: u128) -> ProjectId {
    ProjectId::parse(&uuid::Uuid::from_u128(n).to_string()).unwrap()
}

/// Central European time, with its daylight saving rules (no time zone database needed).
fn berlin() -> TimeZone {
    TimeZone::posix("CET-1CEST,M3.5.0,M10.5.0/3").unwrap()
}

/// `text` (local time in Berlin, e.g. "2026-12-12T23:30") as a timestamp.
fn at(text: &str) -> Timestamp {
    text.parse::<jiff::civil::DateTime>()
        .unwrap()
        .to_zoned_datetime(berlin())
        .unwrap()
        .timestamp()
}

/// Projects 1 to 3, each with an hour of earlier time (which has no date).
fn journal() -> Journal {
    Journal::from_records([1, 2, 3].map(|n| {
        let record = ProjectRecord::new(format!("/v/{n}").into(), Seconds::new(3_600));
        (id(n), record)
    }))
}

/// Times `project` from `start` to `end`.
fn work(journal: &mut Journal, project: u128, start: &str, end: &str) {
    journal.start_timer(id(project), at(start)).unwrap();
    journal.stop_timer(at(end));
}

/// December 2026, seen on 31 December.
fn december(journal: &Journal) -> Activity {
    Activity::of(
        journal,
        (date(2026, 12, 1), date(2026, 12, 31)),
        at("2026-12-31T12:00"),
        &berlin(),
    )
}

fn mins(minutes: i64) -> SignedDuration {
    SignedDuration::from_mins(minutes)
}

#[test]
fn a_session_past_midnight_is_split_between_the_two_days() {
    let mut journal = journal();
    work(&mut journal, 1, "2026-12-12T23:30", "2026-12-13T01:00");

    let activity = december(&journal);

    assert_eq!(activity.day(date(2026, 12, 12)), [(id(1), mins(30))]);
    assert_eq!(activity.day(date(2026, 12, 13)), [(id(1), mins(60))]);
}

#[test]
fn a_day_lists_its_projects_most_time_first() {
    let mut journal = journal();
    work(&mut journal, 1, "2026-12-05T10:00", "2026-12-05T10:20");
    work(&mut journal, 2, "2026-12-05T11:00", "2026-12-05T12:00");
    work(&mut journal, 1, "2026-12-05T20:00", "2026-12-05T20:15");
    work(&mut journal, 3, "2026-12-06T10:00", "2026-12-06T10:05");

    let activity = december(&journal);

    assert_eq!(
        activity.day(date(2026, 12, 5)),
        [(id(2), mins(60)), (id(1), mins(35))]
    );
    assert_eq!(activity.day_total(date(2026, 12, 5)), mins(95));
}

#[test]
fn time_outside_the_range_and_earlier_time_are_left_out() {
    let mut journal = journal();
    work(&mut journal, 1, "2026-11-30T23:00", "2026-12-01T00:10");
    work(&mut journal, 2, "2026-12-31T23:50", "2027-01-01T00:30");

    let activity = december(&journal);

    assert_eq!(activity.day(date(2026, 11, 30)), []);
    assert_eq!(activity.day(date(2027, 1, 1)), []);
    assert_eq!(activity.total(), mins(10 + 10));
    assert_eq!(activity.days_worked(), 2);
}

#[test]
fn a_running_timer_counts_until_now() {
    let mut journal = journal();
    journal.start_timer(id(1), at("2026-12-31T11:15")).unwrap();

    let activity = december(&journal);

    assert_eq!(activity.day(date(2026, 12, 31)), [(id(1), mins(45))]);
}

#[test]
fn days_with_a_clock_change_end_at_their_own_midnight() {
    // 25 October 2026 has 25 hours in Berlin: a session from 23:00 the day before to 01:00 the
    // day after spans 1 h + 25 h + 1 h.
    let mut journal = journal();
    work(&mut journal, 1, "2026-10-24T23:00", "2026-10-26T01:00");

    let activity = Activity::of(
        &journal,
        (date(2026, 10, 1), date(2026, 10, 31)),
        at("2026-10-31T12:00"),
        &berlin(),
    );

    assert_eq!(activity.day_total(date(2026, 10, 24)), mins(60));
    assert_eq!(activity.day_total(date(2026, 10, 25)), mins(25 * 60));
    assert_eq!(activity.day_total(date(2026, 10, 26)), mins(60));
}

#[test]
fn the_grid_starts_on_the_monday_of_the_first_week() {
    // Sunday 13 December 2026: its week began on Monday 7 December.
    let cases = [
        (date(2026, 12, 13), 1, date(2026, 12, 7)),
        (date(2026, 12, 7), 1, date(2026, 12, 7)),
        (date(2026, 12, 13), 52, date(2025, 12, 15)),
    ];
    for (today, weeks, first) in cases {
        assert_eq!(weeks_until(today, weeks), (first, today), "{today} {weeks}");
    }
}

#[test]
fn levels_follow_fixed_limits() {
    let cases = [
        (SignedDuration::ZERO, Level::Nothing),
        (SignedDuration::from_secs(1), Level::UnderHalfHour),
        (mins(29), Level::UnderHalfHour),
        (mins(30), Level::UnderHour),
        (mins(60), Level::UnderTwoHours),
        (mins(119), Level::UnderTwoHours),
        (mins(120), Level::TwoHoursOrMore),
        (mins(600), Level::TwoHoursOrMore),
    ];
    for (worked, level) in cases {
        assert_eq!(Level::of(worked), level, "{worked}");
    }
}

proptest! {
    /// Splitting into days loses and invents nothing: over a range holding every span, the days add
    /// up to the journal's closed time.
    #[test]
    fn the_days_add_up_to_every_span(
        spans in proptest::collection::vec((1..=3_u128, 0..400 * 86_400_i64, 0..3 * 86_400_i64), 0..30)
    ) {
        let mut journal = journal();
        let origin = at("2026-01-01T00:00");
        for (project, offset, length) in spans {
            let start = origin + SignedDuration::from_secs(offset);
            journal.start_timer(id(project), start).unwrap();
            journal.stop_timer(start + SignedDuration::from_secs(length));
        }
        let now = origin + SignedDuration::from_hours(24 * 500);
        let activity = Activity::of(&journal, (date(2025, 1, 1), date(2028, 1, 1)), now, &berlin());

        let expected = journal
            .worked_spans(now)
            .fold(SignedDuration::ZERO, |total, (_, span)| total + span.duration());
        prop_assert_eq!(activity.total(), expected);
    }
}
