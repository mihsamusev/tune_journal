//! The app's icon (design 10, colours from 5.3): drawn with egui shapes like the other icons, and rendered to
//! `tests/snapshots/app_icon.png` by an image test. `scripts/bundle.sh` turns that PNG into the
//! bundle's `.icns`.

use eframe::egui::{CornerRadius, Painter, Pos2, Rect, Stroke, StrokeKind, Vec2, pos2, vec2};

use super::palette;

/// Bar heights of the waveform, as fractions of the tallest.
const BARS: [f32; 7] = [0.35, 0.6, 0.9, 1.0, 0.75, 0.5, 0.3];

/// Paints the icon in `canvas` (a square): a dark rounded tile on Apple's icon grid (a margin of
/// about a tenth), a waveform in the accent colour, and Live's green "playing" dot.
pub fn paint(painter: &Painter, canvas: Rect) {
    let side = canvas.width();
    let tile = canvas.shrink(side * 0.098);
    let unit = tile.width();
    painter.rect(
        tile,
        CornerRadius::same(corner(unit * 0.225)),
        palette::CONTROL,
        Stroke::new(unit * 0.012, palette::HIGHLIGHT),
        StrokeKind::Inside,
    );

    let bar_width = unit * 0.075;
    let gap = unit * 0.045;
    let tallest = unit * 0.5;
    let total = BARS.iter().map(|_| bar_width + gap).sum::<f32>() - gap;
    let centre = tile.center() + vec2(0.0, unit * 0.04);
    let mut x = centre.x - total / 2.0;
    for height in BARS {
        let bar = Rect::from_center_size(
            pos2(x + bar_width / 2.0, centre.y),
            Vec2::new(bar_width, tallest * height),
        );
        let round = CornerRadius::same(corner(bar_width / 2.0));
        painter.rect_filled(bar, round, palette::ACCENT);
        x += bar_width + gap;
    }

    let dot: Pos2 = tile.right_top() + vec2(-unit * 0.17, unit * 0.17);
    painter.circle_filled(dot, unit * 0.055, palette::PLAYING);
}

/// A corner radius in whole points, as egui stores them.
fn corner(radius: f32) -> u8 {
    // The icon is drawn at most 1024 points across, so radii stay well inside a u8.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "0..=255 by the clamp"
    )]
    let radius = radius.round().clamp(0.0, 255.0) as u8;
    radius
}
