//! Which labels the Labels list shows, in what order (design 5.5).

use std::cmp::Ordering;

use super::Label;
use crate::domain::duration::TotalDuration;
use crate::domain::ids::Seconds;
use crate::domain::listing::SortDirection;

/// A Labels list column that can be sorted on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelColumn {
    /// Label name, case-insensitive.
    Name,
    /// How many tracks it has.
    Tracks,
    /// The time spent on its tracks.
    TimeSpent,
    /// The total length of its tracks that have one.
    Duration,
}

impl LabelColumn {
    /// Direction a column starts in when first clicked: names ascending, quantities biggest first.
    const fn natural_direction(self) -> SortDirection {
        match self {
            Self::Name => SortDirection::Ascending,
            Self::Tracks | Self::TimeSpent | Self::Duration => SortDirection::Descending,
        }
    }
}

/// A label with the time spent on its tracks and their total length, which only the caller can add
/// up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LabelSummary<'a> {
    /// The label.
    pub label: &'a Label,
    /// Time spent on its tracks.
    pub time_spent: Seconds,
    /// The total length of its tracks.
    pub duration: TotalDuration,
}

/// The Labels list's filter and sort state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabelQuery {
    /// Show only labels whose name contains this text, case-insensitive.
    pub text: String,
    /// Column sorted on.
    pub column: LabelColumn,
    /// Its direction.
    pub direction: SortDirection,
}

impl Default for LabelQuery {
    /// Every label, A to Z.
    fn default() -> Self {
        Self {
            text: String::new(),
            column: LabelColumn::Name,
            direction: SortDirection::Ascending,
        }
    }
}

impl LabelQuery {
    /// A header click: the same column flips direction, another column starts in its natural one.
    pub fn sort_by(&mut self, column: LabelColumn) {
        if self.column == column {
            self.direction = match self.direction {
                SortDirection::Ascending => SortDirection::Descending,
                SortDirection::Descending => SortDirection::Ascending,
            };
        } else {
            self.column = column;
            self.direction = column.natural_direction();
        }
    }

    /// Whether the filter lets `label` through.
    pub fn matches(&self, label: &Label) -> bool {
        let needle = self.text.trim().to_lowercase();
        needle.is_empty() || label.name().to_lowercase().contains(&needle)
    }

    /// The labels to show, filtered and sorted. Ties break by name so the order is stable.
    pub fn apply<'a>(&self, labels: Vec<LabelSummary<'a>>) -> Vec<LabelSummary<'a>> {
        let mut shown: Vec<_> = labels
            .into_iter()
            .filter(|summary| self.matches(summary.label))
            .collect();
        shown.sort_by(|a, b| self.compare(a, b).then_with(|| compare_names(a, b)));
        shown
    }

    fn compare(&self, a: &LabelSummary<'_>, b: &LabelSummary<'_>) -> Ordering {
        let ordering = match self.column {
            LabelColumn::Name => compare_names(a, b),
            LabelColumn::Tracks => a.label.tracks().len().cmp(&b.label.tracks().len()),
            LabelColumn::TimeSpent => a.time_spent.cmp(&b.time_spent),
            LabelColumn::Duration => a.duration.known().cmp(&b.duration.known()),
        };
        match self.direction {
            SortDirection::Ascending => ordering,
            SortDirection::Descending => ordering.reverse(),
        }
    }
}

fn compare_names(a: &LabelSummary<'_>, b: &LabelSummary<'_>) -> Ordering {
    a.label
        .name()
        .to_lowercase()
        .cmp(&b.label.name().to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::duration::TrackDuration;
    use crate::domain::ids::ProjectId;
    use crate::domain::labels::Labels;

    type Totals = Vec<(String, Seconds, TotalDuration)>;

    /// "winter EP" with two tracks, 1 h and 7:40 long; "Autumn" with none and 3 h; "Single" with one
    /// track, 2 h and 5:00 long.
    fn fixture() -> (Labels, Totals) {
        let mut labels = Labels::default();
        let winter = labels.create("winter EP").unwrap();
        labels.create("Autumn").unwrap();
        let single = labels.create("Single").unwrap();
        for (label, count) in [(winter, 2), (single, 1)] {
            for _ in 0..count {
                labels.assign(ProjectId::random(), Some(label)).unwrap();
            }
        }
        let track = |seconds| Some(TrackDuration::from_secs(seconds));
        let totals = [
            (
                "winter EP",
                3_600,
                [track(220), track(240)].into_iter().sum(),
            ),
            ("Autumn", 10_800, TotalDuration::default()),
            ("Single", 7_200, [track(300)].into_iter().sum()),
        ]
        .map(|(name, seconds, duration)| (name.to_owned(), Seconds::new(seconds), duration));
        (labels, totals.to_vec())
    }

    fn shown(query: &LabelQuery, labels: &Labels, totals: &Totals) -> Vec<String> {
        let summaries = labels
            .iter()
            .map(|label| {
                let (_, time_spent, duration) = totals
                    .iter()
                    .find(|(name, ..)| name == label.name())
                    .cloned()
                    .unwrap_or_default();
                LabelSummary {
                    label,
                    time_spent,
                    duration,
                }
            })
            .collect();
        query
            .apply(summaries)
            .iter()
            .map(|summary| summary.label.name().to_owned())
            .collect()
    }

    #[test]
    fn each_column_sorts_in_its_natural_direction() {
        let (labels, times) = fixture();
        let cases = [
            (LabelColumn::Name, ["Autumn", "Single", "winter EP"]),
            (LabelColumn::Tracks, ["winter EP", "Single", "Autumn"]),
            (LabelColumn::TimeSpent, ["Autumn", "Single", "winter EP"]),
            (LabelColumn::Duration, ["winter EP", "Single", "Autumn"]),
        ];
        for (column, expected) in cases {
            let mut query = LabelQuery::default();
            if column != LabelColumn::Name {
                query.sort_by(column);
            }
            assert_eq!(shown(&query, &labels, &times), expected, "{column:?}");
        }
    }

    #[test]
    fn clicking_the_sorted_column_again_reverses_it() {
        let (labels, times) = fixture();
        let mut query = LabelQuery::default();
        query.sort_by(LabelColumn::Name);
        assert_eq!(
            shown(&query, &labels, &times),
            ["winter EP", "Single", "Autumn"]
        );
    }

    #[test]
    fn the_filter_matches_part_of_a_name_ignoring_case() {
        let (labels, times) = fixture();
        let query = LabelQuery {
            text: " IN".to_owned(),
            ..LabelQuery::default()
        };
        assert_eq!(shown(&query, &labels, &times), ["Single", "winter EP"]);
    }
}
