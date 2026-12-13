# tune_journal: MVP design

Status: the MVP is built (milestones in 10), with the additions listed there. Later work is in
"After the MVP".

## 1. What it is

A desktop app over an Ableton project vault: a journal and coordinator built around a small
project browser. For each project it shows how long you have worked on it and when you last edited it.
It also tells you whether a versioned bounce exists, and keeps notes. You can move a project between
completion stages (moving its folder on disk), time a work session, open the `.als`, and play its
bounces inside the app.

The timer is built so a session is never lost: it pauses, stops at any moment, and a crash costs at
most a minute.

### Goals (MVP)

1. Map vault folders to four categories (**Raw ideas**, **In progress**, **Done**, **Released**) and
   move a project
   between them, which moves its folder.
2. A per-project timer with start, pause and stop, and a running total of time spent.
3. Open a project's `.als` in Ableton, choosing one when the folder has several.
4. Detect bounces named by a global convention, show the latest version, and play any bounce in the
   app through the default output device, with play/stop and a position slider.
5. A sortable project list: name, category, time spent, last edited, latest bounce.
6. Free-text notes per project.

### Non-goals (MVP)

- Categories with different behaviour: they are folder mappings only.
- Syncing the timer with Ableton opening or closing a set. The timer is manual.
- Choosing an output device, waveforms, A/B comparison of versions.
- Session notes on Stop: notes are free text only.
- Watching the filesystem live: the app rescans on demand (see 5.1).
- Windows/Linux packaging, Intel Macs, notarization. macOS on Apple Silicon is the target; code
  stays portable where that costs nothing.

## 2. The vault today

What the design must handle, from `~/Music/Ableton/Projects` (2026-12-03):

- Stage folders directly under the vault root: `__in_progress` (42 projects), `__done` (0),
  `__released` (12), and `__raw_ideas`, listed under In progress until Raw ideas became its own
  category.
- A project is a folder holding at least one top-level `.als` file (`Backup/` also has `.als` files,
  so only the top level counts). Ableton names it `<name> Project`.
- 123 projects already carry an ID marker (a UUID) and time recorded before this app, kept as a
  total per project (6.3).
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
| **Project ID** | UUID in the project's `.tune_journal-id` file. Created on first scan if missing; a marker still under its earlier name is renamed, keeping the ID. The ID, not the path, is the identity: time follows the folder when it moves. |
| **Set** | A top-level `.als` file in a project. |
| **Bounce** | A top-level audio file in a project whose name matches a bounce pattern. It carries a version number. |
| **Interval** | A closed span of worked time (`start`, `end`) on one project. |
| **Total time** | Earlier time (6.3) plus the sum of intervals, plus the running span if a timer is running. |
| **Last edited** | Newest modification time among the project's sets. |
| **Label** | A named group of projects that loosely stands for one release (a single, an EP, an album). It has its own ID and an ordered list of projects, its tracklist. A project is on at most one label. |

## 4. Configuration

`~/Library/Application Support/tune_journal/config.json`, written by the settings window (4.1) on
first run, and edited there or by hand afterwards:

```json
{
  "version": 1,
  "vault_root": "~/Music/Ableton/Projects",
  "categories": {
    "raw_ideas": ["__raw_ideas"],
    "in_progress": ["__in_progress"],
    "done": ["__done"],
    "released": ["__released"]
  },
  "bounce_patterns": ["{name} v{version}.mp3", "{name}_v{version}.mp3", "{name} (wip v{version}).mp3"]
}
```

- Stage folders are relative to `vault_root`. A category may list several folders. All of them are
  scanned, and **moving a project into a category targets its first folder.** The default maps one
  folder per category. Folders not listed are not scanned.
- Validation, parsed into domain types at load (T3): the vault is a full path (or starts with `~/`),
  every category has at least one folder, no folder appears twice, each folder exists, each pattern
  parses. An invalid config opens the settings
  window (4.1) with the problem, naming the file. The app does not fall back silently.
- `bounce_patterns` is optional: a config written before it existed gets the three defaults above. An
  empty list finds no bounces.
- **Raw ideas came later.** A config written before it has no `raw_ideas`, so it cannot be used as it
  is: the settings form opens (4.1) with `__raw_ideas` filled in for Raw ideas, taken off any other
  category that listed it, and says so instead of "lists no folder". Nothing is written until Save.

### 4.1 Settings window

The config is edited in the app; editing `config.json` by hand still works.

- **First run** (no `config.json`): the window opens on the settings form, filled with the defaults
  above, before anything else. Nothing is written until **Save**. Closing the window without saving
  quits, and the next start asks again.
- **A config that cannot be used** (unreadable, invalid JSON, a missing folder, a bad pattern): the
  same form opens instead of an error screen, filled with what could be read (the defaults if the
  JSON is unreadable), the problem in red. Saving a valid form writes the file and the app starts.
- **Later:** a **Settings** button in the header opens the form as a dialog over the list. Save
  applies it at once (rescan with the new folders and patterns); Cancel drops the changes.
- **Fields:** the vault folder (a path, with **Choose…** opening the macOS folder dialog); per
  category its stage folders (names under the vault, one per line, at least one; the first is where
  moves go); and the bounce patterns (one per line, in order). The app's version shows at the
  bottom right, next to Save.
- **Checks while typing:** the same validation as at startup (4), shown under the field it is about.
  Blank lines are ignored. Stage folders that do not exist are listed, with **Create missing folders**: it makes those empty
  folders in the vault and nothing else. Save is disabled until the form is valid and every folder
  exists.
- Saving writes the whole file atomically (E5). Paths under the home folder are written with `~`.
  Fields a newer build added to the file are not kept (the config is read leniently, see 4).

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
│ [Overview] [Projects] [Labels] │ [All] [Raw ideas 7] [In progress 42] [Done 0] [Released 12]   ⟳  Settings │
│ Filter ________  ⏸ orc clouds 1:12 ■   ▶ orc clouds 00:41 ❚❚            ● Live · orc clouds │
├──────────────────────────────────────────────┬────────────────────────────────────────┤
│ Name ▾      Category Time Spent Last edited Bounce    │ orc clouds                 In progress │
│ orc clouds      In prog.  12:40  03.12.26 14:02  v5   │ Time Spent 12:40  [▶ Start] [❚❚] [■]  │
│ last 2 neurons  In prog.  04:15  27.05.26 21:10  v4   │ Move to: [Done] [Released]            │
│ summoner        Released  31:02  11.11.26 09:30  —    │ Ableton Sets: orc clouds.als  [set]   │
│ …                                                      │               orc clouds 2.als [set]  │
│                                                        │ Bounces: v5 orc clouds v5.mp3 [▶]      │
│                                                        │ Player  ━━━━━━●──────────  1:12 / 3:40│
│                                                        │ Notes:  ┌──────────────────────────┐ │
│ Time Spent 312 h 10 min across 54 projects             │         │ bass too loud in drop…   │ │
└──────────────────────────────────────────────┴────────────────────────────────────────┘
```

- **Header, two rows.** The first chooses what to look at: Overview | Projects | Labels (5.6), the
  category tabs (New label in Labels mode), and Refresh and Settings on the right. The second holds the filter and what
  runs now: the timer, the player, and Live's status at the right end.
- **List.** Click a column header to sort by it; the default is last edited, newest first.
  Category tabs filter the list, and the text box filters by name. The display name
  is the folder name without its trailing ` Project`. The footer reads "Time Spent 19 h 50 min across
  54 projects" for the visible rows. Rows with no bounce show `—`. Column borders can be dragged.
  Time is always labelled "Time Spent", never just "Time", so it is not read as a track's length.
- **Duration.** The last column: the length of the project's latest bounce (the one the Bounce
  column shows), `3:40`, or `1:02:45` from an hour on. `—` while it is unknown: no bounce, one that
  cannot be read, or one not read yet. Sorting by it puts the longest first, and unknown durations
  last in either direction. Durations are read in the background (6.7), so the list never waits.
- **Timer.** At most one timer is active (running or paused), app-wide. Its project, total time
  (`hh:mm:ss`, green while it counts) and Pause/Resume and Stop stay in the header, so it remains
  visible while you browse. Next to the selected project's Time Spent: ▶ ("Start timer"), or
  Pause/Resume and Stop when the timer is on that project. Start on another project while one is on:
  that one is stopped first (its time is saved) and a notice says so. Copied projects (duplicate ID)
  cannot be timed. The list's Time Spent counts while the timer runs; the footer total catches up
  when it pauses or stops.
- **Notices** (the timer switched project, time recovered after a crash) sit above the footer until
  dismissed with OK; unlike problems, a rescan does not clear them.
- **Icon buttons.** Actions next to files are small drawn icons, not words; hover text says what each
  does. A blue folder opens the project folder in Finder ("Open in Finder"), a dark page with a
  grey folded corner and coloured clips on it, like a Live set's file icon, opens a set in Ableton
  ("Open in Ableton"), ▶ plays a bounce here ("Play") and a green ⏸
  pauses it ("Pause"). They are drawn with egui shapes: no font glyphs, no image files, and no other
  app's artwork or icons read at runtime (they only resemble the familiar folder and Live's set
  file).
- **Project Path.** The folder name, with the full path on hover, and the folder icon to look through
  it in Finder.
- **Ableton Sets.** Newest first, each with the set icon.
- **Bounces.** All matching files, highest version first, each with ▶ (the player here, 5.2; ⏸ while
  that bounce plays, and the bounce turns green). No Open: to hand a bounce to another app, open the
  project folder. Sets and bounces are only top-level files of the project folder.
- **Move to.** One button per other category, under the category. Disabled, with a tooltip saying
  why, while the project's timer is active (running or paused: Stop it first), one of its sets is open in Ableton (7.1), or it is a
  copied project (duplicate ID). A refused or failed move shows in the problem banner.
- **Rename.** A pencil icon after the project's name ("Rename"), disabled for the same reasons as Move.
  The name becomes a text field holding the display name: Enter renames, Escape or clicking
  elsewhere cancels. Under it, dimmed, the folder name it will get. Only the folder is renamed, and
  its ` Project` suffix is kept when it has one: sets, bounces and the note keep their names, and
  sample references inside the folder are relative, so Live still finds them. (Live's Open Recent
  loses it; sets are opened from here.) A name that cannot be used (empty, only spaces, `/`, `.`,
  `..`) or is taken shows in red under the field, and editing goes on.
- **Notes.** Shown rendered, like a notes app (Google Keep, iOS Notes) rather than a full Markdown
  viewer: the text is read line by line, a new line is a new line. Rendered are headings (`#` to
  `###`, semibold), bullets and numbered items (nested by indent), checkboxes `- [ ]` / `- [x]`
  (also with nothing after them), bold, italic, struck, inline code, links (`[text](url)`, `<url>`
  and bare `http(s)://` addresses, opened in the browser) and rules. Anything else (quotes, tables,
  images, fenced code) shows as written, so nothing typed disappears.
  - **Preview** is the default for a note with text; an empty note opens in the editor. An
    **Edit/Preview** button switches; the choice holds while the project stays selected (a rescan
    keeps it), and a newly selected project opens by the same rule.
  - **Ticking** a checkbox in preview (the box or its text) changes only the character between
    its brackets and is saved like typing. Ticked items show dimmed and struck through.
  - **In the editor, Enter in a list item** starts the next one: the same bullet and indent, the
    next number, a fresh `[ ]` after a checkbox item. Enter on an item with nothing after its marker
    removes the marker and ends the list. Anywhere else Enter is a plain new line.
  - A problem that blocks saving (changed in another editor, unreadable) shows the editor, with the
    button disabled until it is resolved.
  - Saved after typing or ticking stops for 1 s, when the selection changes, on leaving the editor,
    and on quit.
- **Errors** (move refused, file vanished, duplicate ID) appear as a dismissible banner that names the
  path. They never panic and never close the app.

### 5.1 Refresh

The app scans at startup, when its window gains focus, after its own moves, and on ⟳. That covers
renames and new projects made in Finder or Ableton without a file watcher.

### 5.2 Player

One bounce plays at a time, through the OS default output device, inside the app (`rodio`).

- **Play / Pause.** Play starts from the slider position. Pause halts playback and keeps the position,
  so Play continues from there. Pressing Play on another bounce switches to it from 0:00. A bounce
  that plays to its end stops, and the next Play starts it over.
- **Position slider.** Shows `elapsed / length` (`m:ss`, `h:mm:ss` from an hour). Dragging moves the
  slider and the time at once, and moves playback when let go (a click seeks straight away), so the
  audio does not stutter through every point on the way. Works while playing or stopped. Without a
  known length there is only the time, no slider.
- **Where it lives.** The player bar ("Player": slider and time) is in the detail pane, under the
  bounces of the project it plays from. It keeps playing when you select another project, and the
  header shows what plays (project name in green, time, ▶/⏸), like the timer.
- Playback runs on rodio's own audio thread. The UI redraws about 30 times a second while playing. A
  file that cannot be opened or decoded, or no output device, is a banner naming the file; it never
  panics. The output device opens on the first Play, not at startup. If it fails while playing
  (headphones unplugged), playback stops where it was with a banner, and the next Play opens the
  default device again.
- The player follows its project by ID, like the selection: after a rename or move in Finder and a
  refresh, it still belongs to that project and plays from the new folder.
- The player sits behind an `AudioPlayer` trait (`play(path, from) -> length`, `stop`, `position`,
  `finished`, `take_error`), so controller tests use a fake. Every Play and seek reopens the file at the wanted
  position (about 2 ms for an mp3): the adapter keeps no state the controller would have to mirror.

### 5.3 Look

The app looks like Live 12's default theme (Default Dark Neutral Medium) without depending on Live:
the colours are constants in the app, and the font is an open font bundled with it.

- **Colours** (`ui/palette.rs`, each constant commented with the Live theme key it came from):

  | Colour | Live key | Used for |
  |---|---|---|
  | `#2a2a2a` | `Desktop` | window background |
  | `#242424` | `SurfaceArea` | list background |
  | `#3e3e3e` | `DetailViewBackground` | detail pane |
  | `#b5b5b5` | `ControlForeground` | text |
  | `#757575` | `TextDisabled`, `SelectionFrame` | disabled text, focus outline |
  | `#1e1e1e` | `ControlBackground` | widgets, text fields |
  | `#464646` | `SurfaceHighlight` | hovered rows |
  | `#ffad56` | `ChosenDefault` | selection, active tab, slider |
  | `#00d38d` | `ChosenPlay` | running timer, playing bounce |
  | `#ff5559` | `ChosenRecord` | error banner |

- **Font.** Live's Ableton Sans is proprietary, so the app bundles **Inter** (SIL OFL 1.1), a
  grotesque built for small UI text and the closest open match. The TTFs and the licence go in
  `assets/fonts/` and are embedded with `include_bytes!`. Swapping to another open font later
  touches only that folder and one function. Regular for everything, SemiBold (same release, 4.1)
  for headings and bold text in notes, since egui cannot embolden a font.
- **Scroll gutter.** The detail pane (both modes) scrolls when its content is taller than the
  window. Its content keeps a gutter free on the right for the scroll bar, so the bar never sits
  over the buttons at the right edge.

### 5.4 Keyboard shortcuts

| Key | Does |
|---|---|
| **Space** | Plays the selected row's song: pauses or resumes the bounce in the player when it is the selected project's (whichever bounce), otherwise starts the selected project's latest bounce. So walking the list with ↑↓ and pressing Space switches songs. With no row selected, or one without bounces, it pauses or resumes the player. |
| **← / →** | Moves the bounce in the player back or forward 5 s, within its start and end; playing or paused, it stays so. When its length is unknown (no slider either), → does nothing. |
| **↑ / ↓** | Selects the previous or next row of the list as shown (sorted, filtered), scrolling it into view. With nothing selected, ↓ picks the first row and ↑ the last; the ends are not passed. |
| **⌘E** | Switches the selected note between Preview and Edit (5), also while typing in it. |
| **Esc** | Leaves a text field (filter, note, name), so the keys above work again. |

- While a text field has the cursor, Space and the arrows type and move the cursor in it; ⌘E types
  nothing, so it always works. The settings dialog keeps all keys while it is open.
- The keys are taken before any widget sees them, so a focused button does not also react to Space,
  and the arrows do not also move the keyboard focus ring.
- Holding Space or ⌘E acts once (the key's repeats are ignored); holding an arrow keeps moving or seeking.
- They are listed in faint text on the right of the footer, as Live lists them in its status bar.
- On the Overview (5.6) there is no list: ↑ / ↓ do nothing, Space and ← / → work on the player.

### 5.5 Labels

A label loosely stands for one release. Labels are independent of the stages: a label does not move
its projects, and moving a project keeps its label.

```
┌───────────────────────────────────────────────────────────────────────────────────────┐
│ [Projects] [Labels]  [+ New label]  ____                       ● orc clouds 00:41 ❚❚ ■ │
├──────────────────────────────────────────────┬────────────────────────────────────────┤
│ Name ▴           Tracks  Time Spent          │ Winter EP ✎                  [Delete]  │
│ Winter EP             3       48:02          │ 3 tracks · Time Spent 48:02            │
│ Neurons single        1        4:15          │ #  Name            Category     Duration       │
│                                              │ 1  orc clouds      In progress  3:40 ↑↓ → ×   │
│                                              │ 2  last 2 neurons  In progress  —    ↑↓ → ×   │
│                                              │ 3  summoner        (not found)  —    ↑↓   ×   │
└──────────────────────────────────────────────┴────────────────────────────────────────┘
```

- **Two modes.** **Projects | Labels** in the switch at the left of the header, after Overview
  (5.6). Projects mode is the window as described above. Labels mode keeps the same two panes: the list of labels on the
  left, the selected label's details on the right. The header's timer and player stay in both. In
  Labels mode the category tabs are hidden and the filter box filters labels by name. Each mode
  keeps its own selection and filter text when you switch, and its own detail pane width (Labels
  mode starts wider, 480 px, so track names fit beside their buttons).
- **Label column.** In Projects mode, the list's first column is **Label**: the label's name, or `—`.
  It sorts like the other columns (by name, ties by last edited, newest first), and the name filter also matches
  label names, so typing a label's name lists its projects.
- **Label in the detail pane.** A **Label** row under the category: a drop-down with **None** and every
  label, A to Z. Choosing a label moves the project off its old label, if any, onto the end of the new
  label's tracklist. **None** takes it off its label. When a label is set, an arrow icon after the
  drop-down ("Show label") switches to Labels mode with that label selected. Labels cannot be
  created here: **New label** is only in Labels mode. With no labels yet, the drop-down holds only
  **None**, and its hover text says labels are made in Labels mode. It is disabled for a copied
  project (duplicate ID), like Move.
- **Labels list.** Columns **Name**, **Tracks** (count), **Time Spent** (the sum over its tracks,
  ones that are not found included) and **Duration**: the total of its tracks with a known duration,
  `38:12`. When some tracks have none (no bounce, unreadable, or not found), the total gets a `+`
  (`38:12+`) and hovering says how many; `—` when none has one. Sortable, Name A to Z by default;
  Duration sorts by the known total.
- **New label.** A **New label** button in the header, in Labels mode only, puts a name field at the
  top of the list. Enter creates the label and selects it. Escape, or clicking elsewhere, cancels.
  The name is trimmed. An empty name, or one another label already has (ignoring case), shows in red
  under the field, and editing goes on.
- **Label details.** The name, with a pencil to rename it (the same field and rules as New label).
  Under it, "3 tracks · Duration 11:20 · Time Spent 48:02". Then the tracklist under a header
  row (**#**, **Name**, **Category**, **Duration**), each row showing number, name, category and
  Duration, with icons for (time spent shows only as the label's total, in the line above):
  - ↑ / ↓ ("Move up", "Move down") to reorder; disabled at the ends.
  - → ("Show project"): switches to Projects mode and selects the project. It clears the filter
    and selects the **All** tab when either would hide the row, and scrolls the row into view.
  - × ("Remove from label"): takes the project off the label. The project itself is untouched.
- **Label note.** Under the tracklist, a **Notes** section about the label as a whole: the same
  editor as a project's (Preview/Edit, ⌘E, checkboxes, saved 1 s after typing stops), with the same
  rules (6.4). Choosing another label saves it first; if that fails, the label stays selected.
- **Delete.** A **Delete** button on the label's details asks first ("Delete Winter EP? Its 3
  tracks stay, without a label."; when the label's note has text, "Its note is deleted." is added).
  Deleting removes the label and its note, and nothing else.
- **Tracks that are not found.** A project on a label that the last scan did not find (deleted, or
  moved out of the scanned stage folders) stays on the label, dimmed, with "(not found)" for its
  category and no → icon. Its name comes from the journal's `last_path` (6.1); without one it
  reads "Unknown project". × still removes it. If the project shows up again, it is back on its
  label with nothing to do, since assignments use its ID.
- **Keys.** In Labels mode, ↑ / ↓ walk the labels list. Space and ← / → work on the player as in
  Projects mode, with no selected row to play.
- **Wording.** In this view a label's projects are called "tracks", which is what a release lists.
  Everywhere else the app still says "project".

### 5.6 Overview

The app opens on the **Overview**, first of the **Overview | Projects | Labels** switch: how much
music was made each day, as a grid of squares like a code host's contribution graph.

```
Time Spent 312 h 10 min on 87 days in the last 52 weeks
     Jan       Feb       Mar   …                         Dec
Mon  ■ ■ □ ■ ■ □ □ ■ ■ ■ □ …                           ■ ■
Wed  □ ■ ■ □ ■ ■ ■ □ □ ■ ■ …                           ■
Fri  ■ □ ■ ■ □ □ ■ ■ ■ □ ■ …                     Less □■■■■ More
Not in the grid: 41 h 30 min timed before this app kept dates.
```

- **Grid.** One column per week, Monday at the top, the last 52 weeks ending with this one; this
  week's column stops at today. Month names sit over the week holding the month's first day; Mon,
  Wed and Fri label the rows.
- **Shades.** By fixed limits, so a shade means the same time in any year: grey for no time, then
  under 30 min, 30 min to 1 h, 1 h to 2 h, and 2 h or more, in Live's green (`ChosenPlay`) laid over
  the grey at 30, 55, 80 and 100 %. A legend under the grid's right end shows them, each saying its
  limits on hover.
- **Hover.** A square's tooltip gives the date and the day's total ("Tue 2 Dec 2025 · 2 h 15 min"),
  then each project's time, most first. A project the scan no longer finds is named from its last
  folder (6.1).
- **Days.** Time is counted from the journal's intervals (6.1), split at local midnight: a session
  from 23:30 to 01:00 gives 30 min to one day and 1 h to the next (a day with a clock change has
  23 or 25 hours). A running timer counts into today as it runs.
- **Earlier time** (6.3) has no dates, so the grid cannot show it; a dimmed line under the grid
  says how much there is, so the year's total is not read as time lost.
- **Layout.** The grid has the window: no category tabs, filter or detail pane. The header's timer,
  player and Live stay, and the footer keeps its problems, notices and key hints.
- Splitting into days is a pure domain function (`domain::activity`): the time zone and now are
  passed in. A property test checks that the days add up to every interval.

## 6. Data

### 6.0 What is written where

| Data | Location | Written when |
|---|---|---|
| Time spent (intervals, timer state) | `journal.json` next to the config (default `~/Library/Application Support/tune_journal/`) | every start, pause, resume and stop; a heartbeat every 60 s while running; after a move (`last_path`) |
| Config | `~/Library/Application Support/tune_journal/config.json` | Save in the settings window (4.1); or by hand |
| Project ID | `<project>/.tune_journal-id` | first scan of a project without one (or with one under its earlier name, renamed) |
| Notes | `<project>/tune_journal.md` | 1 s after typing stops, on selection change, on quit |
| Label notes | `label_notes/<label id>.md` next to `labels.json` | as project notes |
| Duration cache | `durations.json` next to the journal | once the bounces asked for are read, and when one is no longer any project's latest (6.7) |
| Last edited | not stored: read from the sets' mtimes on each scan | never (the app never touches `.als` files) |
| Labels and their tracklists | `labels.json` next to the journal | every create, rename, delete, assignment, removal and reorder (6.6) |
| Ableton's `Log.txt` | its own location | never: read-only |

### 6.1 Journal store

`~/Library/Application Support/tune_journal/journal.json`, written atomically (temp file, fsync, rename;
E5):

```json
{
  "version": 2,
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
- Unknown fields are refused, not ignored, so an older build cannot load a newer journal and drop
  fields on its next save. Every new field bumps `version`: the timer's `intervals` and `timer` made
  it version 2. A version 1 journal (no intervals, no timer) loads as it is and is written back as
  version 2, so every project keeps its path and earlier time (a property test checks this).
- A `timer` on a project the journal has no record of is refused at load, so time always has a
  record to go to.

### 6.2 Timer state machine (domain, pure)

```
Idle ──start(p)──▶ Running{p, since}
Running ──pause──▶ Paused{p}           closes interval [since, now]
Paused ──resume──▶ Running{p, now}
Running|Paused ──stop──▶ Idle          closes the open interval, if any
```

- Every transition is saved immediately. While running, the app saves a `heartbeat` every 60 s. A
  failed save shows once in the problem banner and is retried at the next heartbeat, transition or
  refresh.
- **Quitting** pauses a running timer at that moment, so its time is kept to the second and nothing
  counts while the app is closed. The next start shows it paused.
- A clock set back never makes negative time: a span whose end is before its start counts zero.
- Spans keep the clock's sub-second precision and are added up exactly; a total is cut to whole
  seconds only for display, so many short spans lose nothing.
- The heartbeat is saved from the frame loop, which keeps running while the window is minimized
  (checked on macOS: frames and a fresh heartbeat while minimized).
- **Crash recovery.** If startup finds a `running` timer, the app closes the interval at `heartbeat`
  and leaves the timer `Paused`. A banner says how much time was kept, so a crash loses at most 60 s.
- The clock is injected (`Clock` trait, S3), so the state machine and recovery are unit-tested with a
  fake clock.

### 6.3 Earlier time

A project's `imported_seconds` is time recorded before intervals were kept: a total, added to the
intervals. Nothing writes it any more; it is loaded and saved as it is. A first run with no
`journal.json` starts an empty journal.

### 6.4 Notes

Notes live in `<project>/tune_journal.md`, a plain Markdown file in the project folder. It travels with
the project, is readable without the app, and survives loss of `journal.json`. The file is created only
when the first note is saved. It is written atomically through the store adapter, and never into a
missing folder: a project moved or deleted meanwhile is not recreated around its note.

A label's note lives in `label_notes/<label id>.md` next to `labels.json`, as labels have no folder.
The `label_notes` folder is created with the first label note; the file goes when its label's
deletion is saved to `labels.json` (not before, so a note is never lost while its label remains). Everything below holds for both kinds of note. The selected project's and the selected
label's notes are open at once, each in its mode's detail pane; both are saved on focus loss, rescan
and quit.

Saving also happens when the window loses focus and before a rescan. The note never overwrites text
the user has not seen, and typed text is never dropped silently:

- **Changed in another editor.** Before each save the file is read again. If it differs from what the
  app last read or wrote, the save stops and the editor offers **Overwrite** (keep the typed text) or
  **Reload** (show the file, drop the typed text).
- **Unreadable** (no permission, not UTF-8). The editor is read-only for that project.
- **Save failed.** The error is shown and the save is retried after another pause. Selecting another
  project or quitting is refused until it succeeds or the conflict is resolved.
- **Project moved.** A rescan finds the same ID in one new folder: the selection and the unsaved text
  follow it. If the project is gone, its unsaved text is kept in the problem banner.

### 6.5 Single instance

Two running copies would overwrite each other's journal. Before reading anything, the app takes an
exclusive OS file lock (`File::try_lock`, std) on `lock` next to the journal. If another copy holds it,
the app shows "already running" on its error screen and touches no file. The OS releases the lock when
the process ends, even on a crash, so there is no stale lock to clear. A `--config` copy elsewhere has
its own journal and lock, so a trial run works beside the normal app.

### 6.6 Labels store

`labels.json`, next to the journal, written atomically like the journal (E5):

```json
{
  "version": 1,
  "labels": [
    { "id": "9c1e…", "name": "Winter EP", "tracks": ["3f2a…", "b71d…", "04ce…"] }
  ]
}
```

- Labels have their own file because they belong to the vault as a whole, not to one project, and
  because it keeps the timer's crash-safe journal out of it. Tracks are project IDs, so a label
  follows its projects through moves and renames.
- `tracks` is the tracklist, in order. A label's own UUID means renaming it changes only `name`.
- Checked at load and parsed into domain types (T3): names are trimmed, not empty, and unique
  ignoring case. No project ID appears twice, in one label or across labels. Unknown fields are
  refused and new fields bump `version`, as for the journal (6.1).
- No file means no labels: it is written on the first change.
- A file that cannot be read or is invalid is handled as the journal is: the app shows its error
  screen naming the file and writes nothing, so the labels are never overwritten.
- A failed save shows in the problem banner. The change stays in memory and the save is retried on
  the next label change, rescan and quit. Closing the window waits, like an unsaved note, until a
  save succeeds; a close the note holds up switches to Projects mode, where its problem shows.

### 6.7 Duration cache

`durations.json`, next to the journal, written atomically:

```json
{
  "version": 1,
  "files": {
    "/Users/…/__in_progress/orc clouds Project/orc clouds v5.mp3":
      { "modified": "2025-12-03T13:02:00Z", "seconds": 220 }
  }
}
```

- After each scan, each project's latest bounce is looked up by path and modification time. A file
  read before and unchanged since shows its duration at once; any other is asked of a background
  thread, which decodes files one at a time (rodio, as the player: from the header, or estimated
  from the file size when there is none). Results are taken each frame and shown as they come; the
  window redraws a few times a second while files are being read.
- A file the decoder cannot measure (not audio, broken; a decoder that panics on it counts too)
  is remembered with `"seconds": null` and not read again until it changes. A file that cannot be
  opened (permission, a drive gone) is not remembered: the next scan asks again. If the thread
  ends, what it had is answered as not read and the next request starts another, so nothing waits
  forever.
- Files no longer any project's latest bounce are forgotten, but only after a scan without
  problems: a scan that missed a stage folder (a drive gone for a moment) keeps their durations. A
  result for a file that stopped being the latest while it was read is not kept.
- Only a cache: no file, or one in another format, means every latest bounce is read again; a file
  that cannot be read at all (permission) also gets a notice, as it would happen at every start. A
  failed save shows in the problem banner and the durations stay shown. A moved project's bounces
  are read again under their new path.

## 7. Filesystem operations

| Operation | Behaviour |
|---|---|
| **Scan** | For each configured stage folder, read its direct child directories. Keep those with a top-level `.als`. Read or create the marker. Collect sets (name, mtime) and bounces. Two folders with the same ID (a copied project) are both shown with an error badge and excluded from timer and move until one marker is deleted. The whole scan does not abort. |
| **Move** | `rename(project, target_stage/<folder name>)`, into the category's first stage folder. Refused if the destination exists, if the project's timer is active, if one of its sets is open in Ableton (7.1), if it is a copied project, or across volumes (`EXDEV`: no copy and delete in the MVP). See below. |
| **Rename** | `rename(project, <stage>/<new name>[ Project])`: the same operation and refusals as Move, within the stage folder. A change of case only (`orc clouds` → `Orc Clouds`) is allowed on a case-insensitive disk, where the "destination" is the folder itself. |
| **Open set** | `open <file.als>` (default app, i.e. Ableton). |
| **Open folder** | `open <folder>` (Finder shows the project folder's contents). |

A move or rename, in order: Live is checked again (not taken from the last poll); the note is saved,
and the move is refused if it cannot be (its text would otherwise be written into a folder that is
gone); a bounce of the project that plays is paused (Play continues it from the new folder); the
folder is renamed; the vault is rescanned. The selection, the note and the player follow the project
by ID, and the rescan records its new `last_path` in the journal, so its time follows it. The adapter
(`FolderMover` trait, `vault/`) checks that the destination does not exist, then renames. A folder
created in between would have to be empty to be replaced, since `rename` never replaces a non-empty
folder, so no data can be lost to that race; an atomic no-replace rename would need `libc`.

Launching runs `open` (`xdg-open` on Linux) through `std::process::Command` behind a `Launcher` trait,
so tests record calls instead of opening apps. No crate needed for that.

### 7.1 Is a set open in Ableton?

Live has no API for this, and it does not keep the `.als` file open, so `lsof` shows nothing. Two
facts make a usable check:

- Live holds one set at a time, and it writes `info: Loading document "<path>.als"` to
  `~/Library/Preferences/Ableton/Live <version>/Log.txt` every time it opens one. Loads under
  `User Library/Defaults/` (track defaults) are not sets and are skipped.
- Saves are **not** logged, so "Save As" into a project would go unseen.

A project counts as open in Ableton when Live is running and either:

1. the last set-load line in the newest `Live */Log.txt` (by mtime) is inside the project folder, or
2. any of the project's sets was modified after Live started (covers Save As, and Save of a set opened
   another way).

If Live is not running, nothing is open. If the log cannot be read, the move is refused with that
reason rather than allowed.

How it is read, with no dependency: Live runs when `pgrep -x Live` finds a process (Live's executable
is `Live`). Since when comes from the log itself: every launch writes `info: Started: Live <version>`,
in local time, and only loads after the last such line count. The newest `Live <version>/Log.txt`
under `~/Library/Preferences/Ableton/` (by modification time) is read; it grows to a few megabytes,
so each check reads only the whole lines added since the last (from the start again if the file was
replaced). A newer log that cannot be read makes the status unknown rather than falling back to an
older one. The `LiveProbe` trait (`status() -> LiveStatus`: not running,
running with what the log says, or unknown with the reason) is the adapter (`ableton.rs`); reading
the log and the open-or-not decision are pure functions (`domain::live`) tested with fixtures,
including a project whose folder and set names start with a space.

Live is checked at every refresh (start, window to the front, Refresh) and every 5 s, also while the
window sits idle (it schedules its own redraw for that). While it runs,
the right end of the header's second row shows a green dot and "Live · <project>" (the project of the set it
loaded last, or the set's name if it is outside the vault); hovering gives since when and the set's
full path. A dimmed dot means Live may run but its state is unknown. The selected project shows
"Open in Live" next to its category, with the reason on hover. A move or rename checks again when
pressed, not from the last poll.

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
    journal/       Journal (records, version, migration) and timer.rs: the timer state machine,
                   intervals, crash recovery
    relocate.rs    where a move or rename puts a folder, and what refuses it
    live.rs        reading Live's log, is a project open in Live
    project.rs     Project, totals, sorting and filtering for the list
    activity.rs    time worked per local day and project, the Overview's shades
  store/           persistence adapters (the only writers, E5)
    journal.rs     JournalStore trait + JSON adapter, atomic write
    config.rs      config load / default creation
    notes.rs       notes read/write
  vault/           filesystem adapter: ProjectScanner and FolderMover traits, scan, markers, move
  launch.rs        Launcher trait + `open` adapter
  audio.rs         AudioPlayer trait + rodio adapter
  ableton.rs       LiveProbe trait + adapter (pgrep, newest Log.txt); domain/live.rs decides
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
| `serde`, `serde_json` | config, journal |
| `uuid` | project IDs (parse and create markers) |
| `jiff` (feature `serde`) | timestamps, local-time display, timestamps in the journal |
| `thiserror`, `anyhow` | typed library errors, binary errors (E2) |
| `dirs` | Application Support path |
| `open` | launch files with the default app |
| `rfd` | the macOS folder and file dialogs of the settings window (4.1) |
| `pulldown-cmark` (no default features) | inline Markdown (bold, italic, links) in the note preview (5) |
| `rodio` (features `playback`, `mp3`, `wav`: symphonia decoders) | in-app playback and seeking; on Linux it needs ALSA (`libasound2-dev` in CI) |
| dev: `tempfile`, `proptest`, `insta`, `egui_kittest` | tests (X3, X5, X6) |

**Licence note.** symphonia (rodio's decoder) is MPL-2.0, allowed in `deny.toml` since PR #3.

## 9. Testing focus

- **Timer:** every transition, the pause/resume sum, crash recovery at heartbeat, starting a second
  project stops the first. Proptest: total time equals the sum of intervals for any command sequence.
- **Store:** save then load is identity (proptest). An interrupted write leaves the old file intact.
- **Bounce patterns:** parse errors (no `{version}`, two `{name}`), matching table, latest-version
  choice. Proptest: rendering a pattern with any name and version then matching it returns that version.
- **Vault (tempdir):** scan finds top-level `.als` only, a marker is created once, a duplicate ID is
  flagged, a move is refused on collision and while the timer is active, and time follows a moved project.
  A marker under its earlier name is renamed and keeps its ID, or is read where it is when the folder
  cannot be written; two scans renaming it at once both find the project.
- **Ableton probe:** table of log fixtures (last load inside or outside the project, defaults loads
  skipped, no log, Live not running, set modified after Live started).
- **Player controller:** with a fake player: stop keeps the position, seeking while stopped, switching
  bounces restarts, the end of a file, a file that cannot play, and (with milestone 5) a move stops
  playback of that project, a lost device, and a renamed folder. The rodio adapter decodes a generated
  WAV and two 1 s silent mp3s in `tests/fixtures/` (with and without a length header), including
  opening at the very end; playing through the real device is opt-in (`cargo test -- --ignored`).
- **Config:** each validation error names the file and the field.
- **Labels (domain, pure):** assigning moves a project off its old label onto the end of the new one;
  unique names ignoring case; delete and remove leave projects untouched; reorder at the ends does
  nothing. Proptest: for any sequence of label commands, no project is on two labels and every name
  stays unique. The store refuses duplicates and unknown fields, and save then load is identity.
- **UI, in three layers:**
  1. *View model:* `insta` text snapshots of what the controller hands the UI (rows, labels,
     formatted values). Runs everywhere.
  2. *Interaction:* `egui_kittest` drives the real window headlessly through accessibility labels
     (click a header, a tab, a row; type in the filter) and checks the controller's state. Runs
     everywhere, CI included.
  3. *Images:* `egui_kittest` with its wgpu renderer draws the window from a fixture and compares it
     with PNGs in `tests/snapshots/`. macOS only (the pre-commit gate), not in CI, so the references
     look like the Mac the app runs on. After a deliberate visual change: `UPDATE_SNAPSHOTS=1 cargo
     test`, look at the new PNGs, commit them; the PR shows the image diff.

## 10. Milestones (one PR each)

1. **Skeleton and read-only list:** config, scan, journal store, sortable/filterable list, palette and
   font.
2. **Notes.**
3. **Sets and bounces:** set picker and open, bounce patterns, a sortable Bounce column, and an Open
   button per bounce (default app); the player kept it next to Play, and it went when icons replaced the
   words. (The Project Path row's Open button came
   earlier, on its own.)
4. **Player:** in-app playback with play/pause and seek.
5. **Move between categories, and rename,** using the Ableton open-set check (which came first, in
   its own PR).
6. **Timer:** state machine, persistence, heartbeat, crash recovery, header controls. It also adds the
   "refused while the timer is active" rule to moves and renames (5).

Added after the milestones, one PR each:

- **Settings window** (4.1): the form on first run and for a config that cannot be used, and the
  Settings dialog.
- **Notes as a notes app** (5): the rendered preview, tickable checkboxes, Enter continuing a list.
- **Keyboard shortcuts** (5.4).
- **README**, with pictures from the UI tests' reference images.
- **Release and install:** pushing a tag `vX.Y.Z` (matching Cargo.toml) makes CI build
  `tune_journal.app` for Apple Silicon (`scripts/bundle.sh`: ad-hoc signed, not notarized, icon from
  the `app_icon` image test) and publish it with `scripts/install.sh`. That script, run with
  `curl … | sh`, installs the app into `/Applications` (or `~/Applications`) or replaces the version
  already there; curl marks nothing as quarantined, so Gatekeeper lets the unnotarized app open.
- **Raw ideas** (1, 4): a fourth category before In progress, with its own folders, tab and Move to
  button; old configs open the settings form with its folder filled in. The header became two rows
  to fit it (5).
- **No old tool:** the one-time import of an earlier timer's data was removed, and the ID marker got
  its own name (`.tune_journal-id`, renamed on scan).

Planned:

- **Labels** (5.5, 6.6), one PR each: the domain, `labels.json` and the Label column (done);
  Labels mode (done); the detail drop-down and the link from a project to its label (done).
- **Overview** (5.6): the activity grid, where the app opens (done).
- **Label notes and durations:** a note per label (5.5, 6.4) (done); then each project's duration,
  read from its latest bounce, in the Projects list and totalled per label (5, 5.5, 6.7) (done).

## 11. After the MVP

- Player: output-device choice, waveform, A/B between bounce versions.
- Categories with behaviour: a release checklist per project (mastered, artwork, metadata, uploaded),
  with readiness shown in the list.
- Time history: per-week charts, sessions per project, editing or deleting intervals (time per day
  is the Overview, 5.6).
- Colour thresholds by total time.
- A filesystem watcher instead of rescanning on focus. Cross-volume moves.
- Suggesting to start the timer when Live opens a project's set (the open-set check, 7.1, already
  refuses moves and renames).

## 12. Open questions

None at the moment. Resolved in review: playback is in-app from the MVP. Stop asks for no note. The
default config maps one folder per category. Moves are blocked while a set is open in Ableton.
Resolved with milestone 6: quitting pauses a running timer (6.2), and a paused timer counts as
active, so it blocks moves and renames like a running one until it is stopped (5, 7).
