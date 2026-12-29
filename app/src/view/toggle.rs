//! A setting that is on or off: the whole row acts on a click, and lights up under the mouse,
//! so that it is clear which switch goes with which words.

use std::rc::Rc;

use gpui_kit::base::Switch as Row;
use gpui_kit::component::Disableable as _;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::v_flex;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::small;
use crate::theme;

type Change = Rc<dyn Fn(&bool, &mut Window, &mut App)>;

pub(super) struct Toggle {
    id: &'static str,
    checked: bool,
    disabled: bool,
    change: Option<Change>,
}

impl Toggle {
    pub fn new(id: &'static str) -> Self {
        Self {
            id,
            checked: false,
            disabled: false,
            change: None,
        }
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_change(mut self, change: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }

    /// Only the switch, where there is no room for a row. `name` is for screen readers.
    pub fn alone(self, name: &'static str) -> Switch {
        let switch = Switch::new(self.id)
            .accessibility_label(name)
            .checked(self.checked)
            .disabled(self.disabled);
        match self.change {
            Some(change) => switch.on_change(move |on, window, cx| change(on, window, cx)),
            None => switch,
        }
    }

    /// The background goes past the words, which stay in line with the rest of the page.
    pub fn row(self, title: &'static str, detail: Option<&'static str>) -> Row {
        let row = Row::new(self.id)
            .accessibility_label(title)
            .checked(self.checked)
            .disabled(self.disabled)
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .px_3()
            .mx(rems(-0.75))
            .py_2()
            .my(rems(-0.5))
            .rounded(px(8.))
            .focus_visible(|style| {
                let ring = BoxShadow::new(px(0.), px(0.), theme::accent());
                style.shadow(vec![ring.spread_radius(px(1.5)).inset()])
            })
            .when(!self.disabled, |this| {
                this.cursor_pointer()
                    .hover(|style| style.bg(theme::hover()))
            })
            .child(
                v_flex()
                    .min_w_0()
                    .child(div().font_weight(FontWeight::MEDIUM).child(title))
                    .children(detail.map(small)),
            )
            .child(
                // What is seen of it. The row is what is pressed, and what Tab reaches.
                Switch::new("switch")
                    .checked(self.checked)
                    .disabled(self.disabled)
                    .tab_stop(false),
            );
        match self.change {
            Some(change) => row.on_change(move |on, _, window, cx| change(&on, window, cx)),
            None => row,
        }
    }
}
