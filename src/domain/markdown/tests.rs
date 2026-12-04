use proptest::prelude::*;

use super::*;

fn text(text: &str) -> Span {
    Span {
        text: text.to_owned(),
        ..Span::default()
    }
}

fn plain(line: &str) -> Block {
    Block::Text {
        spans: vec![text(line)],
    }
}

/// The preview of a one-line note.
fn one(line: &str) -> Block {
    let mut blocks = blocks(line);
    assert_eq!(blocks.len(), 1, "{line}");
    blocks.remove(0)
}

fn task(depth: usize, line: usize, done: bool, text: &str) -> Block {
    Block::Task {
        depth,
        line,
        done,
        text: text.to_owned(),
    }
}

#[test]
fn a_listening_note_reads_as_headings_bullets_and_checkboxes() {
    let note = "# Mix v5\n\n## Drop\n- kick too loud\n  - sidechain the bass\n- [ ] re-bounce\n- [x] fix intro\n- [ ]\n1. vocals\n2) master";
    let item = |depth, number: Option<&str>, words: &str| Block::Item {
        depth,
        number: number.map(str::to_owned),
        spans: vec![text(words)],
    };
    assert_eq!(
        blocks(note),
        [
            Block::Heading {
                level: 1,
                spans: vec![text("Mix v5")]
            },
            Block::Blank,
            Block::Heading {
                level: 2,
                spans: vec![text("Drop")]
            },
            item(0, None, "kick too loud"),
            item(1, None, "sidechain the bass"),
            task(0, 5, false, "re-bounce"),
            task(0, 6, true, "fix intro"),
            task(0, 7, false, ""),
            item(0, Some("1."), "vocals"),
            item(0, Some("2)"), "master"),
        ]
    );
}

#[test]
fn inline_styles_and_links_are_read() {
    let Block::Text { spans } =
        one("**loud** *soft* ~~gone~~ `-14 LUFS` [ref](https://a.io) see https://b.io/x.")
    else {
        panic!("not text");
    };
    let styled: Vec<_> = spans
        .iter()
        .map(|span| {
            (
                span.text.as_str(),
                span.bold,
                span.italic,
                span.strike,
                span.code,
                span.link.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        styled,
        [
            ("loud", true, false, false, false, None),
            (" ", false, false, false, false, None),
            ("soft", false, true, false, false, None),
            (" ", false, false, false, false, None),
            ("gone", false, false, true, false, None),
            (" ", false, false, false, false, None),
            ("-14 LUFS", false, false, false, true, None),
            (" ", false, false, false, false, None),
            ("ref", false, false, false, false, Some("https://a.io")),
            (" see ", false, false, false, false, None),
            (
                "https://b.io/x",
                false,
                false,
                false,
                false,
                Some("https://b.io/x")
            ),
            (".", false, false, false, false, None),
        ]
    );
}

#[test]
fn anything_else_shows_as_written() {
    let cases = [
        ("> a quote", plain("> a quote")),
        ("#hashtag", plain("#hashtag")),
        ("-dash", plain("-dash")),
        ("1.5 dB", plain("1.5 dB")),
        ("| a | b |", plain("| a | b |")),
        ("---", Block::Rule),
        ("* * *", Block::Rule),
        ("   ", Block::Blank),
        (
            "[ref]: https://x.io/track",
            Block::Text {
                spans: vec![
                    text("[ref]: "),
                    Span {
                        link: Some("https://x.io/track".to_owned()),
                        ..text("https://x.io/track")
                    },
                ],
            },
        ),
        ("![cover](art/cover.png)", plain("![cover](art/cover.png)")),
        (
            "#### deep",
            Block::Heading {
                level: 3,
                spans: vec![text("deep")],
            },
        ),
    ];
    for (line, expected) in cases {
        assert_eq!(one(line), expected, "{line}");
    }
    let item = |content: &str| Block::Item {
        depth: 0,
        number: None,
        spans: vec![text(content)],
    };
    assert_eq!(one("- # not a heading"), item("# not a heading"));
    assert_eq!(one("- > nor a quote"), item("> nor a quote"));
    assert_eq!(one("- 1. nor a number"), item("1. nor a number"));
}

#[test]
fn fenced_code_is_shown_as_written_and_has_no_checkboxes() {
    let note = "```\n- [ ] not a task\n# nor a heading\n```\n- [ ] a task";
    assert_eq!(
        blocks(note),
        [
            Block::Code("- [ ] not a task".to_owned()),
            Block::Code("# nor a heading".to_owned()),
            task(0, 4, false, "a task"),
        ]
    );
    assert_eq!(toggle_task(note, 1), None);
    // Backticks after the opening ones make inline code, not a fence that swallows the note.
    assert_eq!(
        blocks("```128 bpm```\n- [ ] kick")[1],
        task(0, 1, false, "kick")
    );
    assert_eq!(
        toggle_task(note, 4).as_deref(),
        Some("```\n- [ ] not a task\n# nor a heading\n```\n- [x] a task")
    );
}

#[test]
fn ticking_changes_only_that_box() {
    let note = "# todo\r\n- [ ] one\r\n  * [X] two\r\n- three";
    assert_eq!(
        toggle_task(note, 1).as_deref(),
        Some("# todo\r\n- [x] one\r\n  * [X] two\r\n- three")
    );
    assert_eq!(
        toggle_task(note, 2).as_deref(),
        Some("# todo\r\n- [ ] one\r\n  * [ ] two\r\n- three")
    );
    assert_eq!(toggle_task(note, 0), None, "a heading");
    assert_eq!(toggle_task(note, 3), None, "a bullet");
    assert_eq!(toggle_task(note, 9), None, "past the end");
}

/// `text` with `|` marking the cursor: the text and the cursor's character index.
fn at_cursor(marked: &str) -> (String, usize) {
    let cursor = marked.chars().take_while(|char| *char != '|').count();
    (marked.replacen('|', "", 1), cursor)
}

#[test]
fn enter_continues_a_list_like_a_notes_app() {
    let cases = [
        ("- [ ] kick|", Some("- [ ] kick\n- [ ] |")),
        ("- [x] done|", Some("- [x] done\n- [ ] |")),
        ("  - bass|", Some("  - bass\n  - |")),
        ("* wide|", Some("* wide\n* |")),
        ("9. nine|", Some("9. nine\n10. |")),
        ("1) a|", Some("1) a\n2) |")),
        ("- spl|it", Some("- spl\n- |it")),
        ("- ünï|cödé", Some("- ünï\n- |cödé")),
        ("- one\n- [ ] |", Some("- one\n|")),
        ("- one\n- |\n- three", Some("- one\n|\n- three")),
        ("- [ ]|", Some("|")),
        ("\n- | \n", Some("\n|\n")),
        ("plain text|", None),
        ("- - -|", None),
        ("# heading|", None),
        ("|- before the marker", None),
        ("```\n- in code|", None),
    ];
    for (before, after) in cases {
        let (text, cursor) = at_cursor(before);
        let expected = after.map(at_cursor);
        assert_eq!(continue_list(&text, cursor), expected, "{before}");
    }
}

proptest! {
    #[test]
    fn any_text_previews_one_block_per_line_outside_fences(
        note in "([-*+#>\\[\\]x 1.a]{0,8}|```[a-z ]{0,4})(\n([-*+#>\\[\\]x 1.a]{0,8}|```[a-z ]{0,4})){0,10}",
    ) {
        // Counted here without the module's helpers: only these generated lines open a fence.
        let fences = note.split('\n').filter(|line| line.starts_with("```")).count();
        prop_assert_eq!(blocks(&note).len(), note.split('\n').count() - fences);
    }

    #[test]
    fn ticking_twice_gives_back_the_text_and_once_changes_one_character(
        note in "([-*] \\[[ xX]\\] [a-z]{0,5}\n|[a-z# ]{0,6}\n){1,8}",
        line in 0usize..8,
    ) {
        if let Some(ticked) = toggle_task(&note, line) {
            let changed = note.chars().zip(ticked.chars()).filter(|(a, b)| a != b).count();
            prop_assert_eq!(changed, 1);
            prop_assert_eq!(toggle_task(&ticked, line).map(|text| text.to_lowercase()), Some(note.to_lowercase()));
        }
    }

    #[test]
    fn enter_keeps_the_text_around_the_cursor(note in "[-*1. \\[\\]xa-c\n]{0,40}", cursor in 0usize..45) {
        let cursor = cursor.min(note.chars().count());
        if let Some((edited, at)) = continue_list(&note, cursor) {
            let typed: String = note.chars().take(cursor).collect();
            let rest: String = note.chars().skip(cursor).collect();
            prop_assert!(at <= edited.chars().count());
            // Ending an empty item drops it with any spaces left on its line; nothing else goes.
            let kept = rest.trim_start_matches([' ', '\t']);
            prop_assert!(edited.ends_with(kept), "{edited:?} ends with {kept:?}");
            let kept_before = edited.chars().take(at).collect::<String>();
            prop_assert!(kept_before.starts_with(typed.rsplit_once('\n').map_or("", |(head, _)| head)));
        }
    }
}
