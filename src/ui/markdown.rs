//! The note preview (design 5): headings in semibold, bullets and numbers, and checkboxes that
//! tick with a click, done items dimmed and struck through, as in a notes app. Drawing only; what
//! each line is comes from [`crate::domain::markdown`].

use eframe::egui::accesskit::Role;
use eframe::egui::{self, Checkbox, Label, RichText, Sense, Stroke, WidgetInfo};

use super::palette;
use crate::domain::markdown::{Block, Span};

/// Indent per nesting level.
const INDENT: f32 = 18.0;
/// Width of the bullet or number column, so item text lines up.
const MARKER: f32 = 18.0;

/// Draws `blocks`; returns the line of a checkbox that was clicked.
pub fn show(ui: &mut egui::Ui, blocks: &[Block]) -> Option<usize> {
    let mut clicked = None;
    ui.spacing_mut().item_spacing.y = 4.0;
    // The preview sits on the text-field colour, which checkboxes use too: outline them.
    let widgets = &mut ui.visuals_mut().widgets;
    widgets.inactive.bg_fill = palette::HIGHLIGHT;
    widgets.inactive.bg_stroke = Stroke::new(1.0, palette::TEXT_DIM);
    widgets.hovered.bg_stroke = Stroke::new(1.0, palette::ACCENT);
    for (index, block) in blocks.iter().enumerate() {
        match block {
            Block::Heading { level, spans } => {
                if index > 0 {
                    ui.add_space(if *level == 1 { 10.0 } else { 6.0 });
                }
                let size = match level {
                    1 => 22.0,
                    2 => 18.0,
                    _ => 15.5,
                };
                line(ui, spans, Some(size));
            }
            Block::Item {
                depth,
                number,
                spans,
            } => {
                ui.horizontal_top(|ui| {
                    ui.add_space(indent(*depth));
                    let marker = number.as_deref().unwrap_or(match depth {
                        0 => "•",
                        1 => "◦",
                        _ => "▪",
                    });
                    ui.add_sized(
                        [MARKER, ui.spacing().interact_size.y * 0.8],
                        Label::new(RichText::new(marker).color(palette::TEXT_DIM)),
                    );
                    ui.vertical(|ui| line(ui, spans, None));
                });
            }
            Block::Task {
                depth,
                line: task_line,
                done,
                text,
            } => {
                ui.horizontal_top(|ui| {
                    ui.add_space(indent(*depth));
                    let mut shown = RichText::new(text);
                    if *done {
                        shown = shown.strikethrough().color(palette::TEXT_DIM);
                    }
                    let mut ticked = *done;
                    // The box and its text are one target, so the whole item ticks.
                    let response = ui.add(Checkbox::new(&mut ticked, shown));
                    if text.is_empty() {
                        // A blank slot still needs a name for screen readers.
                        response.widget_info(|| {
                            WidgetInfo::selected(Role::CheckBox, true, *done, "Empty item")
                        });
                    }
                    if response.clicked() {
                        clicked = Some(*task_line);
                    }
                });
            }
            Block::Text { spans } => line(ui, spans, None),
            Block::Code(text) => {
                ui.label(
                    RichText::new(text)
                        .monospace()
                        .background_color(palette::CONTROL),
                );
            }
            Block::Rule => {
                ui.separator();
            }
            Block::Blank => ui.add_space(6.0),
        }
    }
    clicked
}

/// The left space of an item nested `depth` deep (deeper than 8 stays at 8).
fn indent(depth: usize) -> f32 {
    f32::from(u8::try_from(depth.min(8)).unwrap_or(8)) * INDENT
}

/// One line of styled runs, wrapping at the pane's width. `heading` gives the size of a heading.
fn line(ui: &mut egui::Ui, spans: &[Span], heading: Option<f32>) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for span in spans {
            let mut text = RichText::new(&span.text);
            if let Some(size) = heading {
                text = text
                    .size(size)
                    .family(palette::semibold())
                    .color(palette::TEXT_STRONG);
            }
            if span.bold {
                text = text.family(palette::semibold()).color(palette::TEXT_STRONG);
            }
            if span.italic {
                text = text.italics();
            }
            if span.strike {
                text = text.strikethrough();
            }
            if span.code {
                text = text.background_color(palette::CONTROL);
            }
            match &span.link {
                Some(url) => {
                    ui.hyperlink_to(text, url);
                }
                None => {
                    ui.add(Label::new(text).sense(Sense::empty()));
                }
            }
        }
    });
}
