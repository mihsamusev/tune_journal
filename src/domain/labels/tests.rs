use std::collections::HashSet;

use proptest::prelude::*;

use super::*;

fn project(n: u128) -> ProjectId {
    ProjectId::parse(&uuid::Uuid::from_u128(n).to_string()).unwrap()
}

fn names(labels: &Labels) -> Vec<&str> {
    labels.iter().map(Label::name).collect()
}

/// Labels "A" with projects 1 and 2, and an empty "B".
fn two_labels() -> (Labels, LabelId, LabelId) {
    let mut labels = Labels::default();
    let a = labels.create("A").unwrap();
    let b = labels.create("B").unwrap();
    labels.assign(project(1), Some(a)).unwrap();
    labels.assign(project(2), Some(a)).unwrap();
    (labels, a, b)
}

#[test]
fn a_new_label_is_empty_and_its_name_trimmed() {
    let mut labels = Labels::default();
    let id = labels.create("  Winter EP ").unwrap();
    let label = labels.get(id).unwrap();
    assert_eq!((label.name(), label.tracks()), ("Winter EP", &[][..]));
}

#[test]
fn a_name_must_have_text_and_be_free_ignoring_case() {
    let mut labels = Labels::default();
    labels.create("Winter EP").unwrap();
    let cases = [
        ("   ", NameError::Empty),
        ("winter ep", NameError::Taken("Winter EP".to_owned())),
    ];
    for (name, error) in cases {
        assert_eq!(labels.create(name).unwrap_err(), error, "{name:?}");
    }
    assert_eq!(names(&labels), ["Winter EP"]);
}

#[test]
fn renaming_may_change_the_case_of_its_own_name_but_not_take_another() {
    let (mut labels, a, b) = two_labels();
    labels.rename(a, "a").unwrap();
    let error = labels.rename(b, " A ").unwrap_err();
    assert_eq!(error, LabelError::Name(NameError::Taken("a".to_owned())));
    assert_eq!(names(&labels), ["a", "B"]);
}

#[test]
fn assigning_moves_a_project_off_its_old_label_onto_the_end_of_the_new_one() {
    let (mut labels, a, b) = two_labels();
    labels.assign(project(3), Some(b)).unwrap();
    assert!(labels.assign(project(1), Some(b)).unwrap());
    assert_eq!(labels.get(a).unwrap().tracks(), [project(2)]);
    assert_eq!(labels.get(b).unwrap().tracks(), [project(3), project(1)]);
}

#[test]
fn assigning_the_label_a_project_is_on_keeps_its_place() {
    let (mut labels, a, _) = two_labels();
    assert!(!labels.assign(project(1), Some(a)).unwrap());
    assert_eq!(labels.get(a).unwrap().tracks(), [project(1), project(2)]);
}

#[test]
fn assigning_none_takes_a_project_off_its_label() {
    let (mut labels, a, _) = two_labels();
    assert!(labels.assign(project(1), None).unwrap());
    assert_eq!(labels.label_of(project(1)), None);
    assert_eq!(labels.get(a).unwrap().tracks(), [project(2)]);
}

#[test]
fn assigning_to_a_deleted_label_changes_nothing() {
    let (mut labels, a, b) = two_labels();
    labels.delete(b).unwrap();
    let before = labels.clone();
    assert_eq!(
        labels.assign(project(1), Some(b)).unwrap_err(),
        LabelError::Unknown(b)
    );
    assert_eq!(labels, before);
    assert_eq!(labels.label_of(project(1)).map(Label::id), Some(a));
}

#[test]
fn deleting_a_label_takes_its_projects_off_it_only() {
    let (mut labels, a, _) = two_labels();
    labels.delete(a).unwrap();
    assert_eq!(labels.label_of(project(1)), None);
    assert_eq!(names(&labels), ["B"]);
}

#[test]
fn deleting_an_unknown_label_is_refused() {
    let (mut labels, a, _) = two_labels();
    labels.delete(a).unwrap();
    assert_eq!(labels.delete(a).unwrap_err(), LabelError::Unknown(a));
}

#[test]
fn tracks_move_one_place_and_stop_at_the_ends() {
    let (mut labels, a, _) = two_labels();
    labels.assign(project(3), Some(a)).unwrap();
    let cases = [
        (project(2), Step::Up, true, [2, 1, 3].map(project)),
        (project(2), Step::Up, false, [2, 1, 3].map(project)),
        (project(3), Step::Down, false, [2, 1, 3].map(project)),
        (project(1), Step::Down, true, [2, 3, 1].map(project)),
        (project(9), Step::Up, false, [2, 3, 1].map(project)),
    ];
    for (track, step, moved, order) in cases {
        assert_eq!(
            labels.move_track(a, track, step).unwrap(),
            moved,
            "{step:?}"
        );
        assert_eq!(labels.get(a).unwrap().tracks(), order, "{step:?}");
    }
}

const ID_A: &str = "9c1e0c1e-8b7d-4e6f-9a0b-1c2d3e4f5a6b";
const ID_B: &str = "04ce0c1e-8b7d-4e6f-9a0b-1c2d3e4f5a6b";
const TRACK: &str = "3f2a0c1e-8b7d-4e6f-9a0b-1c2d3e4f5a6b";

fn file(labels: &str) -> String {
    format!(r#"{{"version": 1, "labels": [{labels}]}}"#)
}

fn label_json(id: &str, name: &str, tracks: &[&str]) -> String {
    let tracks: Vec<String> = tracks.iter().map(|track| format!("{track:?}")).collect();
    format!(
        r#"{{"id": "{id}", "name": {name:?}, "tracks": [{}]}}"#,
        tracks.join(", ")
    )
}

#[test]
fn loading_refuses_files_that_break_the_rules() {
    let cases = [
        (
            file(&label_json(ID_A, "  ", &[])),
            "label 9c1e0c1e-8b7d-4e6f-9a0b-1c2d3e4f5a6b has no name",
        ),
        (
            file(&[label_json(ID_A, "EP", &[]), label_json(ID_B, " ep", &[])].join(",")),
            "two labels are named \"EP\"",
        ),
        (
            file(&[label_json(ID_A, "EP", &[]), label_json(ID_A, "LP", &[])].join(",")),
            "two labels have the ID 9c1e0c1e-8b7d-4e6f-9a0b-1c2d3e4f5a6b",
        ),
        (
            file(&label_json(ID_A, "EP", &[TRACK, TRACK])),
            "project 3f2a0c1e-8b7d-4e6f-9a0b-1c2d3e4f5a6b is listed twice",
        ),
        (
            file(
                &[
                    label_json(ID_A, "EP", &[TRACK]),
                    label_json(ID_B, "LP", &[TRACK]),
                ]
                .join(","),
            ),
            "project 3f2a0c1e-8b7d-4e6f-9a0b-1c2d3e4f5a6b is listed twice",
        ),
        (
            r#"{"version": 2, "labels": []}"#.to_owned(),
            "labels format version 2 is not supported (expected 1)",
        ),
    ];
    for (text, message) in cases {
        let error = Labels::from_json(&text).unwrap_err();
        assert_eq!(error.to_string(), message, "{text}");
    }
}

#[test]
fn labels_with_fields_from_a_newer_build_are_refused_not_truncated() {
    let newer = [
        r#"{"version": 1, "labels": [], "order": []}"#.to_owned(),
        file(&label_json(ID_A, "EP", &[]).replace('}', r#", "colour": "red"}"#)),
    ];
    for text in newer {
        let error = Labels::from_json(&text).unwrap_err();
        assert!(matches!(error, LabelsFormatError::Json(_)), "{text}");
    }
}

/// A label change, with labels and projects picked by index so most commands hit something.
#[derive(Debug, Clone)]
enum Command {
    Create(String),
    Rename(usize, String),
    Delete(usize),
    Assign(u128, Option<usize>),
    Move(usize, u128, Step),
}

fn command() -> impl Strategy<Value = Command> {
    let name = "[ aAbB]{0,3}";
    let step = prop_oneof![Just(Step::Up), Just(Step::Down)];
    prop_oneof![
        name.prop_map(Command::Create),
        (0..4_usize, name).prop_map(|(label, name)| Command::Rename(label, name)),
        (0..4_usize).prop_map(Command::Delete),
        (0..6_u128, proptest::option::of(0..4_usize))
            .prop_map(|(track, label)| Command::Assign(track, label)),
        (0..4_usize, 0..6_u128, step)
            .prop_map(|(label, track, step)| Command::Move(label, track, step)),
    ]
}

/// The ID of the `index`th label, or a fresh one (an unknown label) past the end.
fn nth(labels: &Labels, index: usize) -> LabelId {
    labels
        .iter()
        .nth(index)
        .map_or_else(LabelId::random, Label::id)
}

fn run(labels: &mut Labels, command: Command) -> Result<(), LabelError> {
    match command {
        Command::Create(name) => labels.create(&name).map(drop).map_err(LabelError::from),
        Command::Rename(label, name) => labels.rename(nth(labels, label), &name),
        Command::Delete(label) => labels.delete(nth(labels, label)),
        Command::Assign(track, label) => {
            let label = label.map(|label| nth(labels, label));
            labels.assign(project(track), label).map(drop)
        }
        Command::Move(label, track, step) => labels
            .move_track(nth(labels, label), project(track), step)
            .map(drop),
    }
}

proptest! {
    #[test]
    /// Any sequence of commands, refused ones included, keeps names unique and each project on one
    /// label once; a refused command changes nothing; and the result survives a save and load.
    fn no_command_sequence_breaks_the_rules(commands in proptest::collection::vec(command(), 0..40)) {
        let mut labels = Labels::default();
        for command in commands {
            let before = labels.clone();
            if run(&mut labels, command).is_err() {
                prop_assert_eq!(&labels, &before, "a refused command changed the labels");
            }
            let mut keys = HashSet::new();
            let mut tracks = HashSet::new();
            for label in labels.iter() {
                prop_assert!(!label.name().is_empty() && label.name() == label.name().trim());
                prop_assert!(keys.insert(label.name().to_lowercase()), "{labels:?}");
                for track in label.tracks() {
                    prop_assert!(tracks.insert(*track), "{labels:?}");
                }
            }
            let text = labels.to_json().unwrap();
            prop_assert_eq!(Labels::from_json(&text).unwrap(), labels.clone());
        }
    }
}
