//! Notes as the preview shows them (design 5): Markdown read line by line, the way a notes app
//! treats text (a new line is a new line), for what notes use: headings, bullets, numbered items,
//! checkboxes, and bold, italic, struck, code and links inside a line. Anything else shows as its
//! text, so nothing written disappears. Also the two edits the preview and editor make to the text:
//! ticking a checkbox, and Enter continuing a list.

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

/// A line of the preview.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    /// `#`, `##`, `###` (deeper levels show as 3).
    Heading {
        /// 1 to 3.
        level: u8,
        /// Its text.
        spans: Vec<Span>,
    },
    /// A bullet or numbered item.
    Item {
        /// Nesting: 0 at the margin, one more per two spaces of indent.
        depth: usize,
        /// `None` for a bullet, else the number as written (`"3."`).
        number: Option<String>,
        /// Its text.
        spans: Vec<Span>,
    },
    /// A checkbox item, `- [ ]` or `- [x]`, with nothing after it allowed.
    Task {
        /// Nesting, as for items.
        depth: usize,
        /// Its line in the text, for [`toggle_task`].
        line: usize,
        /// Ticked.
        done: bool,
        /// Its text, plain: formatting marks are dropped.
        text: String,
    },
    /// Any other line.
    Text {
        /// Its text.
        spans: Vec<Span>,
    },
    /// A line inside a fenced code block, as written.
    Code(String),
    /// `---`, `***` or `___`.
    Rule,
    /// An empty line.
    Blank,
}

/// A run of text with one style.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent Markdown styles that combine freely"
)]
pub struct Span {
    /// The text shown.
    pub text: String,
    /// `**bold**`.
    pub bold: bool,
    /// `*italic*`.
    pub italic: bool,
    /// `~~struck~~`.
    pub strike: bool,
    /// `` `code` ``.
    pub code: bool,
    /// Where it links, for `[text](url)`, `<url>` and a bare `http(s)://` address.
    pub link: Option<String>,
}

/// The preview of `text`, one block per line (fence lines themselves are not shown).
pub fn blocks(text: &str) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut in_fence = false;
    for (index, line) in lines(text).enumerate() {
        if is_fence(line) {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            blocks.push(Block::Code(line.to_owned()));
            continue;
        }
        blocks.push(block(index, line));
    }
    blocks
}

fn block(index: usize, line: &str) -> Block {
    if line.trim().is_empty() {
        return Block::Blank;
    }
    if is_rule(line) {
        return Block::Rule;
    }
    if let Some((level, rest)) = heading(line) {
        return Block::Heading {
            level,
            spans: spans(rest),
        };
    }
    if let Some(item) = ListLine::parse(line) {
        let content = line.get(item.content..).unwrap_or_default();
        return match item.task {
            Some(task) => Block::Task {
                depth: item.depth,
                line: index,
                done: task.done,
                text: spans(content).into_iter().map(|span| span.text).collect(),
            },
            None => Block::Item {
                depth: item.depth,
                number: item
                    .marker
                    .number()
                    .map(|(number, delimiter)| format!("{number}{delimiter}")),
                spans: spans(content),
            },
        };
    }
    Block::Text { spans: spans(line) }
}

/// `text` with the checkbox on `line` ticked or unticked; `None` if that line has no checkbox.
/// Only the character between the brackets changes.
pub fn toggle_task(text: &str, line: usize) -> Option<String> {
    let mut offset = 0;
    let mut in_fence = false;
    for (index, current) in lines(text).enumerate() {
        if is_fence(current) {
            in_fence = !in_fence;
        } else if index == line {
            let task = ListLine::parse(current)
                .filter(|_| !in_fence)
                .and_then(|item| item.task)?;
            let at = offset + task.mark;
            let mark = if task.done { " " } else { "x" };
            let mut toggled = text.to_owned();
            toggled.replace_range(at..=at, mark);
            return Some(toggled);
        }
        offset += current.len() + line_break_len(text, offset + current.len());
    }
    None
}

/// What Enter does at `cursor` (a character index) when it is in a list item, as in a notes app:
/// the next line starts with the same marker (a fresh checkbox, the next number); on an item with
/// nothing typed after its marker, the marker goes and the list ends. `None` outside a list, where
/// Enter is a plain new line. Returns the new text and where the cursor goes.
pub fn continue_list(text: &str, cursor: usize) -> Option<(String, usize)> {
    let at = text
        .char_indices()
        .nth(cursor)
        .map_or(text.len(), |(byte, _)| byte);
    let start = text.get(..at)?.rfind('\n').map_or(0, |newline| newline + 1);
    let end = text
        .get(at..)?
        .find('\n')
        .map_or(text.len(), |newline| at + newline);
    let line = text.get(start..end)?.trim_end_matches('\r');
    let in_fence = lines(text.get(..start)?)
        .filter(|line| is_fence(line))
        .count()
        % 2
        == 1;
    if in_fence {
        return None;
    }
    if is_rule(line) {
        return None;
    }
    let item = ListLine::parse(line)?;
    if at < start + item.content {
        return None;
    }
    let content = line.get(item.content..).unwrap_or_default();
    let mut edited = String::with_capacity(text.len() + 8);
    if content.trim().is_empty() {
        // An empty item: end the list where it is.
        edited.push_str(text.get(..start)?);
        edited.push_str(text.get(start + line.len()..)?);
        return Some((edited, text.get(..start)?.chars().count()));
    }
    let indent = line.get(..item.indent).unwrap_or_default();
    let marker = match item.marker {
        Marker::Bullet(bullet) => bullet.to_string(),
        Marker::Number(number, delimiter) => format!("{}{delimiter}", number.saturating_add(1)),
    };
    let task = if item.task.is_some() { "[ ] " } else { "" };
    let prefix = format!("\n{indent}{marker} {task}");
    edited.push_str(text.get(..at)?);
    edited.push_str(&prefix);
    edited.push_str(text.get(at..)?);
    Some((edited, cursor + prefix.chars().count()))
}

/// Lines without their line breaks (`\n` or `\r\n`).
fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.split('\n').map(|line| line.trim_end_matches('\r'))
}

/// The length of the line break at byte `at` (0 at the end of the text).
fn line_break_len(text: &str, at: usize) -> usize {
    match text.get(at..) {
        Some(rest) if rest.starts_with("\r\n") => 2,
        Some(rest) if rest.starts_with('\n') => 1,
        _ => 0,
    }
}

/// A fence opens or closes a code block. Backticks after the opening ones make it inline code
/// (`` ```128 bpm``` ``), as in `CommonMark`.
fn is_fence(line: &str) -> bool {
    let line = line.trim_start();
    let backticks = line.starts_with("```") && !line.trim_start_matches('`').contains('`');
    backticks || line.starts_with("~~~")
}

fn is_rule(line: &str) -> bool {
    let marks: String = line.chars().filter(|char| !char.is_whitespace()).collect();
    marks.len() >= 3
        && ['-', '*', '_']
            .iter()
            .any(|mark| marks.chars().all(|char| char == *mark))
}

/// `# text` to `###### text`: the level (at most 3) and the text.
fn heading(line: &str) -> Option<(u8, &str)> {
    let trimmed = line.trim_start();
    let hashes = trimmed.chars().take_while(|char| *char == '#').count();
    let rest = trimmed.get(hashes..)?;
    if !(1..=6).contains(&hashes) || !(rest.is_empty() || rest.starts_with(' ')) {
        return None;
    }
    let level = u8::try_from(hashes.min(3)).ok()?;
    Some((level, rest.trim()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Marker {
    Bullet(char),
    Number(u64, char),
}

impl Marker {
    fn number(self) -> Option<(u64, char)> {
        match self {
            Self::Bullet(_) => None,
            Self::Number(number, delimiter) => Some((number, delimiter)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TaskBox {
    done: bool,
    /// Byte of the character between the brackets.
    mark: usize,
}

/// A list line taken apart; byte offsets into the line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ListLine {
    /// End of the leading spaces and tabs.
    indent: usize,
    depth: usize,
    marker: Marker,
    task: Option<TaskBox>,
    /// Start of the item's text.
    content: usize,
}

impl ListLine {
    fn parse(line: &str) -> Option<Self> {
        let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
        let columns: usize = line
            .get(..indent)?
            .chars()
            .map(|char| if char == '\t' { 4 } else { 1 })
            .sum();
        let rest = line.get(indent..)?;
        let (marker, marker_len) =
            if let Some(bullet) = rest.chars().next().filter(|char| "-*+".contains(*char)) {
                (Marker::Bullet(bullet), 1)
            } else {
                let digits = rest.chars().take_while(char::is_ascii_digit).count();
                let delimiter = rest.get(digits..)?.chars().next()?;
                if !(1..=9).contains(&digits) || !".)".contains(delimiter) {
                    return None;
                }
                let number = rest.get(..digits)?.parse().ok()?;
                (Marker::Number(number, delimiter), digits + 1)
            };
        let after = rest.get(marker_len..)?;
        if !(after.is_empty() || after.starts_with(' ')) {
            return None;
        }
        let mut content = indent + marker_len + usize::from(!after.is_empty());
        let task = line.get(content..).and_then(|text| {
            let mark = text.get(1..2)?;
            let closes = text.get(2..3) == Some("]");
            let ends = text
                .get(3..)
                .is_some_and(|tail| tail.is_empty() || tail.starts_with(' '));
            (text.starts_with('[') && closes && ends && [" ", "x", "X"].contains(&mark)).then(
                || TaskBox {
                    done: mark != " ",
                    mark: content + 1,
                },
            )
        });
        if task.is_some() {
            content = (content + 4).min(line.len());
        }
        Some(Self {
            indent,
            depth: columns / 2,
            marker,
            task,
            content,
        })
    }
}

/// The styled runs of one line's text.
fn spans(text: &str) -> Vec<Span> {
    let mut spans = Vec::new();
    let mut style = Span::default();
    let inline = inline_only(text);
    for event in Parser::new_ext(&inline, Options::ENABLE_STRIKETHROUGH) {
        match event {
            Event::Start(Tag::Strong) => style.bold = true,
            Event::End(TagEnd::Strong) => style.bold = false,
            Event::Start(Tag::Emphasis) => style.italic = true,
            Event::End(TagEnd::Emphasis) => style.italic = false,
            Event::Start(Tag::Strikethrough) => style.strike = true,
            Event::End(TagEnd::Strikethrough) => style.strike = false,
            Event::Start(Tag::Link { dest_url, .. }) => style.link = Some(dest_url.into_string()),
            Event::End(TagEnd::Link) => style.link = None,
            Event::Text(text) | Event::Html(text) | Event::InlineHtml(text) => {
                push_text(&mut spans, &style, &text);
            }
            Event::Code(text) => push(
                &mut spans,
                Span {
                    text: text.into_string(),
                    code: true,
                    ..style.clone()
                },
            ),
            Event::SoftBreak | Event::HardBreak => push_text(&mut spans, &style, " "),
            _ => {}
        }
    }
    spans
}

/// `text` (one line, indent dropped) with the marks the parser would swallow escaped, so it reads
/// only the inline syntax and every character stays: `> a`, `# a`, `- a`, `1. a`, `---`, a link
/// definition `[a]: url` and an image `![a](b)` show as written.
fn inline_only(text: &str) -> String {
    let text = text.trim_start();
    let images_kept = text.replace("![", "!\\[");
    let text = images_kept.as_str();
    if text.starts_with('[') && text.contains("]:") {
        return format!("\\{text}");
    }
    let first = text.chars().next();
    let blocky_first = match first {
        Some('>' | '#') => true,
        Some('-' | '+' | '*') => ListLine::parse(text).is_some() || is_rule(text),
        Some('_') => is_rule(text),
        _ => false,
    };
    if blocky_first {
        return format!("\\{text}");
    }
    if let Some(item) = ListLine::parse(text)
        && let Marker::Number(..) = item.marker
    {
        let digits = text.chars().take_while(char::is_ascii_digit).count();
        let (number, rest) = text.split_at(digits);
        return format!("{number}\\{rest}");
    }
    text.to_owned()
}

/// Text, with bare `http(s)://` addresses made links.
fn push_text(spans: &mut Vec<Span>, style: &Span, text: &str) {
    if style.link.is_some() {
        push(
            spans,
            Span {
                text: text.to_owned(),
                ..style.clone()
            },
        );
        return;
    }
    let mut rest = text;
    while let Some(start) = ["https://", "http://"]
        .iter()
        .filter_map(|scheme| rest.find(scheme))
        .min()
    {
        let end = rest
            .get(start..)
            .and_then(|tail| tail.find(char::is_whitespace))
            .map_or(rest.len(), |length| start + length);
        let address = rest.get(start..end).unwrap_or_default();
        let address = address.trim_end_matches(['.', ',', ')', ';', ':', '!', '?']);
        let (before, after) = (
            rest.get(..start).unwrap_or_default(),
            rest.get(start + address.len()..).unwrap_or_default(),
        );
        push(
            spans,
            Span {
                text: before.to_owned(),
                ..style.clone()
            },
        );
        push(
            spans,
            Span {
                text: address.to_owned(),
                link: Some(address.to_owned()),
                ..style.clone()
            },
        );
        rest = after;
    }
    push(
        spans,
        Span {
            text: rest.to_owned(),
            ..style.clone()
        },
    );
}

/// Adds `span`, joined to the last one when the style is the same.
fn push(spans: &mut Vec<Span>, span: Span) {
    if span.text.is_empty() {
        return;
    }
    if let Some(last) = spans.last_mut() {
        let same = Span {
            text: last.text.clone(),
            ..span.clone()
        } == *last;
        if same {
            last.text.push_str(&span.text);
            return;
        }
    }
    spans.push(span);
}

#[cfg(test)]
mod tests;
