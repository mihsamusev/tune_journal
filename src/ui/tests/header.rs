//! The header's two rows: what to look at, then the filter and what runs now. Where Live sits in
//! the second row is tested with Live (`live.rs`).

use super::*;

/// The vertical centre of the widget labelled `label`.
fn row_of(harness: &Harness<'_, App>, label: &str) -> f32 {
    harness.get_by_label(label).rect().center().y
}

#[test]
fn modes_categories_refresh_and_settings_share_the_first_row() {
    let harness = window();
    let first = row_of(&harness, "Projects");
    for label in [
        "Overview",
        "Labels",
        "All 3",
        "Raw ideas 0",
        "In progress 2",
        "Done 0",
        "Released 1",
        "Refresh",
        "Settings",
    ] {
        assert!(
            (row_of(&harness, label) - first).abs() < 4.0,
            "{label} is not in the first row"
        );
    }
}

#[test]
fn labels_mode_puts_new_label_where_the_categories_were() {
    let mut harness = window();
    harness.get_by_label("Labels").click();
    harness.run();
    assert!((row_of(&harness, "New label") - row_of(&harness, "Projects")).abs() < 4.0);
    assert_eq!(harness.query_all_by_label("Raw ideas 0").count(), 0);
}
