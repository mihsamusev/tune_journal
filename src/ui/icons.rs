//! Small icon buttons: play, pause, stop, a blue folder, a Live set, a pencil, arrows and a cross. The icons are drawn with egui
//! shapes, so they need no font glyphs or image files, look the same on every machine, and copy no
//! other app's artwork (they only resemble the folder and set file icons people know).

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
    /// Rename the project.
    Rename,
    /// Start timing the project.
    StartTimer,
    /// Pause the running timer.
    PauseTimer,
    /// Resume the paused timer.
    ResumeTimer,
    /// Stop the timer, keeping its time.
    StopTimer,
    /// Move a track up its label's tracklist.
    MoveUp,
    /// Move a track down its label's tracklist.
    MoveDown,
    /// Go to a label's track in Projects mode.
    ShowProject,
    /// Take a track off its label.
    RemoveFromLabel,
    /// Go to a project's label in Labels mode.
    ShowLabel,
}

impl Icon {
    /// What clicking it does: its hover text, and its name for screen readers and tests.
    pub fn action(self) -> &'static str {
        match self {
            Self::Play => "Play",
            Self::Pause => "Pause",
            Self::Folder => "Open in Finder",
            Self::Set => "Open in Ableton",
            Self::Rename => "Rename",
            Self::StartTimer => "Start timer",
            Self::PauseTimer => "Pause timer",
            Self::ResumeTimer => "Resume timer",
            Self::StopTimer => "Stop timer",
            Self::MoveUp => "Move up",
            Self::MoveDown => "Move down",
            Self::ShowProject => "Show project",
            Self::RemoveFromLabel => "Remove from label",
            Self::ShowLabel => "Show label",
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

/// Set page, its edge and folded corner.
const SET_PAGE: Color32 = Color32::from_rgb(0x16, 0x16, 0x16);
const SET_EDGE: Color32 = Color32::from_rgb(0x6a, 0x6a, 0x6a);
/// Clips on the set page: left and top edge (as parts of the page) and colour, in three tracks.
const SET_CLIPS: [(f32, f32, Color32); 8] = [
    (0.22, 0.48, Color32::from_rgb(0x1a, 0xa8, 0x96)),
    (0.22, 0.58, Color32::from_rgb(0x1a, 0xa8, 0x96)),
    (0.22, 0.78, Color32::from_rgb(0x2f, 0xe3, 0x9b)),
    (0.48, 0.58, Color32::from_rgb(0xe8, 0x1a, 0xd8)),
    (0.48, 0.68, Color32::from_rgb(0xf5, 0x8a, 0x95)),
    (0.48, 0.78, Color32::from_rgb(0xf5, 0x8a, 0x95)),
    (0.72, 0.68, Color32::from_rgb(0x7d, 0x5c, 0xe0)),
    (0.72, 0.86, Color32::from_rgb(0xc3, 0xb2, 0xe8)),
];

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
        // The set is a tall page with detail on it, so it gets more of the button than the others.
        let side = if icon == Icon::Set {
            height - 3.0
        } else {
            height - 8.0
        };
        let area = Rect::from_center_size(rect.center(), vec2(side, side));
        paint(ui.painter(), area, icon, visuals.fg_stroke.color);
    }
    response.on_hover_text(icon.action())
}

/// A small filled circle in `colour`, for status (Live running).
pub fn dot(ui: &mut egui::Ui, colour: Color32) -> Response {
    let size = ui.spacing().interact_size.y * 0.5;
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    ui.painter()
        .circle_filled(rect.center(), size * 0.4, colour);
    response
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
        Icon::Play | Icon::StartTimer | Icon::ResumeTimer => {
            let points = vec![at(0.15, 0.0), at(0.15, 1.0), at(1.0, 0.5)];
            painter.add(Shape::convex_polygon(points, ink, Stroke::NONE));
        }
        Icon::Pause | Icon::PauseTimer => {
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
        Icon::StopTimer => {
            painter.rect_filled(Rect::from_min_max(at(0.1, 0.1), at(0.9, 0.9)), 1.0, ink);
        }
        Icon::MoveUp => {
            let points = vec![at(0.5, 0.15), at(0.95, 0.8), at(0.05, 0.8)];
            painter.add(Shape::convex_polygon(points, ink, Stroke::NONE));
        }
        Icon::MoveDown => {
            let points = vec![at(0.05, 0.2), at(0.95, 0.2), at(0.5, 0.85)];
            painter.add(Shape::convex_polygon(points, ink, Stroke::NONE));
        }
        Icon::ShowProject | Icon::ShowLabel => {
            let stroke = Stroke::new(2.0, ink);
            painter.line_segment([at(0.05, 0.5), at(0.9, 0.5)], stroke);
            painter.line_segment([at(0.55, 0.15), at(0.92, 0.5)], stroke);
            painter.line_segment([at(0.55, 0.85), at(0.92, 0.5)], stroke);
        }
        Icon::RemoveFromLabel => {
            let stroke = Stroke::new(2.0, ink);
            painter.line_segment([at(0.15, 0.15), at(0.85, 0.85)], stroke);
            painter.line_segment([at(0.85, 0.15), at(0.15, 0.85)], stroke);
        }
        Icon::Rename => {
            // A pencil lying from bottom left (its tip) to top right.
            let body = vec![
                at(0.12, 0.72),
                at(0.82, 0.02),
                at(0.98, 0.18),
                at(0.28, 0.88),
            ];
            painter.add(Shape::convex_polygon(body, ink, Stroke::NONE));
            let tip = vec![at(0.05, 0.95), at(0.12, 0.72), at(0.28, 0.88)];
            painter.add(Shape::convex_polygon(tip, ink, Stroke::NONE));
        }
        Icon::Set => {
            // Like a Live set's document icon: a dark page, its corner folded over in grey, and
            // coloured clips stepping down to the right as in an arrangement. Shapes only.
            let page =
                Rect::from_center_size(area.center(), vec2(area.height() * 0.76, area.height()));
            let at = |x: f32, y: f32| {
                pos2(
                    page.left() + x * page.width(),
                    page.top() + y * page.height(),
                )
            };
            let outline: Vec<Pos2> = vec![
                at(0.0, 0.0),
                at(0.68, 0.0),
                at(1.0, 0.24),
                at(1.0, 1.0),
                at(0.0, 1.0),
            ];
            painter.add(Shape::convex_polygon(
                outline,
                SET_PAGE,
                Stroke::new(1.0, SET_EDGE),
            ));
            let fold = vec![at(0.68, 0.0), at(1.0, 0.24), at(0.68, 0.24)];
            painter.add(Shape::convex_polygon(fold, SET_EDGE, Stroke::NONE));
            for (left, top, colour) in SET_CLIPS {
                let clip = Rect::from_min_max(at(left, top), at(left + 0.22, top + 0.07));
                painter.rect_filled(clip, 0.0, colour);
            }
        }
    }
}
