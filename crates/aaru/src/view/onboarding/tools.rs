//! A made-up site asks for access, the player accepts in Aaru, and the site fills up.

use super::examples::made_up;
use crate::assets::LOGO_ICON;
use crate::overlay::DEMO;
use crate::view::motion::{glide, smooth};
use gpui_kit::component::ActiveTheme as _;

use crate::view::*;

const HEIGHT: f32 = 380.;

const TAB: f32 = 38.;

/// Around what the site says.
const INSET: [f32; 2] = [28., 26.];

/// The button of the site, in the picture.
const CONNECT: [f32; 4] = [INSET[0], 138., 144., 38.];

const PANEL_TOP: f32 = 72.;

const PANEL_RIGHT: f32 = 20.;

const PANEL_INSET: f32 = 18.;

/// Of the two buttons in the window.
const ANSWER: [f32; 2] = [84., 28.];

const CODE: &str = "K7QF";

/// The story, in seconds.
const CLICK_CONNECT: f32 = 1.3;

const ASKED: f32 = 2.1;

const CLICK_ALLOW: f32 = 4.5;

const OVER: f32 = 9.;

const FADE: f32 = 0.35;

/// Without animations: the same code on both sides.
const STILL: f32 = 3.;

/// Once the page itself has arrived.
const BEGINS: f32 = 0.9;

/// What is on display at a moment, each from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Scene {
    offer: f32,
    code: f32,
    window: f32,
    filled: f32,
}

impl Scene {
    fn at(t: f32) -> Self {
        let leaves = |at: f32| 1. - smooth(t, (at + 0.15, 0.2));
        let over = smooth(t, (OVER - FADE, FADE));
        Self {
            offer: leaves(CLICK_CONNECT).max(over),
            code: smooth(t, (CLICK_CONNECT + 0.3, FADE)) * leaves(CLICK_ALLOW),
            window: smooth(t, (ASKED, 0.4)) * leaves(CLICK_ALLOW),
            filled: smooth(t, (CLICK_ALLOW + 0.45, FADE)) * (1. - over),
        }
    }
}

impl Stats {
    pub(super) fn tools_example(&self, time: f32, width: f32, cx: &App) -> Div {
        let text = self.text();
        let t = if self.animated {
            (time - BEGINS).max(0.).rem_euclid(OVER)
        } else {
            STILL
        };
        let scene = Scene::at(t);
        let mono = cx.theme().mono_font_family.clone();
        // The title needs one more line in a narrow window.
        let panel = if width < 560. {
            [250., 232.]
        } else {
            [292., 212.]
        };
        let allow = [
            width - PANEL_RIGHT - PANEL_INSET - ANSWER[0] / 2.,
            PANEL_TOP + panel[1] - PANEL_INSET - ANSWER[1] / 2.,
        ];
        // What the window leaves of the site, up to two even lines.
        let beside = (width - PANEL_RIGHT - panel[0] - INSET[0] - 8.).min(130.);
        let picture = div()
            .relative()
            .w(px(width))
            .h(px(HEIGHT))
            .rounded(px(10.))
            .border_1()
            .border_color(theme::edge())
            .bg(theme::raised())
            .overflow_hidden()
            .child(browser(text.onboarding.tools_site))
            .child(page(scene.offer, 0.).child(self.offer(t)))
            .child(
                page(scene.code, came(t, CLICK_CONNECT + 0.3))
                    .child(self.code(beside, mono.clone())),
            )
            .child(page(scene.filled, came(t, CLICK_ALLOW + 0.45)).child(self.filled(t)))
            .when(scene.window > 0., |this| {
                let from = 26. * (1. - smooth(t, (ASKED, 0.4)));
                let window = self
                    .asking(t, mono)
                    .absolute()
                    .top(px(PANEL_TOP))
                    .right(px(PANEL_RIGHT - from))
                    .w(px(panel[0]))
                    .h(px(panel[1]))
                    .opacity(scene.window);
                this.child(window)
            })
            .when(self.animated, |this| this.child(mouse(t, allow)));
        made_up(picture, text.onboarding.tools_example)
    }

    fn offer(&self, t: f32) -> Div {
        let text = self.text();
        let over = t > 0.9 && t < CLICK_CONNECT + 0.3;
        let [left, top, width, height] = CONNECT;
        let connect = h_flex()
            .absolute()
            .left(px(left - INSET[0]))
            .top(px(top - TAB - INSET[1]))
            .w(px(width))
            .h(px(height))
            .justify_center()
            .rounded(px(8.))
            .bg(if over { rgb(0xffffff) } else { rgb(0xe3e4e7) })
            .text_color(theme::background())
            .text_size(px(13.5))
            .font_weight(FontWeight::SEMIBOLD)
            .child(text.onboarding.tools_connect);
        heading(
            text.onboarding.tools_team,
            text.onboarding.tools_team_detail,
        )
        .relative()
        .child(connect)
    }

    fn code(&self, width: f32, mono: SharedString) -> Div {
        let text = self.text();
        let code = div()
            .mt(px(14.))
            .font_family(mono)
            .text_size(px(30.))
            .line_height(px(36.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme::accent())
            .child(CODE);
        heading(text.onboarding.tools_open, text.onboarding.tools_compare)
            .w(px(width))
            .child(code)
    }

    /// The window of a real request, shorter.
    fn asking(&self, t: f32, mono: SharedString) -> Div {
        let text = self.text();
        let line = |name: &'static str| {
            h_flex()
                .justify_between()
                .h(px(38.))
                .px(px(12.))
                .text_size(px(12.5))
                .child(div().text_color(theme::muted()).child(name))
        };
        let code = div()
            .font_family(mono)
            .text_size(px(17.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme::accent())
            .child(CODE);
        let facts = v_flex()
            .rounded(px(8.))
            .border_1()
            .border_color(theme::border())
            .bg(theme::background())
            .child(line(text.access.code).child(code))
            .child(
                line(text.onboarding.tools_can_read)
                    .border_t_1()
                    .border_color(theme::border())
                    .child(text.onboarding.tools_reads),
            );
        let button = |label: &'static str, over: bool| {
            h_flex()
                .w(px(ANSWER[0]))
                .h(px(ANSWER[1]))
                .justify_center()
                .rounded(px(6.))
                .border_1()
                .border_color(theme::edge())
                .when(over, |this| this.bg(theme::selected()))
                .text_size(px(12.5))
                .font_weight(FontWeight::MEDIUM)
                .child(label)
        };
        let over = t > 3.9 && t < CLICK_ALLOW + 0.3;
        v_flex()
            .justify_between()
            .p(px(PANEL_INSET))
            .rounded(px(10.))
            .border_1()
            .border_color(theme::edge())
            .bg(theme::sidebar())
            .shadow_lg()
            .child(
                h_flex()
                    .items_start()
                    .gap(px(9.))
                    .child(
                        Icon::empty()
                            .path(LOGO_ICON)
                            .size(px(18.))
                            .flex_shrink_0()
                            .text_color(super::sand()),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .text_size(px(14.))
                            .line_height(px(20.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(text.asks_access("", Some(text.onboarding.tools_site))),
                    ),
            )
            .child(facts)
            .child(
                h_flex()
                    .justify_end()
                    .gap(px(7.))
                    .child(button(text.access.refuse, false))
                    .child(button(text.access.allow, over)),
            )
    }

    fn filled(&self, t: f32) -> Div {
        let text = self.text();
        let most = DEMO[0].2;
        let rows = DEMO
            .into_iter()
            .enumerate()
            .map(|(at, (avatar, affinity, dps))| {
                let late = at as f32 * 0.09;
                let share = smooth(t, (CLICK_ALLOW + 0.75 + late, 1.1));
                let bar = div()
                    .flex_1()
                    .h(px(8.))
                    .rounded(px(4.))
                    .bg(theme::selected())
                    .child(
                        div()
                            .h_full()
                            .w(relative((dps / most) as f32 * share))
                            .rounded(px(4.))
                            .bg(theme::element(affinity)),
                    );
                h_flex()
                    .h(px(50.))
                    .gap(px(12.))
                    .opacity(smooth(t, (CLICK_ALLOW + 0.55 + late, 0.4)))
                    .child(
                        div()
                            .size(px(40.))
                            .flex_shrink_0()
                            .rounded_full()
                            .overflow_hidden()
                            .bg(theme::selected())
                            .child(picture("avatars", avatar).size_full().rounded_full()),
                    )
                    .child(
                        div()
                            .w(px(86.))
                            .truncate()
                            .text_size(px(13.5))
                            .font_weight(FontWeight::MEDIUM)
                            .child(self.names.avatar(avatar)),
                    )
                    .child(bar)
                    .child(
                        div()
                            .w(px(58.))
                            .text_right()
                            .text_size(px(13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(text.number((dps * f64::from(share) / 100.).round() * 100.)),
                    )
            });
        let connected = h_flex()
            .absolute()
            .top(px(2.))
            .right_0()
            .gap(px(7.))
            .text_size(px(12.5))
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme::green())
            .child(div().size(px(7.)).rounded_full().bg(theme::green()))
            .child(text.onboarding.tools_connected);
        heading(text.onboarding.tools_team, text.onboarding.tools_last_fight)
            .relative()
            .child(connected)
            .child(v_flex().mt(px(12.)).children(rows))
    }
}

fn browser(address: &'static str) -> Div {
    let dot = || div().size(px(10.)).rounded_full().bg(rgb(0x3d4046));
    h_flex()
        .w_full()
        .h(px(TAB))
        .px(px(14.))
        .gap(px(7.))
        // What overflows is only cut straight.
        .rounded_t(px(9.))
        .bg(rgb(0x222428))
        .children([dot(), dot(), dot()])
        .child(
            div()
                .flex_1()
                .ml(px(10.))
                .h(px(24.))
                .line_height(px(24.))
                .px(px(12.))
                .rounded_full()
                .bg(theme::raised())
                .text_size(px(12.))
                .text_color(theme::muted())
                .child(address),
        )
}

/// What the site shows, a little to the left while it arrives.
fn page(light: f32, came: f32) -> Div {
    div()
        .absolute()
        .top(px(TAB))
        .left(px(14. * (came - 1.).min(0.) * f32::from(came > 0.)))
        .w_full()
        .px(px(INSET[0]))
        .py(px(INSET[1]))
        .opacity(light)
}

fn came(t: f32, at: f32) -> f32 {
    smooth(t, (at, FADE))
}

fn heading(title: &'static str, detail: &'static str) -> Div {
    v_flex()
        .child(
            div()
                .text_size(px(20.))
                .line_height(px(26.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
        .child(
            div()
                .mt(px(4.))
                .text_size(px(13.))
                .line_height(px(20.))
                .text_color(theme::muted())
                .child(detail),
        )
}

/// Goes from one button to the other. A ring opens at each click.
fn mouse(t: f32, allow: [f32; 2]) -> impl IntoElement {
    let [left, top, width, height] = CONNECT;
    let connect = [left + width / 2., top + height / 2. + 4.];
    let rest = [allow[0] - 40., HEIGHT - 50.];
    let moves = [
        (0.3, 0.8, connect),
        (3.1, 1., allow),
        (CLICK_ALLOW + 0.5, 0.9, rest),
    ];
    let at = moves.iter().fold(rest, |from, (start, length, to)| {
        let share = glide((t - start) / length);
        [0, 1].map(|axis| from[axis] + (to[axis] - from[axis]) * share)
    });
    let light = smooth(t, (0., 0.3)) * (1. - smooth(t, (CLICK_ALLOW + 1., 0.4)));
    let clicks = [CLICK_CONNECT, CLICK_ALLOW].map(|click| (t - click) / 0.45);
    let ring = clicks.into_iter().find(|since| (0. ..1.).contains(since));
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let place = |[x, y]: [f32; 2]| bounds.origin + point(px(at[0] + x), px(at[1] + y));
            if let Some(since) = ring {
                let radius = px(7. + 15. * since);
                let around = Bounds::centered_at(place([0., 0.]), size(radius * 2., radius * 2.));
                let color = super::sand().opacity(0.8 * (1. - since));
                window.paint_quad(quad(
                    around,
                    radius,
                    transparent_black(),
                    px(2.),
                    color,
                    BorderStyle::Solid,
                ));
            }
            let arrow = [
                [0., 0.],
                [0., 15.],
                [4., 11.4],
                [6.6, 17.],
                [9.2, 15.8],
                [6.7, 10.4],
                [12., 10.],
            ];
            for (builder, color) in [
                (PathBuilder::fill(), rgb(0xffffff)),
                (PathBuilder::stroke(px(1.2)), rgb(0x111111)),
            ] {
                let mut path = builder;
                path.move_to(place(arrow[0]));
                for to in &arrow[1..] {
                    path.line_to(place(*to));
                }
                path.close();
                if let Ok(path) = path.build() {
                    window.paint_path(path, Hsla::from(color).opacity(light));
                }
            }
        },
    )
    .absolute()
    .inset_0()
}

#[cfg(test)]
mod tests {
    use super::{CLICK_ALLOW, OVER, STILL, Scene};

    #[test]
    fn the_story_starts_again_without_a_jump() {
        let (first, last) = (Scene::at(0.), Scene::at(OVER));
        assert_eq!(first, last);
        assert_eq!((first.offer, first.filled), (1., 0.));
        let still = Scene::at(STILL);
        assert!(still.code == 1. && still.window > 0.99 && still.offer == 0.);
        let filled = Scene::at(CLICK_ALLOW + 2.);
        assert_eq!((filled.window, filled.filled), (0., 1.));
    }
}
