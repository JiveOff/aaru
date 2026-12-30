//! A window over the page: what changed after an update, the export of the account, a hit.

use gpui_kit::component::FocusTrapElement as _;

use super::*;

/// Between the edge of the window and all it holds.
const MARGIN: f32 = 24.;
/// Between its title, its content and its buttons.
const GAP: f32 = 18.;
const APPEARS: Duration = Duration::from_millis(200);

/// What closes it.
type Close = fn(&mut Stats, &mut Context<Stats>);
/// What the other keys do.
type Keys = fn(&mut Stats, &KeyDownEvent, &mut Context<Stats>);

/// A long content, which scrolls: its bar goes in the margin, for the text to end where the
/// buttons do.
pub(super) fn dialog_scroll(
    id: &'static str,
    max_height: f32,
    scroll: &ScrollHandle,
    content: impl IntoElement,
) -> Div {
    let content = div()
        .id(id)
        .max_h(px(max_height))
        .pr(px(MARGIN))
        .overflow_y_scroll()
        .track_scroll(scroll)
        .child(content);
    div()
        .relative()
        .mr(px(-MARGIN))
        .child(content)
        .vertical_scrollbar(scroll)
}

impl Stats {
    /// Its frame, with the title and the cross.
    pub(super) fn dialog_panel(
        &self,
        width: f32,
        title: impl Into<SharedString>,
        close: Close,
        cx: &mut Context<Self>,
    ) -> Div {
        let cross = Button::new("dialog-cross")
            .quiet()
            .icon(IconName::Close)
            // Its icon, not its square, ends where the rest does.
            .mr(px(-10.))
            .on_click(cx.listener(move |this, _, _, cx| close(this, cx)));
        v_flex()
            .w(px(width))
            .p(px(MARGIN))
            .gap(px(GAP))
            .rounded(px(8.))
            .border_1()
            .border_color(theme::border())
            .bg(theme::raised())
            .shadow_lg()
            .child(
                h_flex()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title.into()),
                    )
                    .child(cross),
            )
    }

    /// Over everything but the title bar. The library's own dialog covers that too, and
    /// Windows then takes its buttons for an empty part of the bar. A click beside it or
    /// Escape closes it, if `focus` was given the focus.
    pub(super) fn dialog(
        &self,
        id: &'static str,
        focus: &FocusHandle,
        close: Close,
        keys: Keys,
        panel: Div,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let layer = h_flex()
            .absolute()
            .top(TITLE_BAR_HEIGHT)
            .bottom_0()
            .left_0()
            .right_0()
            .justify_center()
            .bg(black().opacity(0.5))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| close(this, cx)),
            )
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    close(this, cx);
                } else {
                    keys(this, event, cx);
                }
            }))
            .child(panel.occlude())
            .focus_trap(id, focus);
        let layer = if self.animated {
            let appears = Animation::new(APPEARS).with_easing(ease_out_quint());
            layer
                .with_animation(id, appears, |layer, done| layer.opacity(done))
                .into_any_element()
        } else {
            layer.into_any_element()
        };
        // Drawn last, wherever it is in the window.
        deferred(layer)
    }
}
