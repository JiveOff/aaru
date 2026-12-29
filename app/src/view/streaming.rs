//! The overlay for OBS, in the settings of the overlay.

use super::settings::{block, with_choices};
use super::tools::address_box;
use super::*;

impl Stats {
    /// `alone`: the DPS is not over the game, so its choices go here.
    pub(super) fn streaming(
        &self,
        alone: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let text = self.text();
        let on = Toggle::new("streaming")
            .checked(self.settings.streaming.on)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.settings.streaming.on = *on;
                this.open_stream(cx);
                this.save();
                cx.notify();
            }));
        let example = Toggle::new("streaming-example")
            .checked(self.stream.example)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.stream.example = *on;
                cx.notify();
            }));
        let failed = self.stream.error.as_ref().map(|error| {
            div()
                .text_color(theme::red())
                .child(format!("{} ({error})", text.streaming.failed))
                .into_any_element()
        });
        let mut rows = Vec::from_iter(failed);
        if self.stream.is_open() {
            rows.push(block(text.streaming.address, self.stream_address(cx)).into_any_element());
            rows.push(
                example
                    .row(text.streaming.example, Some(text.streaming.example_detail))
                    .into_any_element(),
            );
        }
        if alone && self.settings.streaming.on {
            rows.extend(self.fight_elements(cx));
        }
        with_choices(
            on.row(text.streaming.name, Some(text.streaming.detail)),
            rows,
        )
    }

    fn stream_address(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let text = self.text();
        let address = self.settings.streaming.address();
        let (copied, opened) = (address.clone(), address.clone());
        let open = Button::new("stream-open")
            .framed()
            .icon(Icon::new(IconName::AppWindow))
            .label(text.streaming.open)
            .on_click(move |_, _, cx| cx.open_url(&opened));
        v_flex()
            .gap_2()
            .child(
                h_flex()
                    .gap_2()
                    .child(address_box(address))
                    .child(
                        self.copy_button(
                            "stream-address",
                            text.tools.copy_address,
                            move |_| copied.clone(),
                            cx,
                        )
                        .framed(),
                    )
                    .child(open),
            )
            .child(small(text.streaming.address_detail))
    }
}
