//! Settings of the WebSocket for other tools.

use aaru_core::server;

use super::settings::{block, setting};
use super::*;
use crate::tools::Tools;

impl Stats {
    pub(super) fn tools(&self, model: &Model, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let tools = &self.settings.tools;
        let on = Switch::new("tools")
            .checked(tools.on)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                let on = *on;
                this.edit_tools(|tools| tools.on = on, cx);
            }));
        let packets = Switch::new("packets")
            .checked(tools.packets)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                let on = *on;
                this.edit_tools(|tools| tools.packets = on, cx);
            }));
        v_flex()
            .gap_6()
            .child(setting(
                text.open_to_tools,
                Some(text.open_to_tools_detail),
                on,
            ))
            .when(tools.on, |this| {
                this.child(block(text.address, self.tools_address(cx)))
                    .when(server::DEBUG, |this| {
                        this.child(setting(text.packets, Some(text.packets_detail), packets))
                    })
            })
            .children(model.tools.error.as_ref().map(|error| {
                div()
                    .text_color(theme::red())
                    .child(format!("{} ({error})", text.tools_failed))
            }))
    }

    fn tools_address(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let tools = &self.settings.tools;
        let address = tools.address();
        // The key stays hidden: the window may be on a stream.
        let shown = address.replace(&tools.key, "••••••••");
        v_flex()
            .gap_2()
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .px_3()
                            .py(px(5.))
                            .rounded(px(6.))
                            .bg(theme::raised())
                            .border_1()
                            .border_color(theme::border())
                            .child(shown),
                    )
                    .child(self.copy_button(
                        "address",
                        text.copy_address,
                        move |_| address.clone(),
                        cx,
                    ))
                    .child(
                        Button::new("new-key")
                            .ghost()
                            .small()
                            .label(text.new_key)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.edit_tools(|tools| tools.key.clear(), cx);
                            })),
                    ),
            )
            .child(small(text.address_detail))
    }

    fn edit_tools(&mut self, edit: impl FnOnce(&mut Tools), cx: &mut Context<Self>) {
        edit(&mut self.settings.tools);
        let tools = &mut self.settings.tools;
        let key = if tools.on && tools.key.is_empty() {
            server::new_key().map(|key| tools.key = key)
        } else {
            Ok(())
        };
        self.engine.set_tools(&self.settings.tools);
        self.save();
        if let Err(e) = key {
            self.error = Some(format!("{e:#}"));
        }
        cx.notify();
    }
}
