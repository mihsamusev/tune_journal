# tune_journal

A macOS journal for your Ableton Live projects: time spent, bounces, notes and stages, in one
window. It succeeds [ableton-timer](docs/design.md#1-what-it-is).

## TL;DR

Needs [Rust](https://rustup.rs) (the pinned toolchain installs itself).

```sh
git clone https://github.com/mihsamusev/tune_journal && cd tune_journal
./run.sh                    # first build takes a few minutes
```

The first start asks for your vault folder and offers to create the stage folders. To try it on a
copy, run `./run.sh --config <copy>/config.json`; the journal sits next to that config.

## Features

The pictures come from the app's test suite (made-up projects) and are regenerated with it.

**Projects by stage.** Sort by any column, filter by name, see the latest bounce at a glance.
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

**Move and rename.** Move a project to another stage, or rename its folder, from the detail pane;
a taken name is refused.
![Renaming](tests/snapshots/renaming_to_a_taken_name.png)

**Settings.** A form on first run and from the header: vault, stage folders, bounce name patterns,
and a one-time import from ableton-timer.
![First run](tests/snapshots/settings_on_first_run.png)

**Shortcuts.** Shown in the footer.

| Key | Does |
|---|---|
| Space | Play/pause the selected row's latest bounce |
| ↑ ↓ | Select the previous/next project |
| ← → | Seek 5 s back/forward |
| ⌘E | Switch the note between Edit and Preview |
| Esc | Leave a text field |

Design and decisions: [docs/design.md](docs/design.md).
