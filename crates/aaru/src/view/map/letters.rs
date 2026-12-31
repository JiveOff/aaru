//! The letters of the names on the map: those of the game, or Aaru's when it is not found.

use aaru_core::fonts;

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

#[derive(Default)]
pub(super) enum Letters {
    #[default]
    NotAsked,
    Asked,
    OfTheGame,
    Ours,
}

impl Letters {
    pub(super) fn ready(&self) -> bool {
        matches!(self, Self::OfTheGame | Self::Ours)
    }

    pub(super) fn font(&self) -> Font {
        match self {
            Self::OfTheGame => font(fonts::OF_THE_GAME),
            _ => Font {
                weight: FontWeight::SEMIBOLD,
                ..font(fonts::FAMILY)
            },
        }
    }
}

/// A line of text, in one or several colours.
pub(super) struct Line<'a> {
    pub parts: &'a [(SharedString, Hsla)],
    pub size: f32,
    pub height: f32,
    /// How much of it shows, from 0 to 1.
    pub on: f32,
}

impl Line<'_> {
    /// `top` is in the middle of the line.
    pub(super) fn paint(
        &self,
        top: Point<Pixels>,
        letters: &Font,
        window: &mut Window,
        cx: &mut App,
    ) {
        if self.on <= 0. {
            return;
        }
        let mut draw = |by: [f32; 2], color: &dyn Fn(Hsla) -> Hsla| {
            let parts = self.parts.iter();
            let parts: Vec<_> = parts.map(|(text, c)| (text.clone(), color(*c))).collect();
            let text = shape(&parts, self.size, letters, window);
            let start = point(top.x - text.width / 2. + px(by[0]), top.y + px(by[1]));
            let _ = text.paint(start, px(self.height), TextAlign::Left, None, window, cx);
        };
        for by in SHADOW {
            draw(by, &|_| black().opacity(DARK * self.on));
        }
        draw([0.; 2], &|color| color.opacity(self.on));
    }
}

pub(super) fn shape(
    parts: &[(SharedString, Hsla)],
    size: f32,
    letters: &Font,
    window: &Window,
) -> ShapedLine {
    let runs = parts.iter().map(|(text, color)| TextRun {
        len: text.len(),
        font: letters.clone(),
        color: *color,
        background_color: None,
        underline: None,
        strikethrough: None,
    });
    let runs: Vec<TextRun> = runs.collect();
    let text: String = parts.iter().map(|(text, _)| text.as_ref()).collect();
    let system = window.text_system();
    system.shape_line(text.into(), px(size), &runs, None)
}

impl Stats {
    /// Read once, when the map is first opened.
    pub(super) fn ask_letters(&mut self, cx: &mut Context<Self>) {
        let letters = &mut self.map_view.letters;
        if !matches!(letters, Letters::NotAsked) {
            return;
        }
        *letters = Letters::Asked;
        cx.spawn(async move |this, cx| {
            let read = cx
                .background_executor()
                .spawn(async { fonts::of_the_game() });
            let read = read.await;
            let _ = this.update(cx, |this, cx| {
                let system = cx.text_system();
                let added = read.is_some_and(|file| system.add_fonts(vec![file.into()]).is_ok());
                let known = |name: &String| name == fonts::OF_THE_GAME;
                let found = added && system.all_font_names().iter().any(known);
                this.map_view.letters = if found {
                    Letters::OfTheGame
                } else {
                    Letters::Ours
                };
                cx.notify();
            });
        })
        .detach();
    }
}
