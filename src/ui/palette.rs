//! Colours of Live 12's default theme (Default Dark Neutral Medium), and the bundled font (design 5.3).

use eframe::egui::{Color32, FontData, FontDefinitions, FontFamily, Stroke, Visuals};

use crate::domain::activity::Level;

/// `Desktop`: window background.
pub const WINDOW: Color32 = Color32::from_rgb(0x2a, 0x2a, 0x2a);
/// `SurfaceArea`: list background.
pub const SURFACE: Color32 = Color32::from_rgb(0x24, 0x24, 0x24);
/// `DetailViewBackground`: detail pane.
pub const DETAIL: Color32 = Color32::from_rgb(0x3e, 0x3e, 0x3e);
/// `ControlForeground`: text.
pub const TEXT: Color32 = Color32::from_rgb(0xb5, 0xb5, 0xb5);
/// Headings and bold text in notes: brighter than body text, as Live shows titles.
pub const TEXT_STRONG: Color32 = Color32::from_rgb(0xe8, 0xe8, 0xe8);
/// `TextDisabled` / `SelectionFrame`: secondary text, focus outline.
pub const TEXT_DIM: Color32 = Color32::from_rgb(0x75, 0x75, 0x75);
/// `ControlBackground`: widgets and text fields.
pub const CONTROL: Color32 = Color32::from_rgb(0x1e, 0x1e, 0x1e);
/// `SurfaceHighlight`: hovered rows and widgets.
pub const HIGHLIGHT: Color32 = Color32::from_rgb(0x46, 0x46, 0x46);
/// `ChosenDefault`: Live's orange, for selection and active controls.
pub const ACCENT: Color32 = Color32::from_rgb(0xff, 0xad, 0x56);
/// `ChosenPlay`: Live's green, for what is playing.
pub const PLAYING: Color32 = Color32::from_rgb(0x00, 0xd3, 0x8d);
/// `ChosenRecord`: errors.
pub const ERROR: Color32 = Color32::from_rgb(0xff, 0x55, 0x59);

/// An Overview square's colour: grey for a day without time, then Live's green ([`PLAYING`]) laid
/// over that grey at 30, 55, 80 and 100 % as the time grows.
pub fn activity(level: Level) -> Color32 {
    match level {
        Level::Nothing => Color32::from_rgb(0x33, 0x33, 0x33),
        Level::UnderHalfHour => Color32::from_rgb(0x19, 0x58, 0x43),
        Level::UnderHour => Color32::from_rgb(0x10, 0x84, 0x5e),
        Level::UnderTwoHours => Color32::from_rgb(0x07, 0xb0, 0x78),
        Level::TwoHoursOrMore => PLAYING,
    }
}

const INTER: &[u8] = include_bytes!("../../assets/fonts/Inter-Regular.ttf");
/// Same release as Regular (Inter 4.1), for headings and bold text in notes.
const INTER_SEMIBOLD: &[u8] = include_bytes!("../../assets/fonts/Inter-SemiBold.ttf");

/// The semibold weight; egui cannot embolden a regular font.
pub fn semibold() -> FontFamily {
    FontFamily::Name("semibold".into())
}

/// Dark visuals in the palette's colours.
pub fn visuals() -> Visuals {
    let mut visuals = Visuals::dark();
    visuals.override_text_color = Some(TEXT);
    visuals.panel_fill = WINDOW;
    visuals.window_fill = WINDOW;
    visuals.extreme_bg_color = CONTROL;
    visuals.faint_bg_color = SURFACE;
    visuals.selection.bg_fill = ACCENT.gamma_multiply(0.35);
    visuals.selection.stroke = Stroke::new(1.0, ACCENT);
    visuals.hyperlink_color = ACCENT;
    visuals.error_fg_color = ERROR;
    visuals.warn_fg_color = ACCENT;

    let widgets = &mut visuals.widgets;
    widgets.noninteractive.bg_fill = WINDOW;
    widgets.noninteractive.weak_bg_fill = WINDOW;
    widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    widgets.noninteractive.bg_stroke = Stroke::new(1.0, CONTROL);
    widgets.inactive.bg_fill = CONTROL;
    widgets.inactive.weak_bg_fill = CONTROL;
    widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    widgets.hovered.bg_fill = HIGHLIGHT;
    widgets.hovered.weak_bg_fill = HIGHLIGHT;
    widgets.hovered.bg_stroke = Stroke::new(1.0, TEXT_DIM);
    widgets.active.bg_fill = HIGHLIGHT;
    widgets.active.weak_bg_fill = HIGHLIGHT;
    widgets.active.bg_stroke = Stroke::new(1.0, ACCENT);
    widgets.open.bg_fill = HIGHLIGHT;
    widgets.open.weak_bg_fill = HIGHLIGHT;
    visuals
}

/// Inter as the only font, proportional and monospace (no egui default fonts are compiled in).
pub fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::empty();
    fonts
        .font_data
        .insert("Inter".to_owned(), FontData::from_static(INTER).into());
    fonts.font_data.insert(
        "Inter SemiBold".to_owned(),
        FontData::from_static(INTER_SEMIBOLD).into(),
    );
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts.families.insert(family, vec!["Inter".to_owned()]);
    }
    fonts.families.insert(
        semibold(),
        vec!["Inter SemiBold".to_owned(), "Inter".to_owned()],
    );
    fonts
}
