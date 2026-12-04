//! The bounce player (design 5.2): one bounce at a time, Play/Pause keeping the position, seeking with
//! the slider. The audio itself is the [`AudioPlayer`](crate::audio::AudioPlayer) adapter's.

use std::path::{Path, PathBuf};
use std::time::Duration;

use super::{App, error_chain};
use crate::domain::ids::ProjectId;

/// The bounce in the player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Track {
    /// The project it belongs to; followed when its folder is renamed or moved.
    pub project_id: ProjectId,
    /// That project's folder, as of the last refresh.
    pub project: PathBuf,
    /// The project's display name, for the header.
    pub project_name: String,
    /// The file, inside `project`.
    pub file_name: String,
    /// Its length, if the file tells.
    pub duration: Option<Duration>,
    /// Playing, or paused somewhere.
    pub state: TrackState,
    /// The slider is being dragged to here; shown until it is let go.
    pub scrubbing: Option<Duration>,
}

/// Whether the track plays; a paused one knows where Play continues.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TrackState {
    /// The adapter is playing it and knows the position.
    Playing,
    /// Paused; Play continues from `at`.
    Paused {
        /// Where Play continues.
        at: Duration,
    },
}

impl Track {
    fn path(&self) -> PathBuf {
        self.project.join(&self.file_name)
    }

    /// Whether it is playing.
    pub fn playing(&self) -> bool {
        self.state == TrackState::Playing
    }
}

impl App {
    /// The Play/Pause button next to a bounce of the selected project. Pauses that bounce if it plays,
    /// continues it where it paused, or switches to it from the start.
    pub fn play_or_pause_bounce(&mut self, file_name: &str) {
        let Some(project) = self.selected_project() else {
            return;
        };
        let is_track = self
            .track
            .as_ref()
            .is_some_and(|track| track.project == project.path && track.file_name == file_name);
        if is_track {
            self.play_or_pause();
            return;
        }
        self.track = Some(Track {
            project_id: project.id,
            project: project.path.clone(),
            project_name: project.name.clone(),
            file_name: file_name.to_owned(),
            duration: None,
            state: TrackState::Paused { at: Duration::ZERO },
            scrubbing: None,
        });
        // Playing the new file stops the old one.
        self.start_playing(Duration::ZERO);
    }

    /// The header's Play/Pause button.
    pub fn play_or_pause(&mut self) {
        let Some(track) = &mut self.track else {
            return;
        };
        match track.state {
            TrackState::Playing => {
                track.state = TrackState::Paused {
                    at: self.player.position(),
                };
                self.player.stop();
            }
            TrackState::Paused { at } => self.start_playing(at),
        }
    }

    /// The slider is being dragged: show `to`, but do not move playback until it is let go.
    pub fn scrub(&mut self, to: Duration) {
        if let Some(track) = &mut self.track {
            track.scrubbing = Some(to);
        }
    }

    /// The slider was let go (or clicked) at `to`: playback continues from there, or starts from
    /// there on the next Play.
    pub fn seek(&mut self, to: Duration) {
        let Some(track) = &mut self.track else {
            return;
        };
        track.scrubbing = None;
        let to = track.duration.map_or(to, |duration| to.min(duration));
        match track.state {
            TrackState::Playing => self.start_playing(to),
            TrackState::Paused { .. } => track.state = TrackState::Paused { at: to },
        }
    }

    /// Whether a bounce is playing (the UI redraws often enough to move the slider).
    pub fn is_playing(&self) -> bool {
        self.track.as_ref().is_some_and(Track::playing)
    }

    /// Called every frame. A bounce that played to its end stops, and the next Play starts it over.
    /// A lost output device (headphones unplugged) stops it where it was, with a banner.
    pub(super) fn poll_player(&mut self) {
        let Some(track) = &mut self.track else {
            return;
        };
        if !track.playing() {
            return;
        }
        if let Some(error) = self.player.take_error() {
            track.state = TrackState::Paused {
                at: self.player.position(),
            };
            self.player.stop();
            self.problems.push(error_chain(&error));
        } else if self.player.finished() {
            track.state = TrackState::Paused { at: Duration::ZERO };
        }
    }

    /// After a rescan: the track's project may sit in a renamed or moved folder now. It is found by
    /// its ID, as the selection is, so the player stays with it.
    pub(super) fn follow_moved_track(&mut self) {
        let Some(track) = &mut self.track else {
            return;
        };
        let mut same_id = self
            .projects
            .iter()
            .filter(|project| project.id == track.project_id && project.issue.is_none());
        if let (Some(project), None) = (same_id.next(), same_id.next()) {
            track.project.clone_from(&project.path);
            track.project_name.clone_from(&project.name);
        }
    }

    /// Before its folder moves: a bounce of the project in `folder` that plays is paused, and Play
    /// continues it from the new folder. Returns whether it paused one.
    pub(super) fn pause_track_in(&mut self, folder: &Path) -> bool {
        let playing_here = self
            .track
            .as_ref()
            .is_some_and(|track| track.playing() && track.project == folder);
        if playing_here {
            self.play_or_pause();
        }
        playing_here
    }

    /// Where the slider is: being dragged, playing, or paused.
    pub(super) fn track_position(&self, track: &Track) -> Duration {
        match (track.scrubbing, track.state) {
            (Some(at), _) | (None, TrackState::Paused { at }) => at,
            (None, TrackState::Playing) => self.player.position(),
        }
    }

    /// Plays the track from `from`. A failure (file renamed, not audio, no output device) leaves it
    /// paused there and is shown in the problem banner.
    fn start_playing(&mut self, from: Duration) {
        let Some(track) = &mut self.track else {
            return;
        };
        match self.player.play(&track.path(), from) {
            Ok(duration) => {
                track.state = TrackState::Playing;
                track.duration = duration;
            }
            Err(error) => {
                track.state = TrackState::Paused { at: from };
                self.problems.push(error_chain(&error));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use jiff::tz::TimeZone;

    use super::*;
    use crate::app::{Adapters, PlayerView};
    use crate::domain::category::Category;
    use crate::testing::{FakePlayer, FakeScanner, FakeStore, adapters, found, layout, with_files};

    const A: &str = "/vault/__in_progress/a Project";
    const B: &str = "/vault/__in_progress/b Project";

    fn secs(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    /// Project `a` with bounces v1 and v2, project `b` with one; `a` selected. Files are 3:40 long.
    fn app() -> (App, FakePlayer) {
        let (app, player, _scanner) = app_and_vault();
        (app, player)
    }

    /// [`app`], with the vault the scanner reports, to change between refreshes.
    fn app_and_vault() -> (App, FakePlayer, FakeScanner) {
        let scanner = FakeScanner::default();
        scanner.0.borrow_mut().extend([
            with_files(
                found(1, "a Project", Category::InProgress, 0),
                &[],
                &["a v1.mp3", "a v2.mp3"],
            ),
            with_files(
                found(2, "b Project", Category::InProgress, 0),
                &[],
                &["b v1.mp3"],
            ),
        ]);
        let player = FakePlayer::default();
        player.duration.set(Some(secs(220)));
        let adapters = Adapters {
            player: Box::new(player.clone()),
            ..adapters(scanner.clone(), FakeStore::default())
        };
        let mut app = App::start(layout(), adapters, || Ok(None)).unwrap();
        app.select(A.into());
        (app, player, scanner)
    }

    fn plays(player: &FakePlayer) -> Vec<(PathBuf, Duration)> {
        player.plays.borrow().clone()
    }

    fn player_view(app: &App) -> PlayerView {
        app.view(&TimeZone::UTC).player.unwrap()
    }

    /// Which bounces of the selected project show Pause.
    fn stop_buttons(app: &App) -> Vec<String> {
        let detail = app.view(&TimeZone::UTC).detail.unwrap();
        detail
            .bounces
            .into_iter()
            .filter(|bounce| bounce.playing)
            .map(|bounce| bounce.file_name)
            .collect()
    }

    #[test]
    fn play_starts_the_bounce_from_the_beginning() {
        let (mut app, player) = app();
        app.play_or_pause_bounce("a v2.mp3");
        assert_eq!(
            plays(&player),
            [(PathBuf::from(A).join("a v2.mp3"), secs(0))]
        );
        assert_eq!(stop_buttons(&app), ["a v2.mp3"]);
        let view = player_view(&app);
        assert!(view.playing && view.in_selected_project, "{view:?}");
        assert_eq!(view.time, "0:00 / 3:40");
    }

    #[test]
    fn pause_keeps_the_position_and_play_continues_from_it() {
        let (mut app, player) = app();
        app.play_or_pause_bounce("a v2.mp3");
        player.position.set(secs(72));
        app.play_or_pause_bounce("a v2.mp3");
        assert!(!player.playing.get());
        assert_eq!(stop_buttons(&app), Vec::<String>::new());
        // The next frame must not mistake the paused player for one that reached the end.
        app.tick();
        assert_eq!(player_view(&app).time, "1:12 / 3:40");
        app.play_or_pause_bounce("a v2.mp3");
        assert_eq!(plays(&player).last().unwrap().1, secs(72));
    }

    #[test]
    fn another_bounce_starts_from_the_beginning() {
        let (mut app, player) = app();
        app.play_or_pause_bounce("a v2.mp3");
        player.position.set(secs(72));
        app.play_or_pause_bounce("a v1.mp3");
        assert_eq!(
            plays(&player).last().unwrap(),
            &(PathBuf::from(A).join("a v1.mp3"), secs(0))
        );
        assert_eq!(stop_buttons(&app), ["a v1.mp3"]);
    }

    #[test]
    fn seeking_while_paused_moves_where_play_starts() {
        let (mut app, player) = app();
        app.play_or_pause_bounce("a v2.mp3");
        app.play_or_pause();
        app.seek(secs(100));
        assert_eq!(plays(&player).len(), 1, "a paused player stays paused");
        assert_eq!(player_view(&app).time, "1:40 / 3:40");
        app.play_or_pause();
        assert_eq!(plays(&player).last().unwrap().1, secs(100));
    }

    #[test]
    fn seeking_while_playing_continues_from_there_within_the_file() {
        let (mut app, player) = app();
        app.play_or_pause_bounce("a v2.mp3");
        app.seek(secs(100));
        app.seek(secs(999));
        let starts: Vec<_> = plays(&player).into_iter().map(|(_, from)| from).collect();
        assert_eq!(starts, [secs(0), secs(100), secs(220)]);
    }

    #[test]
    fn dragging_the_slider_shows_the_position_and_moves_playback_when_let_go() {
        let (mut app, player) = app();
        app.play_or_pause_bounce("a v2.mp3");
        player.position.set(secs(5));
        app.scrub(secs(150));
        assert_eq!(player_view(&app).time, "2:30 / 3:40");
        assert_eq!(plays(&player).len(), 1, "no seek while dragging");
        app.seek(secs(150));
        assert_eq!(plays(&player).last().unwrap().1, secs(150));
        player.position.set(secs(151));
        assert_eq!(player_view(&app).time, "2:31 / 3:40");
    }

    #[test]
    fn a_bounce_that_ends_stops_and_plays_again_from_the_start() {
        let (mut app, player) = app();
        app.play_or_pause_bounce("a v2.mp3");
        player.position.set(secs(220));
        player.finished.set(true);
        app.tick();
        let view = player_view(&app);
        assert!(!view.playing, "{view:?}");
        assert_eq!(view.time, "0:00 / 3:40");
        app.play_or_pause();
        assert_eq!(plays(&player).last().unwrap().1, secs(0));
    }

    #[test]
    fn it_keeps_playing_in_another_project_and_stops_from_the_header() {
        let (mut app, player) = app();
        app.play_or_pause_bounce("a v2.mp3");
        app.select(B.into());
        let view = player_view(&app);
        assert!(view.playing && !view.in_selected_project, "{view:?}");
        assert_eq!(view.project_name, "a");
        assert_eq!(stop_buttons(&app), Vec::<String>::new());
        app.play_or_pause();
        assert!(!player_view(&app).playing);
        assert!(!player.playing.get());
    }

    #[test]
    fn the_player_follows_its_project_into_a_renamed_folder() {
        let (mut app, player, vault) = app_and_vault();
        app.play_or_pause_bounce("a v2.mp3");
        let renamed = with_files(
            found(1, "nebula Project", Category::InProgress, 0),
            &[],
            &["a v1.mp3", "a v2.mp3"],
        );
        vault.0.borrow_mut()[0] = renamed;
        app.refresh();
        assert_eq!(stop_buttons(&app), ["a v2.mp3"]);
        let view = player_view(&app);
        assert!(view.in_selected_project, "{view:?}");
        assert_eq!(view.project_name, "nebula");
        app.play_or_pause();
        app.play_or_pause();
        let renamed_folder = PathBuf::from("/vault/__in_progress/nebula Project");
        assert_eq!(
            plays(&player).last().unwrap().0,
            renamed_folder.join("a v2.mp3")
        );
    }

    #[test]
    fn a_lost_output_device_pauses_where_it_was_and_says_so() {
        let (mut app, player) = app();
        app.play_or_pause_bounce("a v2.mp3");
        player.position.set(secs(72));
        player.lose_device.set(true);
        app.tick();
        let view = app.view(&TimeZone::UTC);
        let shown = view.player.unwrap();
        assert!(!shown.playing, "{shown:?}");
        assert_eq!(shown.time, "1:12 / 3:40");
        assert_eq!(view.problems.len(), 1);
        assert!(
            view.problems[0].contains("audio output stopped"),
            "{:?}",
            view.problems
        );
        app.play_or_pause();
        assert_eq!(plays(&player).last().unwrap().1, secs(72));
    }

    #[test]
    fn a_bounce_that_cannot_play_is_reported_and_left_paused() {
        let (mut app, player) = app();
        player.fail.set(true);
        app.play_or_pause_bounce("a v2.mp3");
        let view = app.view(&TimeZone::UTC);
        assert!(!view.player.unwrap().playing);
        assert_eq!(view.problems.len(), 1);
        assert!(view.problems[0].contains("a v2.mp3"), "{:?}", view.problems);
    }

    #[test]
    fn times_are_minutes_and_seconds_with_hours_when_needed() {
        let (mut app, player) = app();
        for (length, position, time) in [
            (Some(secs(220)), secs(0), "0:00 / 3:40"),
            (Some(secs(3_725)), secs(61), "1:01 / 1:02:05"),
            (None, secs(9), "0:09"),
        ] {
            player.duration.set(length);
            app.play_or_pause_bounce("a v1.mp3");
            app.play_or_pause_bounce("a v2.mp3");
            player.position.set(position);
            assert_eq!(player_view(&app).time, time);
        }
    }
}
