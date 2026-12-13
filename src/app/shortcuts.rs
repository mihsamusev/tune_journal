//! What the keyboard shortcuts do (design 5.4): Space plays, ↑↓ move the selection, ←→ seek.
//! ⌘E is [`App::switch_note_mode`]. Which keys reach these is the window's business.

use std::time::Duration;

use super::App;

impl App {
    /// Space: plays the selected row's song. Pauses or resumes the bounce in the player when it is
    /// the selected project's (whichever bounce), otherwise starts the selected project's latest
    /// bounce, so walking the list with the arrows and pressing Space switches songs. With no row
    /// selected, or one without bounces, it pauses or resumes the player.
    pub fn play_or_pause_selected(&mut self) {
        // Labels mode has no selected row with a song.
        let selected = self
            .selected_project()
            .filter(|_| self.mode == super::Mode::Projects);
        let in_player = selected.is_some_and(|project| {
            self.track
                .as_ref()
                .is_some_and(|track| track.project == project.path)
        });
        let latest = selected
            .and_then(|project| project.latest_bounce())
            .map(|bounce| bounce.file_name.clone());
        match latest {
            Some(file_name) if !in_player => self.play_or_pause_bounce(&file_name),
            _ => self.play_or_pause(),
        }
    }

    /// ← and →: moves the bounce in the player back or forward by `step`, within its start and end;
    /// it keeps playing, or stays paused.
    pub fn seek_back(&mut self, step: Duration) {
        if let Some(track) = &self.track {
            let to = self.track_position(track).saturating_sub(step);
            self.seek(to);
        }
    }

    /// See [`App::seek_back`]. Past the end it stops there, as the slider does. Without a known
    /// length there is no end to stop at, and no slider: it does nothing.
    pub fn seek_forward(&mut self, step: Duration) {
        if let Some(track) = &self.track
            && track.duration.is_some()
        {
            let to = self.track_position(track) + step;
            self.seek(to);
        }
    }

    /// ↓: the next row of the list as shown (sorted and filtered); the first row when none is
    /// selected or the selected one is filtered out. Stays on the last row. In Labels mode, the
    /// next label; on the Overview, nothing.
    pub fn select_next(&mut self) {
        match self.mode {
            super::Mode::Overview => {}
            super::Mode::Projects => self.select_step(Step::Next),
            super::Mode::Labels => self.select_label_step(Step::Next),
        }
    }

    /// ↑: the previous row; the last row when none is selected. Stays on the first row.
    pub fn select_previous(&mut self) {
        match self.mode {
            super::Mode::Overview => {}
            super::Mode::Projects => self.select_step(Step::Previous),
            super::Mode::Labels => self.select_label_step(Step::Previous),
        }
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

/// Which way ↑ and ↓ move the selection.
#[derive(Debug, Clone, Copy)]
pub(super) enum Step {
    Next,
    Previous,
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::Duration;

    use jiff::tz::TimeZone;

    use crate::app::{Adapters, App};
    use crate::domain::category::Category;
    use crate::domain::listing::SortColumn;
    use crate::testing::{FakePlayer, FakeScanner, FakeStore, adapters, found, layout, with_files};

    const A: &str = "/vault/__in_progress/a Project";
    const B: &str = "/vault/__in_progress/b Project";
    const C: &str = "/vault/__done/c Project";

    /// Three projects, listed a, b, c by name; a has no bounce, b two, c one. Every bounce is
    /// 220 s long.
    fn app() -> (App, FakePlayer) {
        let scanner = FakeScanner::default();
        scanner.0.borrow_mut().extend([
            found(1, "a Project", Category::InProgress, 0),
            with_files(
                found(2, "b Project", Category::InProgress, 0),
                &[],
                &["b v1.mp3", "b v2.mp3"],
            ),
            with_files(found(3, "c Project", Category::Done, 0), &[], &["c v1.mp3"]),
        ]);
        let player = FakePlayer::default();
        player.duration.set(Some(secs(220)));
        let adapters = Adapters {
            player: Box::new(player.clone()),
            ..adapters(scanner, FakeStore::default())
        };
        let mut app = App::start(layout(), adapters).unwrap();
        app.show_mode(crate::app::Mode::Projects);
        app.sort_by(SortColumn::Name);
        (app, player)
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
    fn arrows_on_the_overview_leave_the_selection_alone() {
        let (mut app, _) = app();
        app.select(B.into());
        app.show_mode(crate::app::Mode::Overview);
        app.select_next();
        app.select_previous();
        assert_eq!(selected(&app), Some(B.into()));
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

    fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    /// Each play: the file name and where it started.
    fn plays(player: &FakePlayer) -> Vec<(String, u64)> {
        player
            .plays
            .borrow()
            .iter()
            .map(|(file, from)| {
                let name = file.file_name().unwrap().to_string_lossy().into_owned();
                (name, from.as_secs())
            })
            .collect()
    }

    #[test]
    fn space_with_nothing_selected_has_nothing_to_play() {
        let (mut app, player) = app();
        app.play_or_pause_selected();
        assert_eq!(plays(&player), []);
    }

    #[test]
    fn space_in_labels_mode_does_not_play_the_hidden_selection() {
        let (mut app, player) = app();
        app.select(B.into());
        app.show_mode(crate::app::Mode::Labels);
        app.play_or_pause_selected();
        assert_eq!(plays(&player), []);
    }

    #[test]
    fn space_plays_the_selected_rows_latest_bounce_and_pauses_it() {
        let (mut app, player) = app();
        app.select(B.into());
        app.play_or_pause_selected();
        player.position.set(secs(30));
        app.play_or_pause_selected();
        assert!(!app.is_playing());
        app.play_or_pause_selected();
        assert_eq!(
            plays(&player),
            [("b v2.mp3".into(), 0), ("b v2.mp3".into(), 30)]
        );
    }

    #[test]
    fn space_on_another_row_switches_to_its_latest_bounce() {
        let (mut app, player) = app();
        app.select(B.into());
        app.play_or_pause_selected();
        app.select(C.into());
        app.play_or_pause_selected();
        assert!(app.is_playing());
        assert_eq!(plays(&player).last(), Some(&("c v1.mp3".into(), 0)));
    }

    #[test]
    fn space_on_a_row_without_bounces_pauses_the_player() {
        let (mut app, _) = app();
        app.select(B.into());
        app.play_or_pause_selected();
        app.select(A.into());
        app.play_or_pause_selected();
        assert!(!app.is_playing());
    }

    #[test]
    fn space_keeps_an_older_bounce_of_the_selected_project() {
        let (mut app, player) = app();
        app.select(B.into());
        app.play_or_pause_bounce("b v1.mp3");
        app.play_or_pause_selected();
        assert!(!app.is_playing(), "paused, not switched to v2");
        assert_eq!(plays(&player), [("b v1.mp3".into(), 0)]);
    }

    #[test]
    fn left_and_right_seek_while_playing_and_stop_at_the_start() {
        let (mut app, player) = app();
        app.select(B.into());
        app.play_or_pause_selected();
        player.position.set(secs(12));
        app.seek_forward(secs(5));
        app.seek_back(secs(5));
        app.seek_back(secs(5));
        app.seek_back(secs(5));
        let starts: Vec<u64> = plays(&player).into_iter().map(|(_, from)| from).collect();
        assert_eq!(starts, [0, 17, 12, 7, 2]);
        app.seek_back(secs(5));
        assert_eq!(plays(&player).last().map(|(_, from)| *from), Some(0));
        assert!(app.is_playing());
    }

    #[test]
    fn seeking_a_paused_bounce_keeps_it_paused_and_stops_at_the_end() {
        let (mut app, player) = app();
        app.select(B.into());
        app.play_or_pause_selected();
        player.position.set(secs(212));
        app.play_or_pause_selected();
        app.seek_forward(secs(5));
        app.seek_forward(secs(5));
        assert!(!app.is_playing());
        assert_eq!(plays(&player).len(), 1, "nothing played while paused");
        app.play_or_pause_selected();
        assert_eq!(plays(&player).last(), Some(&("b v2.mp3".into(), 220)));
    }

    /// Regression: with no known length there is no end to stop at, so → ran on past it (and a
    /// playing bounce failed to seek there, with a banner each time).
    #[test]
    fn right_does_nothing_when_the_length_is_unknown() {
        let (mut app, player) = app();
        player.duration.set(None);
        app.select(B.into());
        app.play_or_pause_selected();
        player.position.set(secs(30));
        app.play_or_pause_selected();
        for _ in 0..100 {
            app.seek_forward(secs(5));
        }
        let position = app
            .view(&TimeZone::UTC)
            .player
            .map(|player| player.position);
        assert_eq!(position, Some(secs(30)));
        app.seek_back(secs(5));
        let position = app
            .view(&TimeZone::UTC)
            .player
            .map(|player| player.position);
        assert_eq!(
            position,
            Some(secs(25)),
            "← still works: the start is known"
        );
    }

    #[test]
    fn seeking_with_nothing_in_the_player_does_nothing() {
        let (mut app, player) = app();
        app.select(B.into());
        app.seek_forward(secs(5));
        assert_eq!(plays(&player), []);
    }
}
