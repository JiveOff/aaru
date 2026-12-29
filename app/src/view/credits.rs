//! Acknowledgements: what Aaru uses, and links to it.

use aaru_core::credits::{Credit, Credits};

use super::settings::block;
use super::*;

/// Linux listens to the network without `pktmon`, which belongs to Windows.
fn used_here(credit: &&Credit) -> bool {
    cfg!(windows) || credit.name != "pktmon"
}

impl Stats {
    pub(super) fn credits(&self) -> impl IntoElement {
        let text = self.text();
        let credits = Credits::get();
        let groups = [
            (text.credits.game, &credits.game),
            (text.credits.data, &credits.data),
            (text.credits.tools, &credits.tools),
            (text.credits.libraries, &credits.libraries),
        ];
        v_flex()
            .gap_6()
            .child(
                div()
                    .text_color(theme::secondary())
                    .child(text.credits.detail),
            )
            .children(groups.map(|(title, credits)| block(title, self.credit_list(credits))))
            .child(small(text.credits.more))
            .child(small(text.settings.license))
            .child(small(text.settings.rights))
    }

    fn credit_list(&self, credits: &'static [Credit]) -> impl IntoElement {
        v_flex()
            .rounded(px(8.))
            .border_1()
            .border_color(theme::border())
            .overflow_hidden()
            .children(
                credits
                    .iter()
                    .filter(used_here)
                    .enumerate()
                    .map(|(i, credit)| {
                        self.credit(credit).when(i > 0, |this| {
                            this.border_t_1().border_color(theme::border())
                        })
                    }),
            )
    }

    /// Opens the project's page in the browser, if it has one.
    fn credit(&self, credit: &'static Credit) -> Press {
        let id = credit.url.as_ref().unwrap_or(&credit.name).as_str();
        press_if(credit.url.is_some(), id, credit.name.as_str())
            .role(credit.url.as_ref().map(|_| Role::Link))
            .px_3()
            .py_2()
            .gap_4()
            .justify_between()
            .when_some(credit.url.as_deref(), |this, url| {
                this.hover(|style| style.bg(theme::hover()))
                    .on_click(move |_, _, cx| cx.open_url(url))
            })
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                div()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(credit.name.as_str()),
                            )
                            .children(credit.by.as_deref().map(small)),
                    )
                    .child(small(credit.role(self.settings.language))),
            )
            .children(credit.license.as_deref().map(small))
    }
}
