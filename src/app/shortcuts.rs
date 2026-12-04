//! What the keyboard shortcuts do (design 5.4): Space plays, the arrow keys move the selection.
//! ⌘E is [`App::switch_note_mode`]. Which keys reach these is the window's business.

use super::App;

impl App {
    /// Space: pauses or resumes the bounce in the player. With nothing in it, plays the selected
    /// project's latest bounce, so choosing a project and pressing Space is enough.
    pub fn play_or_pause_player_or_latest(&mut self) {
        if self.track.is_some() {
            self.play_or_pause();
            return;
        }
        let latest = self
            .selected_project()
            .and_then(|project| project.latest_bounce())
            .map(|bounce| bounce.file_name.clone());
        if let Some(file_name) = latest {
            self.play_or_pause_bounce(&file_name);
        }
    }

    /// ↓: the next row of the list as shown (sorted and filtered); the first row when none is
    /// selected or the selected one is filtered out. Stays on the last row.
    pub fn select_next(&mut self) {
        self.select_step(Step::Next);
    }

    /// ↑: the previous row; the last row when none is selected. Stays on the first row.
    pub fn select_previous(&mut self) {
        self.select_step(Step::Previous);
    }

    fn select_step(&mut self, step: Step) {
        let shown = self.query.apply(&self.projects);
        let current = self
            .selected
            .as_ref()
            .and_then(|selected| shown.iter().position(|project| &project.path == selected));
        let target = match (current, step) {
            (None, Step::Next) => shown.first(),
            (None, Step::Previous) => shown.last(),
            (Some(index), Step::Next) => shown.get(index + 1).or(shown.get(index)),
            (Some(index), Step::Previous) => shown.get(index.saturating_sub(1)),
        };
        if let Some(path) = target.map(|project| project.path.clone()) {
            self.select(path);
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum Step {
    Next,
    Previous,
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use jiff::tz::TimeZone;

    use crate::app::{Adapters, App};
    use crate::domain::category::Category;
    use crate::domain::journal::Journal;
    use crate::domain::listing::SortColumn;
    use crate::testing::{FakePlayer, FakeScanner, FakeStore, adapters, found, layout, with_files};

    const A: &str = "/vault/__in_progress/a Project";
    const B: &str = "/vault/__in_progress/b Project";
    const C: &str = "/vault/__done/c Project";

    /// Three projects, listed a, b, c by name; b has two bounces.
    fn app() -> (App, FakePlayer) {
        let scanner = FakeScanner::default();
        scanner.0.borrow_mut().extend([
            found(1, "a Project", Category::InProgress, 0),
            with_files(
                found(2, "b Project", Category::InProgress, 0),
                &[],
                &["b v1.mp3", "b v2.mp3"],
            ),
            found(3, "c Project", Category::Done, 0),
        ]);
        let player = FakePlayer::default();
        let adapters = Adapters {
            player: Box::new(player.clone()),
            ..adapters(scanner, FakeStore::default())
        };
        let mut app = App::start(layout(), adapters, || Ok(Some(Journal::empty()))).unwrap();
        app.sort_by(SortColumn::Name);
        (app, player)
    }

    fn played(player: &FakePlayer) -> Vec<PathBuf> {
        player
            .plays
            .borrow()
            .iter()
            .map(|(file, _)| file.clone())
            .collect()
    }

    fn selected(app: &App) -> Option<PathBuf> {
        app.view(&TimeZone::UTC)
            .rows
            .into_iter()
            .find(|row| row.selected)
            .map(|row| row.path)
    }

    #[test]
    fn arrows_walk_the_list_as_shown_and_stop_at_its_ends() {
        let (mut app, _) = app();
        app.select_next();
        assert_eq!(selected(&app), Some(A.into()), "down with nothing selected");
        app.select_next();
        app.select_next();
        app.select_next();
        assert_eq!(selected(&app), Some(C.into()), "stays on the last row");
        app.select_previous();
        assert_eq!(selected(&app), Some(B.into()));
        app.select_previous();
        app.select_previous();
        assert_eq!(selected(&app), Some(A.into()), "stays on the first row");
    }

    #[test]
    fn up_with_nothing_selected_picks_the_last_row() {
        let (mut app, _) = app();
        app.select_previous();
        assert_eq!(selected(&app), Some(C.into()));
    }

    #[test]
    fn a_selection_filtered_out_starts_from_the_ends() {
        let (mut app, _) = app();
        app.select(C.into());
        app.show_category(Some(Category::InProgress));
        app.select_previous();
        assert_eq!(
            selected(&app),
            Some(B.into()),
            "c is not shown: up starts from the end"
        );
        app.select(C.into());
        app.select_next();
        assert_eq!(selected(&app), Some(A.into()), "and down from the start");
    }

    #[test]
    fn arrows_follow_a_descending_sort() {
        let (mut app, _) = app();
        app.sort_by(SortColumn::Name); // Sorted by name already: now descending, c b a.
        app.select_next();
        app.select_next();
        assert_eq!(selected(&app), Some(B.into()));
    }

    #[test]
    fn space_plays_the_latest_bounce_then_pauses_and_resumes_it() {
        let (mut app, player) = app();
        app.play_or_pause_player_or_latest();
        assert_eq!(played(&player), Vec::<PathBuf>::new(), "nothing selected");
        app.select(B.into());
        app.play_or_pause_player_or_latest();
        assert_eq!(played(&player), [PathBuf::from(B).join("b v2.mp3")]);
        assert!(app.is_playing());
        app.play_or_pause_player_or_latest();
        assert!(!app.is_playing());
        app.select(A.into());
        app.play_or_pause_player_or_latest();
        assert!(
            app.is_playing(),
            "the bounce in the player, whatever is selected"
        );
    }
}
