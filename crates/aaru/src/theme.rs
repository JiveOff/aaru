//! Dark, neutral palette with a single accent colour.

use std::borrow::Cow;

use aaru_core::combat::Element;
use aaru_core::combat::origins::Origin;
use aaru_core::combat::reactions::Reaction;
use aaru_core::combat::training::Verdict;
use aaru_core::fonts;
use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::{App, Background, Hsla, linear_color_stop, linear_gradient, px, rgb, rgba};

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
/// Behind the examples, in place of the game or the desktop: a grey without any tint, light
/// enough for the overlay's dark blocks to stand out.
pub fn scenery() -> Background {
    linear_gradient(
        180.,
        linear_color_stop(rgb(0x303030), 0.),
        linear_color_stop(rgb(0x1c1c1c), 1.),
    )
}
/// Around a control: a button, an address, a row of choices. The library gives the same to
/// its own fields.
pub fn edge() -> Hsla {
    rgb(0x2f2f2f).into()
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
/// What is active, selected or filling up. The only one: no other colour plays this part.
pub fn accent() -> Hsla {
    yellow()
}
/// Tells a kind of data from others, like 4 stars. Never for what is active.
pub fn violet() -> Hsla {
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
        Origin::Attack => secondary(),
        Origin::Skill => element(Element::Hydro),
        Origin::Burst => violet(),
        Origin::Passive => green(),
        Origin::Other => muted(),
    }
}

pub fn reaction(reaction: Reaction) -> Hsla {
    match reaction {
        Reaction::Overloaded | Reaction::Burning => element(Element::Pyro),
        Reaction::Vaporize | Reaction::Melt => orange(),
        Reaction::Bloom | Reaction::Burgeon | Reaction::Hyperbloom => element(Element::Dendro),
        Reaction::Quicken | Reaction::Aggravate | Reaction::Spread => green(),
        Reaction::Frozen | Reaction::Shatter => element(Element::Cryo),
        Reaction::ElectroCharged | Reaction::Superconduct => element(Element::Electro),
        Reaction::Swirl | Reaction::StellarSwirl => element(Element::Anemo),
        Reaction::Crystallize | Reaction::LunarCrystallize => element(Element::Geo),
        Reaction::LunarCharged | Reaction::LunarBloom => element(Element::Hydro),
        Reaction::StellarConduct => violet(),
        Reaction::Unknown(_) => muted(),
    }
}

pub fn verdict(verdict: Verdict) -> Hsla {
    match verdict {
        Verdict::Good => green(),
        Verdict::Late(_) | Verdict::Short => orange(),
        Verdict::Skipped => red(),
        Verdict::Unseen => muted(),
    }
}

/// Matches the ready-made components (buttons, switches, title bar).
pub fn apply(cx: &mut App) {
    let files = fonts::FILES.map(|(_, _, content)| Cow::Borrowed(content));
    let family = match cx.text_system().add_fonts(files.into()) {
        Ok(()) => Some(fonts::FAMILY.into()),
        Err(error) => {
            eprintln!("Cannot use the font of Aaru, the system's instead: {error:#}");
            None
        }
    };
    Theme::change(ThemeMode::Dark, None, cx);
    Theme::update(cx, |theme| {
        if let Some(family) = family {
            theme.font_family = family;
        }
        theme.font_size = px(13.);
        theme.radius = px(6.);
        theme.background = background();
        theme.foreground = text();
        theme.border = border();
        theme.muted_foreground = muted();
        theme.primary = accent();
        theme.button_primary = accent();
        theme.button_primary_hover = accent().blend(gpui_kit::white().opacity(0.2));
        theme.button_primary_active = accent().blend(gpui_kit::black().opacity(0.15));
        theme.link = accent();
        theme.link_hover = theme.button_primary_hover;
        theme.link_active = theme.button_primary_active;
        // Barely above the background: the window stays black.
        theme.input = edge();
        theme.button = raised();
        theme.button_hover = rgb(0x202123).into();
        theme.button_active = rgb(0x28292c).into();
        theme.selection = accent().opacity(0.3);
        theme.title_bar = sidebar();
        theme.title_bar_border = border();
    });
}
