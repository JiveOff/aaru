//! How the names on the map are written.

use super::*;

/// Around the letters, in pixels: the pins under them are as white as they are.
const SHADOW: [[f32; 2]; 8] = [
    [0., -1.],
    [1., 0.],
    [-1., 0.],
    [0., 1.],
    [1.5, 1.5],
    [-1.5, 1.5],
    [0., 2.5],
    [0., -2.],
];
const DARK: f32 = 0.16;
/// Chosen by the maintainer on a capture, over bold and over the letters of the game.
const WEIGHT: FontWeight = FontWeight::SEMIBOLD;

/// A line of text.
pub(super) struct Line<'a> {
    pub text: &'a SharedString,
    pub color: Hsla,
    pub size: f32,
    pub height: f32,
    /// How much of it shows, from 0 to 1.
    pub on: f32,
}

impl Line<'_> {
    /// `top` is in the middle of the line.
    pub(super) fn paint(&self, top: Point<Pixels>, window: &mut Window, cx: &mut App) {
        if self.on <= 0. {
            return;
        }
        let mut draw = |by: [f32; 2], color: Hsla| {
            let text = shape(self.text, color, self.size, window);
            let start = point(top.x - text.width / 2. + px(by[0]), top.y + px(by[1]));
            let _ = text.paint(start, px(self.height), TextAlign::Left, None, window, cx);
        };
        for by in SHADOW {
            draw(by, black().opacity(DARK * self.on));
        }
        draw([0.; 2], self.color.opacity(self.on));
    }
}

pub(super) fn shape(text: &SharedString, color: Hsla, size: f32, window: &Window) -> ShapedLine {
    let run = TextRun {
        len: text.len(),
        font: Font {
            weight: WEIGHT,
            ..window.text_style().font()
        },
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let system = window.text_system();
    system.shape_line(text.clone(), px(size), &[run], None)
}
