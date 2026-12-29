//! Settings of the overlay for OBS.

use super::settings::{block, setting};
use super::tools::address_box;
use super::*;

impl Stats {
    pub(super) fn streaming(&self, model: &Model, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let on = Switch::new("streaming")
            .checked(self.settings.streaming.on)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.settings.streaming.on = *on;
                this.open_stream(cx);
                this.save();
                cx.notify();
            }));
        let example = Switch::new("streaming-example")
            .checked(self.stream.example)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.stream.example = *on;
                cx.notify();
            }));
        v_flex()
            .gap_6()
            .child(setting(
                text.streaming.name,
                Some(text.streaming.detail),
                on,
            ))
            .children(self.stream.error.as_ref().map(|error| {
                div()
                    .text_color(theme::red())
                    .child(format!("{} ({error})", text.streaming.failed))
            }))
            .when(self.stream.is_open(), |this| {
                this.child(block(text.streaming.address, self.stream_address(cx)))
                    .child(setting(
                        text.streaming.example,
                        Some(text.streaming.example_detail),
                        example,
                    ))
                    .child(self.overlay_elements(model, cx))
            })
    }

    fn stream_address(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let text = self.text();
        let address = self.settings.streaming.address();
        let (copied, opened) = (address.clone(), address.clone());
        let open = Button::new("stream-open")
            .ghost()
            .small()
            .icon(Icon::new(IconName::AppWindow))
            .label(text.streaming.open)
            .on_click(move |_, _, cx| cx.open_url(&opened));
        v_flex()
            .gap_2()
            .child(
                h_flex()
                    .gap_2()
                    .child(address_box(address))
                    .child(self.copy_button(
                        "stream-address",
                        text.tools.copy_address,
                        move |_| copied.clone(),
                        cx,
                    ))
                    .child(open),
            )
            .child(small(text.streaming.address_detail))
    }
}
