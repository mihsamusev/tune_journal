# tune_journal

A macOS journal for your Ableton Live projects: time spent, bounces, notes and stages, in one
window.

## Install

On a Mac with Apple Silicon, in Terminal:

```sh
curl -fsSL https://github.com/mihsamusev/tune_journal/releases/latest/download/install.sh | sh
```

It puts `tune_journal.app` in Applications. The first start asks for your vault folder and offers
to create the stage folders.

- **Update:** run the same command; it replaces the app wherever it is installed.
- **Uninstall:** delete the app. Your journal and settings stay in
  `~/Library/Application Support/tune_journal`, your notes in the project folders.

## From source

Needs [Rust](https://rustup.rs) (the pinned toolchain installs itself).

```sh
git clone https://github.com/mihsamusev/tune_journal && cd tune_journal
./run.sh                    # first build takes a few minutes
```

To try it on a copy of your vault, run `./run.sh --config <copy>/config.json`; the journal sits next
to that config. A release is cut by pushing a tag `vX.Y.Z` matching Cargo.toml's version.

## Features

The pictures come from the app's test suite (made-up projects) and are regenerated with it.

**Overview.** The app opens on a grid of the last 52 weeks, a square per day, greener the more
music you made; hover a day for its time per project.
![The Overview](tests/snapshots/overview_with_a_day_hovered.png)

**Projects by stage.** Sort by any column, filter by name or label, see the latest bounce and its
duration at a glance.
![The list](tests/snapshots/list_without_selection.png)

**Timer.** Start, pause and stop per project, from the header or the detail pane. Quitting pauses
it.
![Timer running](tests/snapshots/timer_running.png)

**Player.** Play any bounce in the app, scrub with the slider.
![A bounce playing](tests/snapshots/bounce_playing.png)

**Notes.** A Markdown note per project with headings, lists and tickable checkboxes, saved as you type.
![A note](tests/snapshots/note_preview.png)

**Live check.** Shows which set Live has open; moving or renaming that project is refused, so sample
references never break.
![Live running](tests/snapshots/live_running_with_the_project_loaded.png)

**Move and rename.** Move a project to another stage (Raw ideas, In progress, Done, Released), or
rename its folder, from the detail pane; a taken name is refused.
![Renaming](tests/snapshots/renaming_to_a_taken_name.png)

**Labels.** Group projects into releases: make, rename and delete labels in Labels mode, order each
label's tracklist and see its total duration, keep a note on the release, and give a project its
label from the detail pane.
![Labels mode](tests/snapshots/labels_mode_with_a_label_selected.png)

**Settings.** A form on first run and from the header: vault, stage folders and bounce name
patterns.
![First run](tests/snapshots/settings_on_first_run.png)

**Shortcuts.** Shown in the footer.

| Key | Does |
|---|---|
| Space | Play/pause the selected row's latest bounce |
| ↑ ↓ | Select the previous/next project (or label, in Labels mode) |
| ← → | Seek 5 s back/forward |
| ⌘E | Switch the note between Edit and Preview |
| Esc | Leave a text field |

Design and decisions: [docs/design.md](docs/design.md).
