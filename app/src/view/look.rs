//! How a button looks. Only four ways, each with its size, so that two buttons side by side
//! never differ for no reason: see "Buttons" in `docs/dev/interface.md`.

use gpui_kit::Styled as _;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};

pub(super) trait Look {
    /// No background until the mouse is over it: the bar at the top of a page, the heading of
    /// a list, and icons alone.
    fn quiet(self) -> Self;
    /// Filled: in the settings and in the middle of a page.
    fn solid(self) -> Self;
    /// What the page is for. Never two at once.
    fn main(self) -> Self;
    /// What cannot be undone, only once it was asked for.
    fn risky(self) -> Self;
}

impl Look for Button {
    fn quiet(self) -> Self {
        self.ghost().small()
    }

    fn solid(self) -> Self {
        self.secondary().border_0()
    }

    fn main(self) -> Self {
        self.primary().border_0()
    }

    fn risky(self) -> Self {
        self.danger().border_0()
    }
}
