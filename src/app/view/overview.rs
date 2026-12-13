//! The Overview's view model (design 5.6): a grid of days over the last 52 weeks, shaded by the
//! time worked on each, with that day's time per project for hovering.

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, ToSpan};

use crate::app::App;
use crate::domain::activity::{Activity, Level, weeks_until};
use crate::domain::ids::Seconds;

/// Weeks the grid shows, ending with this week.
const WEEKS: u16 = 52;

/// The Overview.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverviewView {
    /// One column per week, oldest first.
    pub weeks: Vec<WeekView>,
    /// Month names over the grid, each at the week holding the month's first day.
    pub months: Vec<MonthView>,
    /// "Time Spent 312 h 10 min on 87 days in the last 52 weeks".
    pub summary: String,
    /// That time from before the timer is not in the grid, when there is any: it has no dates.
    pub undated: Option<String>,
}

/// A week's column, Monday first. This week's stops at today.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeekView {
    /// Its days.
    pub days: Vec<DayView>,
}

/// A month's name over the grid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonthView {
    /// The week column it starts at.
    pub week: usize,
    /// "Dec".
    pub name: String,
}

/// One day's square.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DayView {
    /// "Sat 12 Dec 2026".
    pub date: String,
    /// Its shade.
    pub level: Level,
    /// Time worked, "2 h 15 min", "45 min", or "No time" for none.
    pub total: String,
    /// Time worked per project, most first.
    pub projects: Vec<ProjectTimeView>,
}

/// A project's time on one day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectTimeView {
    /// Its name, as listed; for a project the scan did not find, where it was last seen.
    pub name: String,
    /// "45 min".
    pub time: String,
}

impl App {
    /// The Overview as of now, its days in `time_zone`.
    pub(super) fn overview_view(&self, time_zone: &TimeZone) -> OverviewView {
        let now = self.clock.now();
        let today = now.to_zoned_datetime(time_zone.clone()).date();
        let activity = Activity::of(&self.journal, weeks_until(today, WEEKS), now, time_zone);
        let days: Vec<Date> = activity
            .first()
            .series(1.day())
            .take_while(|&date| date <= activity.last())
            .collect();
        let weeks: Vec<WeekView> = days
            .chunks(7)
            .map(|week| WeekView {
                days: week
                    .iter()
                    .map(|&date| self.day_view(&activity, date))
                    .collect(),
            })
            .collect();
        let days_worked = activity.days_worked();
        let imported = self.journal.imported_total();
        OverviewView {
            months: months(&days),
            weeks,
            summary: format!(
                "Time Spent {} on {days_worked} day{} in the last {WEEKS} weeks",
                whole_seconds(activity.total()).hours_and_minutes(),
                if days_worked == 1 { "" } else { "s" },
            ),
            undated: (imported > Seconds::default()).then(|| {
                format!(
                    "Not in the grid: {} timed before this app kept dates.",
                    imported.hours_and_minutes()
                )
            }),
        }
    }

    fn day_view(&self, activity: &Activity, date: Date) -> DayView {
        let worked = activity.day_total(date);
        DayView {
            date: date.strftime("%a %-d %b %Y").to_string(),
            level: Level::of(worked),
            total: time_text(worked),
            projects: activity
                .day(date)
                .into_iter()
                .map(|(project, worked)| ProjectTimeView {
                    name: self.project_name(project),
                    time: time_text(worked),
                })
                .collect(),
        }
    }
}

/// Each month's name at the week (of `days`, in weeks of 7) holding its first day.
fn months(days: &[Date]) -> Vec<MonthView> {
    days.iter()
        .enumerate()
        .filter(|(_, date)| date.day() == 1)
        .map(|(index, date)| MonthView {
            week: index / 7,
            name: date.strftime("%b").to_string(),
        })
        .collect()
}

/// "2 h 15 min", "45 min", "under 1 min", or "No time".
fn time_text(worked: SignedDuration) -> String {
    let minutes = worked.as_secs().max(0) / 60;
    if minutes >= 60 {
        format!("{} h {} min", minutes / 60, minutes % 60)
    } else if minutes > 0 {
        format!("{minutes} min")
    } else if worked.is_positive() {
        "under 1 min".to_owned()
    } else {
        "No time".to_owned()
    }
}

/// `duration` in whole seconds, rounded down; none for a negative one.
fn whole_seconds(duration: SignedDuration) -> Seconds {
    Seconds::new(duration.as_secs().max(0).unsigned_abs())
}

#[cfg(test)]
mod tests;
