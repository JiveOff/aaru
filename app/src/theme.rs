//! Palette sombre et neutre, une seule couleur d'accent.

use aaru_core::combat::Element;
use aaru_core::origins::Origin;
use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::{App, Hsla, px, rgb, rgba};

pub fn background() -> Hsla {
    rgb(0x0f1011).into()
}
pub fn sidebar() -> Hsla {
    rgb(0x08090a).into()
}
pub fn raised() -> Hsla {
    rgb(0x161718).into()
}
pub fn hover() -> Hsla {
    rgba(0xffffff0a).into()
}
pub fn selected() -> Hsla {
    rgba(0xffffff12).into()
}
pub fn border() -> Hsla {
    rgb(0x23252a).into()
}
pub fn text() -> Hsla {
    rgb(0xf7f8f8).into()
}
pub fn secondary() -> Hsla {
    rgb(0xd0d6e0).into()
}
pub fn muted() -> Hsla {
    rgb(0x8a8f98).into()
}
pub fn accent() -> Hsla {
    rgb(0x7170ff).into()
}
pub fn green() -> Hsla {
    rgb(0x4cb782).into()
}
pub fn yellow() -> Hsla {
    rgb(0xf2c94c).into()
}
pub fn orange() -> Hsla {
    rgb(0xff9d5c).into()
}
pub fn red() -> Hsla {
    rgb(0xeb5757).into()
}

pub fn element(element: Element) -> Hsla {
    match element {
        Element::Pyro => rgb(0xef7938),
        Element::Hydro => rgb(0x4cc2f1),
        Element::Dendro => rgb(0xa5c83b),
        Element::Electro => rgb(0xaf8ec1),
        Element::Cryo => rgb(0x9fd6e3),
        Element::Anemo => rgb(0x74c2a8),
        Element::Geo => rgb(0xfab632),
        Element::Physical | Element::Other(_) => rgb(0x8a8f98),
    }
    .into()
}

pub fn origin(origin: Origin) -> Hsla {
    match origin {
        Origin::Attack => rgb(0xd0d6e0),
        Origin::Skill => rgb(0x4cc2f1),
        Origin::Burst => rgb(0x7170ff),
        Origin::Passive => rgb(0x4cb782),
        Origin::Other => rgb(0x8a8f98),
    }
    .into()
}

/// Accorde les composants tout faits (boutons, interrupteurs, barre de titre).
pub fn apply(cx: &mut App) {
    Theme::change(ThemeMode::Dark, None, cx);
    Theme::update(cx, |theme| {
        theme.font_size = px(13.);
        theme.radius = px(6.);
        theme.background = background();
        theme.foreground = text();
        theme.border = border();
        theme.muted_foreground = muted();
        theme.primary = accent();
        theme.title_bar = sidebar();
        theme.title_bar_border = border();
    });
}
