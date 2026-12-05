//! Properties of the timer over any sequence of commands (design 9): totals add up, and the
//! saved journal loads back. Test-only; kept apart so `timer.rs` stays one readable module.

use jiff::{SignedDuration, Timestamp};
use proptest::prelude::*;

use super::{Journal, ProjectRecord};
use crate::domain::ids::{ProjectId, Seconds};

fn id(n: u128) -> ProjectId {
    ProjectId::parse(&uuid::Uuid::from_u128(n).to_string()).unwrap()
}

/// Projects 1 and 2 with an hour of earlier time each.
fn journal() -> Journal {
    Journal::from_records([1, 2].map(|n| {
        (
            id(n),
            ProjectRecord::new(format!("/v/{n}").into(), Seconds::new(3_600)),
        )
    }))
}

fn at(second: i64) -> Timestamp {
    Timestamp::from_second(1_764_770_520 + second).unwrap()
}

fn at_millis(millis: i64) -> Timestamp {
    at(0) + SignedDuration::from_millis(millis)
}

#[derive(Debug, Clone, Copy)]
enum Command {
    Start(u128),
    Pause,
    Resume,
    Stop,
    Beat,
}

fn command() -> impl Strategy<Value = Command> {
    prop_oneof![
        (1..=2_u128).prop_map(Command::Start),
        Just(Command::Pause),
        Just(Command::Resume),
        Just(Command::Stop),
        Just(Command::Beat),
    ]
}

proptest! {
    /// For any sequence of commands, each project's time is what it had plus every span it was
    /// running, counted independently by a model here.
    #[test]
    fn time_spent_is_the_sum_of_the_spans_each_project_ran(
        steps in proptest::collection::vec((command(), 0..10_000_i64), 0..40)
    ) {
        let mut journal = journal();
        let mut running: Option<(u128, i64)> = None;
        let mut paused: Option<u128> = None;
        let mut expected = [0_i64; 3];
        let mut now = 0;
        for (command, gap) in steps {
            now += gap;
            match command {
                Command::Start(n) => {
                    journal.start_timer(id(n), at(now)).unwrap();
                    if let Some((other, since)) = running.filter(|(other, _)| *other != n) {
                        expected[other as usize] += now - since;
                        running = None;
                    }
                    if running.is_none() {
                        running = Some((n, now));
                    }
                    paused = None;
                }
                Command::Pause | Command::Stop => {
                    if matches!(command, Command::Pause) { journal.pause_timer(at(now)) } else { journal.stop_timer(at(now)) }
                    if let Some((n, since)) = running.take() {
                        expected[n as usize] += now - since;
                        paused = matches!(command, Command::Pause).then_some(n);
                    } else if matches!(command, Command::Stop) {
                        paused = None;
                    }
                }
                Command::Resume => {
                    journal.resume_timer(at(now));
                    if let Some(n) = paused.take() {
                        running = Some((n, now));
                    }
                }
                Command::Beat => journal.beat(at(now)),
            }
        }
        for n in [1, 2] {
            let running_now = running.filter(|(r, _)| *r == n).map_or(0, |(_, since)| now - since);
            let total = 3_600 + expected[n as usize] + running_now;
            let shown = journal.time_spent(id(n)) + journal.running_seconds(id(n), at(now));
            prop_assert_eq!(shown, Seconds::new(total.unsigned_abs()));
        }
    }
}

/// Applies `steps` (a command and the milliseconds before it) to [`journal`], as the app would.
fn apply(steps: &[(Command, i64)]) -> Journal {
    let mut journal = journal();
    let mut now = 0;
    for (command, gap) in steps {
        now += gap;
        let at = at_millis(now);
        match *command {
            Command::Start(n) => {
                journal.start_timer(id(n), at).unwrap();
            }
            Command::Pause => journal.pause_timer(at),
            Command::Resume => journal.resume_timer(at),
            Command::Stop => journal.stop_timer(at),
            Command::Beat => journal.beat(at),
        }
    }
    journal
}

proptest! {
    /// Whatever the timer did, with sub-second times, the saved journal loads back unchanged.
    #[test]
    fn a_journal_with_intervals_and_a_timer_loads_back_as_saved(
        steps in proptest::collection::vec((command(), 0..100_000_i64), 0..40)
    ) {
        let journal = apply(&steps);
        let text = journal.to_json().unwrap();
        prop_assert_eq!(Journal::from_json(&text).unwrap(), journal);
    }
}
