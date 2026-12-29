//! What acts on a click. The library's bare button, so that Tab reaches it, Enter and
//! Space press it, screen readers know it, and the lists scroll to it.

use gpui_kit::base::Button as Press;
use gpui_kit::*;

use crate::theme;

/// To complete with `on_click`. `name` is what screen readers say: they do not see the
/// words inside.
pub(super) fn press(id: impl Into<ElementId>, name: impl Into<SharedString>) -> Press {
    Press::new(id)
        .accessibility_label(name)
        .cursor_pointer()
        // The library centres the content, on lines as high as the letters.
        .justify_start()
        .line_height(phi())
        .focus_visible(|style| {
            // Inside: the lists would cut what goes past the edges. The border is for
            // the cards that a picture covers.
            let ring = BoxShadow::new(px(0.), px(0.), theme::accent());
            style
                .border_color(theme::accent())
                .shadow(vec![ring.spread_radius(px(1.5)).inset()])
        })
}

/// The same with its content from top to bottom.
pub(super) fn press_column(id: impl Into<ElementId>, name: impl Into<SharedString>) -> Press {
    press(id, name).flex_col().items_stretch()
}

/// The same, unless there is nothing to press for now.
pub(super) fn press_if(
    can: bool,
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
) -> Press {
    if can {
        press(id, name)
    } else {
        press(id, name).focusable(false).role(None).cursor_default()
    }
}
