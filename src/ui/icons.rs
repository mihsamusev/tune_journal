//! Small icon buttons: play, pause, a blue folder and a generic set. The icons are drawn with egui
//! shapes, so they need no font glyphs or image files, look the same on every machine, and copy no
//! other app's artwork (they only resemble the folder and document icons people know).

use eframe::egui::{
    self, Color32, Painter, Pos2, Rect, Response, Role, Sense, Shape, Stroke, StrokeKind,
    WidgetInfo, pos2, vec2,
};

use super::palette;

/// An icon, and so what its button does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    /// Play a bounce in the app.
    Play,
    /// Pause it; Play continues from there.
    Pause,
    /// Open the project folder in Finder.
    Folder,
    /// Open a set in Ableton.
    Set,
}

impl Icon {
    /// What clicking it does: its hover text, and its name for screen readers and tests.
    pub fn action(self) -> &'static str {
        match self {
            Self::Play => "Play",
            Self::Pause => "Pause",
            Self::Folder => "Open in Finder",
            Self::Set => "Open in Ableton",
        }
    }
}

/// Play while stopped, Pause while playing.
pub fn play_or_pause(playing: bool) -> Icon {
    if playing { Icon::Pause } else { Icon::Play }
}

/// Folder blue, back panel and tab.
const FOLDER_BACK: Color32 = Color32::from_rgb(0x4a, 0x9c, 0xe0);
/// Folder blue, front panel.
const FOLDER_FRONT: Color32 = Color32::from_rgb(0x74, 0xbd, 0xf4);

/// A button the size of a text button's height, showing `icon`. Hovering says what it does.
pub fn button(ui: &mut egui::Ui, icon: Icon) -> Response {
    let height = ui.spacing().interact_size.y;
    let (rect, response) = ui.allocate_exact_size(vec2(height + 6.0, height), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), icon.action()));
    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact(&response);
        ui.painter().rect(
            rect.expand(visuals.expansion),
            visuals.corner_radius,
            visuals.weak_bg_fill,
            visuals.bg_stroke,
            StrokeKind::Inside,
        );
        let side = height - 8.0;
        let area = Rect::from_center_size(rect.center(), vec2(side, side));
        paint(ui.painter(), area, icon, visuals.fg_stroke.color);
    }
    response.on_hover_text(icon.action())
}

/// Draws `icon` inside the square `area`; `ink` is the button's text colour.
fn paint(painter: &Painter, area: Rect, icon: Icon, ink: Color32) {
    let at = |x: f32, y: f32| {
        pos2(
            area.left() + x * area.width(),
            area.top() + y * area.height(),
        )
    };
    match icon {
        Icon::Play => {
            let points = vec![at(0.15, 0.0), at(0.15, 1.0), at(1.0, 0.5)];
            painter.add(Shape::convex_polygon(points, ink, Stroke::NONE));
        }
        Icon::Pause => {
            // Green: it is what plays.
            for left in [0.1, 0.6] {
                let bar = Rect::from_min_max(at(left, 0.0), at(left + 0.3, 1.0));
                painter.rect_filled(bar, 1.0, palette::PLAYING);
            }
        }
        Icon::Folder => {
            let tab = Rect::from_min_max(at(0.0, 0.05), at(0.45, 0.35));
            painter.rect_filled(tab, 1.5, FOLDER_BACK);
            let back = Rect::from_min_max(at(0.0, 0.2), at(1.0, 0.95));
            painter.rect_filled(back, 1.5, FOLDER_BACK);
            let front = Rect::from_min_max(at(0.0, 0.35), at(1.0, 0.95));
            painter.rect_filled(front, 1.5, FOLDER_FRONT);
        }
        Icon::Set => {
            // A page with a folded corner and a few lanes on it: a document, not anyone's logo.
            let stroke = Stroke::new(1.2, ink);
            let page: Vec<Pos2> = vec![
                at(0.15, 0.0),
                at(0.6, 0.0),
                at(0.85, 0.25),
                at(0.85, 1.0),
                at(0.15, 1.0),
            ];
            painter.add(Shape::closed_line(page, stroke));
            painter.add(Shape::line(
                vec![at(0.6, 0.0), at(0.6, 0.25), at(0.85, 0.25)],
                stroke,
            ));
            for (y, end) in [(0.5, 0.7), (0.65, 0.55), (0.8, 0.7)] {
                painter.line_segment([at(0.3, y), at(end, y)], stroke);
            }
        }
    }
}
