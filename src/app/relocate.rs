//! Moving the selected project to another category, and renaming its folder (design 7). Both are
//! one folder rename: Live is checked again, the note saved and the player paused first, and the
//! rescan after it lets the selection, note, player and journal follow the project by ID.

use std::path::Path;

use super::notes::OpenNote;
use super::{App, DetailView, RenameView, error_chain};
use crate::domain::category::Category;
use crate::domain::live::{LiveStatus, OpenInLive};
use crate::domain::project::Project;
use crate::domain::relocate::{Refusal, editable_name, moved_folder, refusal, renamed_folder};
use crate::vault::MoveError;

/// The selected project's name being edited.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Renaming {
    /// What is in the field.
    text: String,
    /// Why the last Enter did not rename it.
    problem: Option<String>,
}

impl App {
    /// A "Move to" button: moves the selected project into `category`'s first stage folder. A
    /// refusal or failure is shown in the problem banner.
    pub fn move_selected_to(&mut self, category: Category) {
        let Some(project) = self.selected_project() else {
            return;
        };
        let Some(to) = moved_folder(project, category, &self.layout) else {
            return;
        };
        let name = project.name.clone();
        if let Err(reason) = self.relocate_selected(&to) {
            self.problems
                .push(format!("Cannot move {name} to {category}: {reason}"));
        }
    }

    /// The Rename icon: the name becomes editable, starting from the current one.
    pub fn start_renaming(&mut self) {
        if let Some(project) = self.selected_project() {
            self.renaming = Some(Renaming {
                text: editable_name(project),
                problem: None,
            });
        }
    }

    /// The name field changed.
    pub fn edit_name(&mut self, text: String) {
        if let Some(renaming) = &mut self.renaming {
            renaming.text = text;
            renaming.problem = None;
        }
    }

    /// Escape, or a click elsewhere: the name stays as it was.
    pub fn cancel_renaming(&mut self) {
        self.renaming = None;
    }

    /// Enter: renames the selected project's folder to the typed name. If it cannot, the field
    /// stays open with the reason under it. An unchanged name just closes the field.
    pub fn confirm_rename(&mut self) {
        let (Some(renaming), Some(project)) = (&self.renaming, self.selected_project()) else {
            self.renaming = None;
            return;
        };
        let renamed = match renamed_folder(project, &renaming.text) {
            _ if renaming.text == editable_name(project) => Ok(()),
            Ok(to) if to == project.path => Ok(()),
            Ok(to) => self.relocate_selected(&to),
            Err(error) => Err(error.to_string()),
        };
        match renamed {
            Ok(()) => self.renaming = None,
            Err(reason) => {
                if let Some(renaming) = &mut self.renaming {
                    renaming.problem = Some(reason);
                }
            }
        }
    }

    /// Fills in what the detail pane shows for moving and renaming `project`.
    pub(super) fn relocation_view(&self, project: &Project, detail: &mut DetailView) {
        detail.move_to = Category::ALL
            .into_iter()
            .filter(|category| moved_folder(project, *category, &self.layout).is_some())
            .collect();
        detail.relocation_refused = self.refusal_reason(project);
        detail.rename = self.renaming.as_ref().map(|renaming| {
            let renamed = renamed_folder(project, &renaming.text);
            RenameView {
                text: renaming.text.clone(),
                folder: renamed.as_ref().ok().and_then(|to| {
                    let name = to.file_name()?;
                    Some(name.to_string_lossy().into_owned())
                }),
                problem: renaming
                    .problem
                    .clone()
                    .or_else(|| renamed.err().map(|error| error.to_string())),
            }
        });
    }

    /// Why `project` cannot be moved or renamed now, as of the last check of Live.
    fn refusal_reason(&self, project: &Project) -> Option<String> {
        let reason = match refusal(project, &self.live, self.journal.timer())? {
            Refusal::Copied(_) => {
                super::COPIED_PROJECT.to_owned()
            }
            Refusal::TimerActive => "Its timer is on. Stop it first.".to_owned(),
            Refusal::OpenInLive(OpenInLive::Loaded) => {
                "Live has its set loaded. Quit Live first.".to_owned()
            }
            Refusal::OpenInLive(OpenInLive::SavedSinceStart) => {
                "One of its sets was saved since Live started, so Live may still have it. Quit Live first."
                    .to_owned()
            }
            Refusal::OpenInLive(OpenInLive::Unknown) => match &self.live {
                LiveStatus::Unknown(reason) => {
                    format!("Live may have it open ({reason}). Quit Live first.")
                }
                _ => "Live may have it open: its log has no start time. Quit Live first."
                    .to_owned(),
            },
        };
        Some(reason)
    }

    /// Renames the selected project's folder to `to`: checks Live again, saves the note, pauses a
    /// bounce of it that plays, renames, rescans. Returns why it did not.
    fn relocate_selected(&mut self, to: &Path) -> Result<(), String> {
        self.check_live();
        let Some(project) = self.selected_project() else {
            return Err("it is no longer in the vault.".to_owned());
        };
        if let Some(reason) = self.refusal_reason(project) {
            return Err(reason);
        }
        let from = project.path.clone();
        self.save_note_now();
        if self.note.as_ref().is_some_and(OpenNote::holds_unsaved_text) {
            return Err("its note could not be saved; see the note.".to_owned());
        }
        let paused = self.pause_track_in(&from);
        if let Err(error) = self.mover.move_folder(&from, to) {
            if paused {
                // Nothing moved: carry on where it was.
                self.play_or_pause();
            }
            return Err(match error {
                MoveError::Exists(path) => already_there(&path),
                error => error_chain(&error),
            });
        }
        self.refresh();
        Ok(())
    }
}

/// "There is already …" for a destination that exists, naming it and its folder, short enough for the
/// detail pane.
fn already_there(path: &Path) -> String {
    let name = |path: Option<&Path>| {
        path.and_then(Path::file_name)
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
    };
    format!(
        "There is already a \"{}\" in {}.",
        name(Some(path)),
        name(path.parent())
    )
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use jiff::tz::TimeZone;

    use super::*;
    use crate::app::{Adapters, DetailView};
    use crate::domain::live::LiveLog;
    use crate::testing::{
        FakeLive, FakeMover, FakePlayer, FakeStore, adapters, found, id, layout, with_files,
    };

    const A: &str = "/vault/__in_progress/a Project";
    const A_DONE: &str = "/vault/__done/a Project";
    const B: &str = "/vault/__in_progress/b Project";

    /// Everything a move touches, to look at after it.
    struct Fixture {
        app: App,
        mover: FakeMover,
        live: FakeLive,
        player: FakePlayer,
        store: FakeStore,
    }

    /// Projects `a` (bounce v1) and `b` (bounce v1) in progress, `a` selected, Live not running.
    fn fixture() -> Fixture {
        let mover = FakeMover::default();
        mover.vault.0.borrow_mut().extend([
            with_files(
                found(1, "a Project", Category::InProgress, 0),
                &[],
                &["a v1.mp3"],
            ),
            with_files(
                found(2, "b Project", Category::InProgress, 0),
                &[],
                &["b v1.mp3"],
            ),
        ]);
        let (live, player, store) = (
            FakeLive::default(),
            FakePlayer::default(),
            FakeStore::default(),
        );
        let adapters = Adapters {
            notes: Box::new(mover.notes.clone()),
            live: Box::new(live.clone()),
            player: Box::new(player.clone()),
            mover: Box::new(mover.clone()),
            ..adapters(mover.vault.clone(), store.clone())
        };
        let mut app = App::start(layout(), adapters).unwrap();
        app.show_mode(crate::app::Mode::Projects);
        app.select(A.into());
        Fixture {
            app,
            mover,
            live,
            player,
            store,
        }
    }

    fn detail(app: &App) -> DetailView {
        app.view(&TimeZone::UTC).detail.unwrap()
    }

    fn moves(mover: &FakeMover) -> Vec<(PathBuf, PathBuf)> {
        mover.moves.borrow().clone()
    }

    fn problems(app: &App) -> Vec<String> {
        app.view(&TimeZone::UTC).problems
    }

    fn live_has_a_loaded(live: &FakeLive) {
        *live.status.borrow_mut() = LiveStatus::Running(LiveLog {
            started: None,
            loaded_set: Some(PathBuf::from(A).join("a.als")),
        });
    }

    #[test]
    fn a_project_can_move_to_each_other_category() {
        let Fixture { app, .. } = fixture();
        assert_eq!(
            detail(&app).move_to,
            [Category::RawIdeas, Category::Done, Category::Released]
        );
    }

    #[test]
    fn a_moved_project_stays_selected_in_its_new_category() {
        let Fixture { mut app, mover, .. } = fixture();
        app.move_selected_to(Category::Done);
        assert_eq!(moves(&mover), [(PathBuf::from(A), PathBuf::from(A_DONE))]);
        let detail = detail(&app);
        assert_eq!(
            (detail.name.as_str(), detail.category, detail.path.as_str()),
            ("a", "Done", A_DONE)
        );
    }

    #[test]
    fn time_follows_a_moved_project() {
        let Fixture { mut app, store, .. } = fixture();
        app.move_selected_to(Category::Done);
        let saved = store.saved.borrow().clone().unwrap();
        assert_eq!(
            saved.record(id(1)).unwrap().last_path,
            PathBuf::from(A_DONE)
        );
    }

    #[test]
    fn live_is_checked_again_when_move_is_pressed() {
        let Fixture {
            mut app,
            mover,
            live,
            ..
        } = fixture();
        live_has_a_loaded(&live);
        app.move_selected_to(Category::Done);
        assert_eq!(moves(&mover), []);
        assert_eq!(
            problems(&app),
            ["Cannot move a to Done: Live has its set loaded. Quit Live first."]
        );
    }

    #[test]
    fn moving_and_renaming_are_disabled_with_the_reason_while_live_has_the_project() {
        let Fixture { mut app, live, .. } = fixture();
        live_has_a_loaded(&live);
        app.refresh();
        assert_eq!(
            detail(&app).relocation_refused.as_deref(),
            Some("Live has its set loaded. Quit Live first.")
        );
    }

    #[test]
    fn a_copied_project_is_not_moved() {
        let Fixture { mut app, mover, .. } = fixture();
        mover.vault.0.borrow_mut()[1].id = id(1);
        app.refresh();
        app.move_selected_to(Category::Done);
        assert_eq!(moves(&mover), []);
    }

    #[test]
    fn the_note_is_saved_before_the_move_and_moves_with_the_folder() {
        let Fixture { mut app, mover, .. } = fixture();
        app.edit_note("bass too loud".to_owned());
        app.move_selected_to(Category::Done);
        assert_eq!(mover.notes.get(A_DONE).as_deref(), Some("bass too loud"));
        assert_eq!(detail(&app).note.text, "bass too loud");
    }

    #[test]
    fn a_note_that_cannot_be_saved_stops_the_move() {
        let Fixture { mut app, mover, .. } = fixture();
        mover.notes.fail_writes.set(true);
        app.edit_note("bass too loud".to_owned());
        app.move_selected_to(Category::Done);
        assert_eq!(moves(&mover), []);
        assert_eq!(
            problems(&app),
            ["Cannot move a to Done: its note could not be saved; see the note."]
        );
    }

    #[test]
    fn a_bounce_of_the_moved_project_pauses_and_continues_from_the_new_folder() {
        let Fixture {
            mut app, player, ..
        } = fixture();
        app.play_or_pause_bounce("a v1.mp3");
        player.position.set(std::time::Duration::from_secs(30));
        app.move_selected_to(Category::Done);
        assert!(!player.playing.get(), "paused");
        app.play_or_pause();
        assert_eq!(
            player.plays.borrow().last().cloned(),
            Some((
                PathBuf::from(A_DONE).join("a v1.mp3"),
                std::time::Duration::from_secs(30)
            ))
        );
    }

    #[test]
    fn a_bounce_plays_on_when_the_move_fails() {
        let Fixture {
            mut app,
            mover,
            player,
            ..
        } = fixture();
        app.play_or_pause_bounce("a v1.mp3");
        mover.fail.set(true);
        app.move_selected_to(Category::Done);
        assert!(player.playing.get(), "still playing");
    }

    #[test]
    fn a_bounce_of_another_project_keeps_playing() {
        let Fixture {
            mut app, player, ..
        } = fixture();
        app.select(B.into());
        app.play_or_pause_bounce("b v1.mp3");
        app.select(A.into());
        app.move_selected_to(Category::Done);
        assert!(player.playing.get(), "still playing");
    }

    #[test]
    fn a_failed_move_is_shown_and_changes_nothing() {
        let Fixture { mut app, mover, .. } = fixture();
        mover.fail.set(true);
        app.move_selected_to(Category::Done);
        assert_eq!(
            problems(&app),
            ["Cannot move a to Done: cannot move it to /vault/__done/a Project: disk ejected"]
        );
        assert_eq!(detail(&app).path, A);
    }

    fn rename_to(app: &mut App, name: &str) {
        app.start_renaming();
        app.edit_name(name.to_owned());
        app.confirm_rename();
    }

    #[test]
    fn renaming_starts_from_the_current_name_and_shows_the_folder_it_will_get() {
        let Fixture { mut app, .. } = fixture();
        app.start_renaming();
        assert_eq!(
            detail(&app).rename,
            Some(RenameView {
                text: "a".to_owned(),
                folder: Some("a Project".to_owned()),
                problem: None,
            })
        );
    }

    #[test]
    fn a_renamed_project_keeps_its_suffix_and_stays_selected() {
        let Fixture { mut app, mover, .. } = fixture();
        rename_to(&mut app, "aa");
        let renamed = PathBuf::from("/vault/__in_progress/aa Project");
        assert_eq!(moves(&mover), [(PathBuf::from(A), renamed)]);
        let detail = detail(&app);
        assert_eq!((detail.name.as_str(), detail.rename), ("aa", None));
    }

    #[test]
    fn a_name_that_cannot_be_used_keeps_the_field_open_with_the_reason() {
        let cases = [
            ("b", "There is already a \"b Project\" in __in_progress."),
            ("", "The name is empty."),
        ];
        for (name, reason) in cases {
            let Fixture { mut app, mover, .. } = fixture();
            rename_to(&mut app, name);
            assert_eq!(moves(&mover), [], "{name:?}");
            let rename = detail(&app).rename.unwrap();
            assert_eq!(rename.problem.as_deref(), Some(reason), "{name:?}");
        }
    }

    #[test]
    fn an_unchanged_name_or_cancelling_renames_nothing() {
        let finish: [fn(&mut App); 2] = [App::confirm_rename, App::cancel_renaming];
        for finish in finish {
            let Fixture { mut app, mover, .. } = fixture();
            app.start_renaming();
            finish(&mut app);
            assert_eq!((moves(&mover), detail(&app).rename), (vec![], None));
        }
    }

    #[test]
    fn enter_on_an_unchanged_name_keeps_spaces_in_the_folder_name() {
        for folder in [" a Project", "a  Project", "a Project "] {
            let Fixture { mut app, mover, .. } = fixture();
            mover.vault.0.borrow_mut()[0] = found(1, folder, Category::InProgress, 0);
            app.refresh();
            app.select(PathBuf::from("/vault/__in_progress").join(folder));
            app.start_renaming();
            app.confirm_rename();
            assert_eq!(moves(&mover), [], "{folder:?}");
        }
    }

    #[test]
    fn selecting_another_project_ends_renaming() {
        let Fixture { mut app, .. } = fixture();
        app.start_renaming();
        app.select(B.into());
        app.select(A.into());
        assert_eq!(detail(&app).rename, None);
    }
}
