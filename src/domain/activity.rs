//! Time worked per local day, per project, for the Overview's activity grid (design 5.6).
//!
//! The journal keeps worked time as spans in UTC. Here each span is split at local midnight, so a
//! session from 23:30 to 01:00 gives 30 minutes to one day and an hour to the next. Pure: the time
//! zone and "now" come in as arguments.

use std::collections::BTreeMap;

use jiff::civil::{Date, Weekday};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp, ToSpan};

use super::ids::ProjectId;
use super::journal::Journal;

/// Time worked on each day of a range of local days, per project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Activity {
    first: Date,
    last: Date,
    days: BTreeMap<Date, BTreeMap<ProjectId, SignedDuration>>,
}

impl Activity {
    /// Every span in `journal` up to `now` (a running timer's too), counted on the days from
    /// `first` to `last` in `time_zone`. Time outside those days is left out.
    pub fn of(
        journal: &Journal,
        (first, last): (Date, Date),
        now: Timestamp,
        time_zone: &TimeZone,
    ) -> Self {
        let mut activity = Self {
            first,
            last,
            days: BTreeMap::new(),
        };
        for (project, interval) in journal.worked_spans(now) {
            activity.add(project, interval.start(), interval.end(), time_zone);
        }
        activity
    }

    /// Adds `start..end` on `project`, one piece per local day it touches.
    fn add(&mut self, project: ProjectId, start: Timestamp, end: Timestamp, time_zone: &TimeZone) {
        let mut from = start;
        while from < end {
            let zoned = from.to_zoned_datetime(time_zone.clone());
            let date = zoned.date();
            if date > self.last {
                break;
            }
            // Only fails past the year 9999, where the rest of the span stays on this day.
            let next_day = zoned
                .tomorrow()
                .and_then(|tomorrow| tomorrow.start_of_day())
                .map_or(end, |midnight| midnight.timestamp());
            let until = next_day.min(end);
            if date >= self.first {
                let worked = self
                    .days
                    .entry(date)
                    .or_default()
                    .entry(project)
                    .or_default();
                *worked = worked.saturating_add(until.duration_since(from));
            }
            from = until;
        }
    }

    /// The day's time per project, most first (ties by ID, so the order is stable); empty for a
    /// day without work or outside the range.
    pub fn day(&self, date: Date) -> Vec<(ProjectId, SignedDuration)> {
        let mut projects: Vec<_> = self
            .days
            .get(&date)
            .into_iter()
            .flatten()
            .filter(|(_, worked)| worked.is_positive())
            .map(|(&project, &worked)| (project, worked))
            .collect();
        projects.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        projects
    }

    /// Time worked on `date`, over every project.
    pub fn day_total(&self, date: Date) -> SignedDuration {
        self.days.get(&date).map_or(SignedDuration::ZERO, |day| {
            day.values().fold(SignedDuration::ZERO, |total, &worked| {
                total.saturating_add(worked)
            })
        })
    }

    /// Time worked over the whole range.
    pub fn total(&self) -> SignedDuration {
        self.days.keys().fold(SignedDuration::ZERO, |total, &date| {
            total.saturating_add(self.day_total(date))
        })
    }

    /// How many days in the range have any time worked.
    pub fn days_worked(&self) -> usize {
        self.days
            .keys()
            .filter(|&&date| self.day_total(date).is_positive())
            .count()
    }

    /// The first day of the range.
    pub fn first(&self) -> Date {
        self.first
    }

    /// The last day of the range.
    pub fn last(&self) -> Date {
        self.last
    }
}

/// The days of a grid of `weeks` whole weeks, Monday to Sunday, whose last week holds `today`:
/// from that first Monday to `today` (the rest of this week has not happened).
pub fn weeks_until(today: Date, weeks: u16) -> (Date, Date) {
    let since_monday = Weekday::Monday.until(today.weekday());
    let monday = today.saturating_sub(i64::from(since_monday).days());
    let first = monday.saturating_sub((i64::from(weeks.max(1)) - 1).weeks());
    (first, today)
}

/// How busy a day was: the grid's shade, by fixed limits so a shade always means the same time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// No time worked.
    Nothing,
    /// Under 30 minutes.
    UnderHalfHour,
    /// From 30 minutes to under an hour.
    UnderHour,
    /// From one hour to under two.
    UnderTwoHours,
    /// Two hours or more.
    TwoHoursOrMore,
}

impl Level {
    /// Every level, least first: the legend's order.
    pub const ALL: [Self; 5] = [
        Self::Nothing,
        Self::UnderHalfHour,
        Self::UnderHour,
        Self::UnderTwoHours,
        Self::TwoHoursOrMore,
    ];

    /// What it means, for the legend: "Under 30 min".
    pub fn label(self) -> &'static str {
        match self {
            Self::Nothing => "No time",
            Self::UnderHalfHour => "Under 30 min",
            Self::UnderHour => "30 min to 1 h",
            Self::UnderTwoHours => "1 h to 2 h",
            Self::TwoHoursOrMore => "2 h or more",
        }
    }

    /// The level of a day with `worked` time.
    pub fn of(worked: SignedDuration) -> Self {
        const HALF_HOUR: SignedDuration = SignedDuration::from_mins(30);
        const HOUR: SignedDuration = SignedDuration::from_hours(1);
        const TWO_HOURS: SignedDuration = SignedDuration::from_hours(2);
        if !worked.is_positive() {
            Self::Nothing
        } else if worked < HALF_HOUR {
            Self::UnderHalfHour
        } else if worked < HOUR {
            Self::UnderHour
        } else if worked < TWO_HOURS {
            Self::UnderTwoHours
        } else {
            Self::TwoHoursOrMore
        }
    }
}

#[cfg(test)]
mod tests;
