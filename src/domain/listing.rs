//! Which projects the list shows, in what order (design 5).

use std::cmp::Ordering;
use std::collections::HashSet;

use super::category::Category;
use super::ids::Seconds;
use super::project::Project;

/// A list column that can be sorted on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortColumn {
    /// Label name, case-insensitive; projects with no label after those with one.
    Label,
    /// Display name, case-insensitive.
    Name,
    /// Category, in [`Category::ALL`] order.
    Category,
    /// Total time spent.
    TimeSpent,
    /// Newest `.als` modification time.
    LastEdited,
    /// Version of the latest bounce.
    LatestBounce,
    /// Length of the latest bounce; projects without one after those with one, either way.
    Duration,
}

impl SortColumn {
    /// Direction a column starts in when first clicked: text ascending, quantities biggest first.
    const fn natural_direction(self) -> SortDirection {
        match self {
            Self::Label | Self::Name | Self::Category => SortDirection::Ascending,
            Self::TimeSpent | Self::LastEdited | Self::LatestBounce | Self::Duration => {
                SortDirection::Descending
            }
        }
    }
}

/// Sort order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortDirection {
    /// Smallest first.
    Ascending,
    /// Biggest first.
    Descending,
}

/// The list's filter and sort state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListQuery {
    /// Show only this category; `None` shows all.
    pub category: Option<Category>,
    /// Show only projects whose name or label contains this text, case-insensitive.
    pub text: String,
    /// Column sorted on.
    pub column: SortColumn,
    /// Its direction.
    pub direction: SortDirection,
}

impl Default for ListQuery {
    /// All projects, last edited first.
    fn default() -> Self {
        Self {
            category: None,
            text: String::new(),
            column: SortColumn::LastEdited,
            direction: SortDirection::Descending,
        }
    }
}

impl ListQuery {
    /// A header click: the same column flips direction, another column starts in its natural one.
    pub fn sort_by(&mut self, column: SortColumn) {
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

    /// The projects to show, filtered and sorted. Ties break by name so the order is stable.
    pub fn apply<'a>(&self, projects: &'a [Project]) -> Vec<&'a Project> {
        let needle = self.text.trim().to_lowercase();
        let mut shown: Vec<&Project> = projects
            .iter()
            .filter(|project| {
                self.category
                    .is_none_or(|category| project.category == category)
            })
            .filter(|project| {
                needle.is_empty()
                    || project.name.to_lowercase().contains(&needle)
                    || project
                        .label
                        .as_ref()
                        .is_some_and(|label| label.to_lowercase().contains(&needle))
            })
            .collect();
        shown.sort_by(|a, b| self.compare(a, b).then_with(|| compare_names(a, b)));
        shown
    }

    fn compare(&self, a: &Project, b: &Project) -> Ordering {
        let ordering = match self.column {
            SortColumn::Label => compare_labels(a, b),
            SortColumn::Name => compare_names(a, b),
            SortColumn::Category => a.category.cmp(&b.category),
            SortColumn::TimeSpent => a.time_spent.cmp(&b.time_spent),
            // A project with no date counts as oldest.
            SortColumn::LastEdited => a.last_edited.cmp(&b.last_edited),
            // A project with no bounce counts as lowest.
            SortColumn::LatestBounce => latest_version(a).cmp(&latest_version(b)),
            SortColumn::Duration => match (a.duration, b.duration) {
                (Some(a), Some(b)) => a.cmp(&b),
                // Unknown durations go last in both directions: they are not short, just not known.
                (Some(_), None) => return Ordering::Less,
                (None, Some(_)) => return Ordering::Greater,
                (None, None) => Ordering::Equal,
            },
        };
        let ordering = self.directed(ordering);
        match self.column {
            // A label's projects, newest work first whichever way the labels run.
            SortColumn::Label => ordering.then_with(|| b.last_edited.cmp(&a.last_edited)),
            SortColumn::Name
            | SortColumn::Category
            | SortColumn::TimeSpent
            | SortColumn::LastEdited
            | SortColumn::LatestBounce
            | SortColumn::Duration => ordering,
        }
    }

    fn directed(&self, ordering: Ordering) -> Ordering {
        match self.direction {
            SortDirection::Ascending => ordering,
            SortDirection::Descending => ordering.reverse(),
        }
    }
}

fn latest_version(project: &Project) -> Option<u32> {
    project.latest_bounce().map(|bounce| bounce.version)
}

fn compare_labels(a: &Project, b: &Project) -> Ordering {
    match (&a.label, &b.label) {
        (Some(a), Some(b)) => a.to_lowercase().cmp(&b.to_lowercase()),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

fn compare_names(a: &Project, b: &Project) -> Ordering {
    a.name.to_lowercase().cmp(&b.name.to_lowercase())
}

/// Count and total time of a set of projects, for the footer and the category tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Summary {
    /// Number of projects.
    pub count: usize,
    /// Their combined time.
    pub total: Seconds,
}

impl Summary {
    /// Summarises the given projects. Counts every row, but adds each project ID's time once: copied
    /// folders share an ID and its time, which must not be counted twice.
    pub fn of<'a>(projects: impl IntoIterator<Item = &'a Project>) -> Self {
        let mut counted = HashSet::new();
        projects
            .into_iter()
            .fold(Self::default(), |summary, project| {
                let time = if counted.insert(project.id) {
                    project.time_spent
                } else {
                    Seconds::default()
                };
                Self {
                    count: summary.count + 1,
                    total: summary.total + time,
                }
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::bounce::Bounce;
    use crate::domain::duration::TrackDuration;
    use crate::domain::ids::ProjectId;
    use jiff::Timestamp;

    fn project(name: &str, category: Category, minutes: u64, edited: Option<i64>) -> Project {
        let bounce = |version| Bounce {
            file_name: format!("{name} v{version}.mp3"),
            version,
            modified: None,
        };
        let latest = match name {
            "orc clouds" => Some(5),
            "Summoner" => Some(2),
            "last 2 neurons" => Some(12),
            _ => None,
        };
        Project {
            sets: Vec::new(),
            bounces: latest.map(bounce).into_iter().collect(),
            id: ProjectId::random(),
            name: name.to_owned(),
            path: name.into(),
            category,
            last_edited: edited.map(|second| Timestamp::from_second(second).unwrap()),
            time_spent: Seconds::new(minutes * 60),
            issue: None,
            label: None,
            duration: None,
        }
    }

    fn fixture() -> Vec<Project> {
        vec![
            project("orc clouds", Category::InProgress, 760, Some(300)),
            project("Summoner", Category::Released, 1_862, Some(100)),
            project("last 2 neurons", Category::InProgress, 255, Some(200)),
            project("no sets", Category::Done, 0, None),
        ]
    }

    fn names(projects: &[&Project]) -> Vec<String> {
        projects.iter().map(|p| p.name.clone()).collect()
    }

    #[test]
    fn default_order_is_last_edited_first_with_undated_projects_last() {
        let projects = fixture();
        let shown = ListQuery::default().apply(&projects);
        assert_eq!(
            names(&shown),
            ["orc clouds", "last 2 neurons", "Summoner", "no sets"]
        );
    }

    #[test]
    fn sort_by_each_column_in_its_natural_direction() {
        let projects = fixture();
        let cases = [
            (
                SortColumn::Name,
                ["last 2 neurons", "no sets", "orc clouds", "Summoner"],
            ),
            (
                SortColumn::Category,
                ["last 2 neurons", "orc clouds", "no sets", "Summoner"],
            ),
            (
                SortColumn::TimeSpent,
                ["Summoner", "orc clouds", "last 2 neurons", "no sets"],
            ),
            (
                SortColumn::LatestBounce,
                ["last 2 neurons", "orc clouds", "Summoner", "no sets"],
            ),
        ];
        for (column, expected) in cases {
            let mut query = ListQuery::default();
            query.sort_by(column);
            assert_eq!(names(&query.apply(&projects)), expected, "{column:?}");
        }
    }

    #[test]
    fn clicking_the_sorted_column_again_reverses_it() {
        let projects = fixture();
        let mut query = ListQuery::default();
        query.sort_by(SortColumn::LastEdited);
        assert_eq!(query.direction, SortDirection::Ascending);
        assert_eq!(
            names(&query.apply(&projects)),
            ["no sets", "Summoner", "last 2 neurons", "orc clouds"]
        );
    }

    #[test]
    fn duration_sorts_longest_first_with_unknown_durations_last_either_way() {
        let mut projects = fixture();
        for project in &mut projects {
            project.duration = match project.name.as_str() {
                "orc clouds" => Some(TrackDuration::from_secs(220)),
                "Summoner" => Some(TrackDuration::from_secs(300)),
                _ => None,
            };
        }
        let mut query = ListQuery::default();
        query.sort_by(SortColumn::Duration);
        assert_eq!(
            names(&query.apply(&projects)),
            ["Summoner", "orc clouds", "last 2 neurons", "no sets"]
        );
        query.sort_by(SortColumn::Duration);
        assert_eq!(
            names(&query.apply(&projects)),
            ["orc clouds", "Summoner", "last 2 neurons", "no sets"]
        );
    }

    /// The fixture with "orc clouds" and "last 2 neurons" on Winter EP, Summoner on Autumn single.
    fn labelled() -> Vec<Project> {
        let mut projects = fixture();
        for project in &mut projects {
            project.label = match project.name.as_str() {
                "orc clouds" | "last 2 neurons" => Some("Winter EP".to_owned()),
                "Summoner" => Some("autumn single".to_owned()),
                _ => None,
            };
        }
        projects
    }

    #[test]
    fn label_sorts_by_name_with_each_labels_newest_work_first() {
        let projects = labelled();
        let mut query = ListQuery::default();
        query.sort_by(SortColumn::Label);
        assert_eq!(
            names(&query.apply(&projects)),
            ["Summoner", "orc clouds", "last 2 neurons", "no sets"]
        );
        query.sort_by(SortColumn::Label);
        assert_eq!(
            names(&query.apply(&projects)),
            ["no sets", "orc clouds", "last 2 neurons", "Summoner"]
        );
    }

    #[test]
    fn the_text_filter_also_matches_label_names() {
        let projects = labelled();
        let query = ListQuery {
            text: "winter".to_owned(),
            ..ListQuery::default()
        };
        assert_eq!(
            names(&query.apply(&projects)),
            ["orc clouds", "last 2 neurons"]
        );
    }

    #[test]
    fn category_and_text_filters_combine() {
        let projects = fixture();
        let query = ListQuery {
            category: Some(Category::InProgress),
            text: " CLOUD".to_owned(),
            ..ListQuery::default()
        };
        assert_eq!(names(&query.apply(&projects)), ["orc clouds"]);
    }

    #[test]
    fn summary_counts_projects_and_adds_their_time() {
        let projects = fixture();
        let summary = Summary::of(&projects);
        assert_eq!(
            summary,
            Summary {
                count: 4,
                total: Seconds::new((760 + 1_862 + 255) * 60)
            }
        );
    }

    #[test]
    fn summary_adds_time_shared_by_copied_folders_once() {
        let original = project("a", Category::Done, 60, None);
        let copy = Project {
            name: "a copy".to_owned(),
            ..original.clone()
        };
        let summary = Summary::of([&original, &copy]);
        assert_eq!(
            summary,
            Summary {
                count: 2,
                total: Seconds::new(3_600)
            }
        );
    }
}
