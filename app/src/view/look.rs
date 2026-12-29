//! How a button looks. Only four ways, all of the same size, so that two buttons side by side
//! never differ for no reason: see "Buttons" in `docs/dev/interface.md`.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::{Styled as _, px};

/// Height of what is clicked or read on one line: buttons, choices, addresses. The same as a
/// row of the menu.
pub(super) const CONTROL: f32 = 28.;
/// Their corners.
pub(super) const CORNER: f32 = 6.;

pub(super) trait Look {
    /// No border nor background until the mouse is over it: in a bar at the top or the bottom,
    /// and for icons alone. As large as the others all the same, to be easy to click.
    fn quiet(self) -> Self;
    /// A thin border on a grey barely above the background: everywhere else in a page,
    /// the settings included.
    fn framed(self) -> Self;
    /// Yellow. What a screen waits for, like starting: never in a bar, never two at once.
    fn main(self) -> Self;
    /// What cannot be undone, only once it was asked for.
    fn risky(self) -> Self;
}

impl Look for Button {
    fn quiet(self) -> Self {
        sized(self.ghost())
    }

    fn framed(self) -> Self {
        sized(self).border_1()
    }

    fn main(self) -> Self {
        sized(self.primary())
    }

    fn risky(self) -> Self {
        sized(self.danger())
    }
}

/// An icon alone is a square.
fn sized(button: Button) -> Button {
    button
        .border_0()
        .h(px(CONTROL))
        .min_w(px(CONTROL))
        .rounded(px(CORNER))
}
