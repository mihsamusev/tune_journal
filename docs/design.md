# tune_journal: MVP design

Status: draft, for review in a PR. Scope is the MVP; later work is listed in "After the MVP".

## 1. What it is

A desktop app over an Ableton project vault: a journal and coordinator built around a small
project browser. For each project it shows how long you have worked on it and when you last edited it.
It also tells you whether a versioned bounce exists, and keeps notes. You can move a project between
completion stages (moving its folder on disk), time a work session, open the `.als`, and play the latest
bounce.

It succeeds `ableton-timer` (Go CLI). It fixes these gaps: a session lost on Ctrl-C, no pause, a timer
that has to run to the end, and line-based prompts.

### Goals (MVP)

1. Map vault folders to three categories (**In progress**, **Done**, **Released**) and move a project
   between them, which moves its folder.
2. A per-project timer with start, pause and stop, and a running total of time spent.
3. Open a project's `.als` in Ableton, choosing one when the folder has several.
4. Detect bounces named by a global convention, show the latest version, and play it through the OS
   default player.
5. A sortable project list: name, category, time spent, last edited, latest bounce.
6. Free-text notes per project.

### Non-goals (MVP)

- Categories with different behaviour: they are folder mappings only.
- Syncing the timer with Ableton opening or closing a set. The timer is manual.
- A settings window: config is a JSON file.
- An in-app audio player, waveform or output-device choice.
- Watching the filesystem live: the app rescans on demand (see 5.1).
- Windows/Linux packaging. macOS is the target; code stays portable where that costs nothing.

## 2. The vault today

What the design must handle, from `~/Music/Ableton/Projects` (2026-12-03):

- Stage folders directly under the vault root: `__in_progress` (42 projects), `__done` (0),
  `__released` (12), plus `__raw_ideas`, `__mixes`, `__challenges`, `__sound_design`, `__to_be_deleted`,
  and some loose project folders.
- A project is a folder holding at least one top-level `.als` file (`Backup/` also has `.als` files,
  so only the top level counts). Ableton names it `<name> Project`.
- 123 projects already carry a `.ableton-timer-id` marker (a UUID) and have time recorded in
  `~/Library/Application Support/ableton-timer/store.json` (`{version: 2, projects: {uuid: {path,
  secondsSpent, deleted}}}`).
- Some projects hold several `.als` files (up to 7).
- Bounces sit in the project folder with mixed naming: `orc clouds v5.mp3`, `orc clouds (wip v3).mp3`,
  `poka (v1 master).mp3`, `last 2 neurons 27-05-25 v4.mp3`, `orc clouds 1.mp3`. The bounce name does not
  always match the folder name (`baby_cant_u_hear Project/mixanite - cant u v1.mp3`).

## 3. Concepts

| Concept | Definition |
|---|---|
| **Vault root** | The folder holding the stage folders. One per config. |
| **Category** | `InProgress`, `Done` or `Released`. Each maps to one or more stage folders. |
| **Stage folder** | A direct child of the vault root, listed under exactly one category. |
| **Project** | A direct child folder of a stage folder with at least one top-level `.als`. |
| **Project ID** | UUID in the project's `.ableton-timer-id` file (same marker as `ableton-timer`). Created on first scan if missing. The ID, not the path, is the identity: time follows the folder when it moves. |
| **Set** | A top-level `.als` file in a project. |
| **Bounce** | A top-level audio file in a project whose name matches a bounce pattern. It carries a version number. |
| **Interval** | A closed span of worked time (`start`, `end`) on one project. |
| **Total time** | Time imported from `ableton-timer` plus the sum of intervals, plus the running span if a timer is running. |
| **Last edited** | Newest modification time among the project's sets. |

## 4. Configuration

`~/Library/Application Support/tune_journal/config.json`, created with defaults on first run and
edited by hand in the MVP:

```json
{
  "version": 1,
  "vault_root": "~/Music/Ableton/Projects",
  "categories": {
    "in_progress": ["__in_progress", "__raw_ideas", "__challenges", "__sound_design", "__mixes"],
    "done": ["__done"],
    "released": ["__released"]
  },
  "bounce_patterns": ["{name} v{version}.mp3"],
  "legacy_store": "~/Library/Application Support/ableton-timer/store.json"
}
```

- Stage folders are relative to `vault_root`. **Moving a project into a category targets its first
  folder.** Folders not listed (e.g. `__to_be_deleted`, loose projects) are not scanned.
- Validation, parsed into domain types at load (T3): every category has at least one folder, no folder
  appears twice, each folder exists, each pattern parses. An invalid config shows an error screen that
  names the file and the problem. The app does not fall back silently.
- `legacy_store` is optional; see 6.3.

### Bounce patterns

A pattern is literal text with two placeholders, matched case-insensitively against the whole file
name:

- `{version}`: one or more digits, parsed as a number. Required, exactly once.
- `{name}`: any non-empty text. Optional, at most once. It is not compared with the project name,
  because bounce names drift from folder names.

`bounce_patterns` is a list, so older conventions can be added (`{name} (wip v{version}).mp3`). One
pattern stays the default convention. A file matching no pattern is not a bounce. The **latest bounce**
is the highest version, with ties broken by newer mtime. Parsing patterns is a pure domain function. No
regex crate: the template language is small enough to parse by hand and to test with proptest.

## 5. User interface

One window (egui/eframe). Left: the project list. Right: details of the selected project.

```
┌───────────────────────────────────────────────────────────────────────────────────────┐
│ [All] [In progress 42] [Done 0] [Released 12]     filter: ____      ⟳   ● orc clouds 00:41 ❚❚ ■ │
├──────────────────────────────────────────────┬────────────────────────────────────────┤
│ Name ▾          Category   Time   Last edited  Bounce │ orc clouds                 In progress │
│ orc clouds      In prog.  12:40  03.12.26 14:02  v5   │ Time  12:40   [▶ Start] [❚❚] [■ Stop] │
│ last 2 neurons  In prog.  04:15  27.05.26 21:10  v4   │ Move to: [Done] [Released]            │
│ summoner        Released  31:02  11.11.26 09:30  —    │ Sets:    orc clouds.als  03.12 [Open] │
│ …                                                      │          orc clouds 2.als 01.12 [Open] │
│                                                        │ Bounces: v5 orc clouds v5.mp3 [▶ Play] │
│                                                        │ Notes:  ┌──────────────────────────┐ │
│ 54 projects · 312:10 total                             │         │ bass too loud in drop…   │ │
└──────────────────────────────────────────────┴────────────────────────────────────────┘
```

- **List.** Click a column header to sort by it; the default is last edited, newest first (as in
  `ableton-timer`). Category tabs filter the list, and the text box filters by name. The display name
  is the folder name without its trailing ` Project`. The footer shows the count and total time of the
  visible rows. Rows with no bounce show `—`.
- **Timer.** At most one timer is active, app-wide. Its project, elapsed total and controls stay in the
  header, so it remains visible while you browse. Start on another project while one runs: the running
  one is stopped first (its time is saved) and a toast says so.
- **Sets.** Newest first. If there is exactly one set, the detail header also gets an `Open in Ableton`
  button.
- **Bounces.** All matching files, highest version first. Play hands the file to the OS default
  application.
- **Move to.** One button per other category. Disabled, with a tooltip saying why, while the project's
  timer is active.
- **Notes.** A multi-line editor. Saved after typing stops for 1 s, when the selection changes, and on
  quit.
- **Errors** (move refused, file vanished, duplicate ID) appear as a dismissible banner that names the
  path. They never panic and never close the app.

### 5.1 Refresh

The app scans at startup, when its window gains focus, after its own moves, and on ⟳. That covers
renames and new projects made in Finder or Ableton without a file watcher.

## 6. Data

### 6.1 Journal store

`~/Library/Application Support/tune_journal/journal.json`, written atomically (temp file, fsync, rename;
E5):

```json
{
  "version": 1,
  "projects": {
    "3f2a…": {
      "last_path": "/Users/…/__in_progress/orc clouds Project",
      "imported_seconds": 41820,
      "intervals": [{ "start": "2026-12-03T13:02:11Z", "end": "2026-12-03T13:43:50Z" }]
    }
  },
  "timer": { "project": "3f2a…", "state": "running", "since": "2026-12-03T14:01:00Z", "heartbeat": "2026-12-03T14:05:00Z" }
}
```

- Intervals rather than a bare total, so time history and per-day stats are possible later without a
  migration. They are cheap: about one interval per pause.
- `last_path` is kept for projects no longer found, so their time is not lost when a folder leaves the
  scanned stage folders.
- `timer` is absent when idle. Otherwise it is either `paused` (just `project`) or `running` (`since`,
  `heartbeat`).
- Timestamps are UTC (RFC 3339) via `jiff`.

### 6.2 Timer state machine (domain, pure)

```
Idle ──start(p)──▶ Running{p, since}
Running ──pause──▶ Paused{p}           closes interval [since, now]
Paused ──resume──▶ Running{p, now}
Running|Paused ──stop──▶ Idle          closes the open interval, if any
```

- Every transition is saved immediately. While running, the app saves a `heartbeat` every 60 s.
- **Crash recovery.** If startup finds a `running` timer, the app closes the interval at `heartbeat`
  and leaves the timer `Paused`. A banner says how much time was kept, so a crash loses at most 60 s.
  This replaces `ableton-timer`'s "Ctrl-C loses the whole session".
- The clock is injected (`Clock` trait, S3), so the state machine and recovery are unit-tested with a
  fake clock.

### 6.3 Importing `ableton-timer` data

The first run with no `journal.json` reads `legacy_store` (read-only, never modified). It copies each
project's `secondsSpent` into `imported_seconds` and its `path` into `last_path`, including projects not
currently found. The `.ableton-timer-id` markers are reused, so no project gets a new identity. After
the import, time recorded in `ableton-timer` no longer reaches tune_journal. The README says to retire
the old tool.

### 6.4 Notes

Notes live in `<project>/tune_journal.md`, a plain Markdown file in the project folder. It travels with
the project, is readable without the app, and survives loss of `journal.json`. The file is created only
when the first note is saved. It is written atomically through the store adapter.

### 6.5 Single instance

Two running copies would overwrite each other's journal. On start the app takes an exclusive lock on
`tune_journal/lock`. If the lock is held, it shows "already running" and exits.

## 7. Filesystem operations

| Operation | Behaviour |
|---|---|
| **Scan** | For each configured stage folder, read its direct child directories. Keep those with a top-level `.als`. Read or create the marker. Collect sets (name, mtime) and bounces. Two folders with the same ID (a copied project) are both shown with an error badge and excluded from timer and move until one marker is deleted. Unlike `ableton-timer`, the whole scan does not abort. |
| **Move** | `rename(project, target_stage/<folder name>)`. Refused if the destination exists, if the project's timer is active, or across volumes (`EXDEV`: no copy and delete in the MVP). Updates `last_path`, then rescans. Ableton keeps an open set's old path, so a toast suggests closing the set in Ableton first. The app cannot detect whether the set is open. |
| **Open set** | `open <file.als>` (default app, i.e. Ableton). |
| **Play bounce** | `open <file.mp3>` (default player). |
| **Reveal** | `open -R <folder>` (Finder). |

Launching goes through the `open` crate behind a `Launcher` trait, so tests record calls instead of
opening apps.

## 8. Architecture

The rust guidelines' layering (S1–S3) maps to:

```
src/
  main.rs          parse args (--config path), load config, wire adapters, run eframe (≤ 60 lines)
  lib.rs
  domain/          pure: no I/O, no clock
    ids.rs         ProjectId, Seconds
    category.rs    Category, stage-folder mapping, config validation
    bounce.rs      BouncePattern parse + match, latest-bounce selection
    timer.rs       Timer state machine, intervals, crash recovery
    project.rs     Project, totals, sorting and filtering for the list
  store/           persistence adapters (the only writers, E5)
    journal.rs     JournalStore trait + JSON adapter, atomic write
    legacy.rs      ableton-timer store.json reader
    config.rs      config load / default creation
    notes.rs       notes read/write
  vault/           filesystem adapter: VaultScanner trait, scan, markers, move
  launch.rs        Launcher trait + `open` adapter
  clock.rs         Clock trait + system clock adapter
  app/             controller: holds state, turns UI commands into domain calls and adapter
                   calls, builds a view model. No egui types.
  ui/              egui widgets that render the view model and emit commands
```

The `app` controller has no egui dependency. Each user action becomes a command (`Start(id)`,
`Move(id, Category)`, …) applied to the state with fake adapters. That is where most behaviour tests
live. `ui/` stays thin, with a few `egui_kittest` snapshot tests of the list and detail panes (X6).

### Dependencies

| Crate | Why |
|---|---|
| `eframe` / `egui` | GUI (pure Rust, single binary, fast to iterate) |
| `serde`, `serde_json` | config, journal, legacy store |
| `uuid` | project IDs (parse and create markers) |
| `jiff` | timestamps and local-time display |
| `thiserror`, `anyhow` | typed library errors, binary errors (E2) |
| `dirs` | Application Support path |
| `open` | launch files with the default app |
| `fs4` | lock file for single instance |
| dev: `tempfile`, `proptest`, `insta`, `egui_kittest` | tests (X3, X5, X6) |

## 9. Testing focus

- **Timer:** every transition, the pause/resume sum, crash recovery at heartbeat, starting a second
  project stops the first. Proptest: total time equals the sum of intervals for any command sequence.
- **Store:** save then load is identity (proptest). An interrupted write leaves the old file intact.
  The legacy import keeps every project's seconds.
- **Bounce patterns:** parse errors (no `{version}`, two `{name}`), matching table, latest-version
  choice. Proptest: rendering a pattern with any name and version then matching it returns that version.
- **Vault (tempdir):** scan finds top-level `.als` only, a marker is created once, a duplicate ID is
  flagged, a move is refused on collision and while the timer is active, and time follows a moved project.
- **Config:** each validation error names the file and the field.

## 10. Milestones (one PR each)

1. **Skeleton and read-only list:** config, scan, legacy import, journal store, sortable/filterable list.
2. **Timer:** state machine, persistence, heartbeat, crash recovery, header controls.
3. **Sets and bounces:** set picker and open, bounce patterns, play, reveal in Finder.
4. **Move between categories.**
5. **Notes.**

## 11. After the MVP

- Settings window to edit the config.
- In-app player (`rodio`) with output-device choice, waveform, and A/B between bounce versions.
- Categories with behaviour: a release checklist per project (mastered, artwork, metadata, uploaded),
  with readiness shown in the list.
- Time history: per-day and per-week charts, sessions per project, editing or deleting intervals.
- Colour thresholds by total time (as in `ableton-timer`'s config).
- A filesystem watcher instead of rescanning on focus. Cross-volume moves.
- Detecting whether Ableton has the set open, to warn before a move or to suggest starting the timer.

## 12. Open questions

1. **"Replay through default OS device":** this design reads it as "hand the file to the OS default
   player" for the MVP, and "in-app player with device choice" later. If the MVP should instead play
   inside the app through the default output device, milestone 3 adds `rodio` and a stop button.
2. Should Stop ask for a short session note (appended to `tune_journal.md` with the date), making the
   journal a log of sessions as well as free notes?
3. The default `in_progress` mapping above groups `__raw_ideas`, `__challenges`, `__sound_design` and
   `__mixes` with `__in_progress`. Adjust as needed.
