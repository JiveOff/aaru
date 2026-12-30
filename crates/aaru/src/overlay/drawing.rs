//! The drawing itself, the same over the game and in the web page.

use aaru_core::combat::training::Step;
use aaru_core::map::world::Player;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::content::{Damage, Display, Log, Moment, Played, Talent, Training, button};
use super::layout::{Edge, Layout, Place};
use super::motion::{Motion, progress};
use super::nearby::Nearby;
use super::node::{Child, Node, div, h_flex, v_flex};
use super::{
    ACTION, DAMAGE_PADDING, DAMAGE_WIDTH, FULL_SIZE, Keys, LOG, LOG_FACE, LOG_PADDING, NEW_STEP,
    ROW, TITLE, TURN_GAP, TURN_PADDING, WORD_GAP, nearby,
};
use crate::text::Text;
use crate::theme;

/// Below this, nothing could be read.
pub(super) const SMALLEST: f32 = 0.6;

/// Between that action and the steps around it.
const ACTION_GAP: f32 = 10.;

/// Room for the next steps on the right of the action. With less, they go
/// under it: what comes next must stay on display.
const NEXT_ROOM: f32 = 480.;

const TILES_HEIGHT: f32 = 60.;

const TILES_PADDING: f32 = 15.;

const TILES_GAP: f32 = 16.;

const FACE: f32 = 34.;

const FACE_GAP: f32 = 7.;

/// How to draw the elements, over the game or in the settings.
pub(super) struct Drawing<'a> {
    pub(super) text: &'static Text,
    pub(super) keys: Keys,
    pub(super) motion: &'a Motion,
    pub(super) layout: Layout,
    /// The usual place of the chests and the guide, and the one of fights.
    pub(super) radar: [Place; 2],
    /// How far they are from the first to the second, from 0 to 1.
    pub(super) crossed: f32,
    pub(super) ui: Ui,
    pub(super) screen: [f32; 2],
}

impl Drawing<'_> {
    /// Left and top of the chests or the guide, of this size.
    pub(super) fn radar_position(&self, size: [f32; 2]) -> [f32; 2] {
        let [usual, fight] = self.radar.map(|place| place.position(size, self.screen));
        [0, 1].map(|axis| usual[axis] + (fight[axis] - usual[axis]) * self.crossed)
    }

    /// Everything on display, what matters most on top. `player` and `span`: where to draw the
    /// player and how far the radar shows, when they move.
    pub(super) fn elements(
        &self,
        display: &Display,
        player: Option<Player>,
        span: Option<f32>,
    ) -> Vec<Node> {
        let motion = self.motion;
        let nearby = motion
            .nearby
            .draw(display.nearby.as_ref(), |nearby, shown| {
                let player = player.unwrap_or(nearby.player);
                let span = span.unwrap_or_else(|| nearby.span(player));
                let taken = self.taken(display, nearby);
                self.nearby(nearby, player, span, &taken).opacity(shown)
            });
        let lead = motion.lead.draw(display.lead.as_ref(), |lead, shown| {
            let player = lead.player.map(|own| player.unwrap_or(own));
            self.lead(lead, player, shown)
        });
        let damage = display.damage.as_ref();
        let damage = motion.damage.draw(damage, |d, shown| self.damage(d, shown));
        let log = display.log.as_ref();
        let log = motion.log.draw(log, |log, shown| self.log(log, shown));
        let buffs = display.buffs.as_ref();
        let buffs = motion
            .buffs
            .draw(buffs, |b, shown| self.buffs(b).opacity(shown));
        let pity = display.pity.as_ref();
        // Over the counts.
        let gamba = pity.and_then(|pity| self.gamba(pity));
        let pity = motion
            .pity
            .draw(pity, |p, shown| self.pity(p).opacity(shown));
        let training = display.training.as_ref();
        let training = motion
            .training
            .draw(training, |t, shown| self.training(t, shown));
        [nearby, lead, damage, log, buffs, pity, gamba, training]
            .into_iter()
            .flatten()
            .collect()
    }

    /// Where the other elements are: left, top, width and height. The marks of the circle
    /// stay away from them.
    pub(super) fn taken(&self, display: &Display, nearby: &Nearby) -> Vec<[f32; 4]> {
        let area = |place: Place, size: [f32; 2]| {
            let [left, top] = place.position(size, self.screen);
            [left, top, size[0], size[1]]
        };
        let radar_area = |size: [f32; 2]| {
            let [left, top] = self.radar_position(size);
            [left, top, size[0], size[1]]
        };
        let log = self.motion.log.last(display.log.as_ref()).map(|log| {
            let [left, top, room, height] = area(self.layout.log, LOG);
            let width = log.width().min(room);
            let left = match self.layout.log.x.from {
                Edge::Start => left,
                Edge::Middle => left + (room - width) / 2.,
                Edge::End => left + room - width,
            };
            [left, top, width, height]
        });
        let damage = display.damage.as_ref();
        let damage = damage.map(|d| area(self.layout.damage, d.size()));
        let action = display.training.as_ref();
        let action = action.map(|_| area(self.layout.action, ACTION));
        let radar = nearby.shape.has_radar();
        let radar = radar.then(|| radar_area(nearby::RADAR));
        let lead = display.lead.as_ref();
        let lead = lead.map(|lead| radar_area(lead.size()));
        let buffs = display.buffs.as_ref();
        let buffs = buffs.map(|buffs| area(self.layout.buffs, buffs.size()));
        [damage, log, buffs, action, radar, lead]
            .into_iter()
            .flatten()
            .collect()
    }

    /// `shown`: how much of it has come into place, from 0 to 1.
    #[expect(clippy::too_many_lines, reason = "older than the limit")]
    pub(super) fn damage(&self, damage: &Damage, shown: f32) -> Node {
        let (text, ui) = (self.text, self.ui);
        let place = self.layout.damage;
        let [left, top] = place.position(damage.size(), self.screen);
        // Comes from the edge it is attached to.
        let away = (1. - shown) * 24.;
        let left = match place.x.from {
            Edge::Start => left - away,
            Edge::Middle => left,
            Edge::End => left + away,
        };
        let rows = damage.team.iter().enumerate().map(|(i, member)| {
            let mut bars = self.motion.bars.shown.iter();
            let bar = bars.find(|b| b.avatar == member.avatar);
            let (row, length) = bar.map_or((i as f32, 0.), |b| (b.row, b.length));
            h_flex()
                .absolute()
                .top(ui.px(row * ROW))
                .left_0()
                .right_0()
                .h(ui.px(ROW))
                // Overtaken: the one going up stays readable where they cross.
                .when(row < i as f32 - 0.1, |this| this.opacity(0.25))
                .gap(ui.px(9.))
                .child(ui.face(member.avatar, 26.))
                .child(
                    div()
                        .flex_1()
                        .h(ui.px(5.))
                        .rounded_full()
                        .bg(rgba(0xffffff1f))
                        .child(
                            div()
                                .h_full()
                                .rounded_full()
                                .bg(member.color)
                                .w(relative(length)),
                        ),
                )
                .child(
                    h_flex()
                        .w(ui.px(64.))
                        .justify_end()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(text.number(member.dps)),
                )
                .child(
                    h_flex()
                        .w(ui.px(48.))
                        .justify_end()
                        .text_color(faint())
                        .child(text.brief(member.damage)),
                )
        });
        let state = if damage.live {
            text.menu.live
        } else {
            text.training.review
        };
        let clock = format!("{}:{:02}", damage.seconds / 60, damage.seconds % 60);
        let title = h_flex()
            .gap(ui.px(11.))
            .mb(ui.px(TITLE[2]))
            .h(ui.px(TITLE[0] + TITLE[1]))
            .children(damage.enemy.map(|icon| ui.picture("monsters", icon, 46.)))
            .child(
                v_flex()
                    .child(
                        h_flex()
                            .items_baseline()
                            .gap(ui.px(6.))
                            .child(
                                div()
                                    .text_size(ui.px(30.))
                                    .line_height(ui.px(TITLE[0]))
                                    .font_weight(FontWeight::BOLD)
                                    .child(text.number(damage.dps)),
                            )
                            .child(div().text_color(faint()).child(text.dps)),
                    )
                    .child(
                        div()
                            .text_size(ui.px(12.5))
                            .line_height(ui.px(TITLE[1]))
                            .text_color(faint())
                            .child(format!("{state} · {clock}")),
                    ),
            )
            .child(
                v_flex()
                    .flex_1()
                    .items_end()
                    .child(
                        div()
                            .text_size(ui.px(18.))
                            .line_height(ui.px(TITLE[0]))
                            .font_weight(FontWeight::SEMIBOLD)
                            // In full, no room is left beside a large DPS.
                            .child(text.brief(damage.total)),
                    )
                    .child(
                        div()
                            .text_size(ui.px(12.5))
                            .line_height(ui.px(TITLE[1]))
                            .text_color(faint())
                            .child(text.damage),
                    ),
            );
        // By default, hides the game's chat button.
        panel(ui, 0.97)
            .flex_col()
            .items_stretch()
            .absolute()
            .left(ui.px(left))
            .top(ui.px(top))
            .opacity(shown)
            .w(ui.px(DAMAGE_WIDTH))
            .h(ui.px(damage.size()[1]))
            .px(ui.px(15.))
            // The border is part of it.
            .pt(ui.px(DAMAGE_PADDING) - px(1.))
            .child(title)
            .child(
                div()
                    .relative()
                    .h(ui.px(ROW * damage.team.len() as f32))
                    .children(rows),
            )
    }

    pub(super) fn log(&self, log: &Log, shown: f32) -> Node {
        let ui = self.ui;
        let place = self.layout.log;
        let [left, top] = place.position(LOG, self.screen);
        let away = (1. - shown) * 12.;
        let top = match place.y.from {
            Edge::Start | Edge::Middle => top - away,
            Edge::End => top + away,
        };
        let new = progress(self.motion.turn, NEW_STEP);
        let last = log.turns.len().saturating_sub(1);
        let turns = log.turns.iter().enumerate().map(|(i, turn)| {
            let opacity = match last - i {
                0 => new,
                3.. => 0.5,
                _ => 0.85,
            };
            self.turn(turn).opacity(opacity)
        });
        let turns = panel(ui, 0.8)
            .flex_shrink_0()
            .h_full()
            .px(ui.px(LOG_PADDING))
            .children(turns);
        h_flex()
            .absolute()
            .left(ui.px(left))
            .top(ui.px(top))
            .w(ui.px(LOG[0]))
            .h(ui.px(LOG[1]))
            .opacity(shown)
            // Grows away from the edge it is attached to.
            .map(|this| match place.x.from {
                Edge::Start => this.justify_start(),
                Edge::Middle => this.justify_center(),
                Edge::End => this.justify_end(),
            })
            .child(turns)
    }

    pub(super) fn turn(&self, turn: &Played) -> Node {
        let ui = self.ui;
        let words = turn.words.iter().map(|word| match button(word) {
            Some(talent) => talent_tag(word, talent, turn.color, ui),
            None => div().child(word.clone()),
        });
        h_flex()
            .flex_shrink_0()
            .h(ui.px(48.))
            .px(ui.px(TURN_PADDING))
            .gap(ui.px(TURN_GAP))
            .rounded(ui.px(8.))
            .when(turn.current, |this| this.bg(rgba(0xffffff14)))
            .child(ui.face(turn.avatar, LOG_FACE))
            .child(
                v_flex()
                    .whitespace_nowrap()
                    .child(
                        div()
                            .text_size(ui.px(12.))
                            .line_height(ui.px(15.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(turn.color)
                            .child(turn.name.clone()),
                    )
                    // Without any, the name alone, in the middle.
                    .children((!turn.words.is_empty()).then(|| {
                        h_flex()
                            .h(ui.px(25.))
                            .gap(ui.px(WORD_GAP))
                            .text_size(ui.px(17.))
                            .line_height(ui.px(23.))
                            .font_weight(FontWeight::BOLD)
                            .children(words)
                    })),
            )
    }

    pub(super) fn training(&self, training: &Training, shown: f32) -> Node {
        let ui = self.ui;
        let [left, top] = self.layout.action.position(ACTION, self.screen);
        let right = left + ACTION[0];
        let mut past: Vec<_> = training
            .past
            .iter()
            .map(|(step, verdict)| (step, theme::verdict(*verdict)))
            .collect();
        let next: Vec<_> = training.next.iter().map(|s| (s, theme::text())).collect();
        // Near the left edge, only the last ones, which fit.
        while !past.is_empty() && self.width(&past) > left - ACTION_GAP {
            past.remove(0);
        }
        // The rotation moves on to the left. Only what surrounds the action to
        // play fades in: that one can be read at once.
        let step = progress(self.motion.step, NEW_STEP);
        let slide = (1. - step) * 26.;
        let side = |top: f32, height: f32| {
            h_flex()
                .absolute()
                .top(ui.px(top))
                .h(ui.px(height))
                .opacity(shown)
        };
        let beside = || side(0., ACTION[1]);
        div()
            .absolute()
            .left_0()
            .top(ui.px(top + (1. - shown) * 12.))
            .w(ui.px(self.screen[0]))
            .h(ui.px(ACTION[1]))
            .when(!past.is_empty(), |this| {
                let gap = self.screen[0] - left + ACTION_GAP - slide;
                let past = self.tiles(past).opacity(0.8);
                this.child(beside().right(ui.px(gap)).child(past))
            })
            .when(!next.is_empty(), |this| {
                let next = self.tiles(next);
                if self.screen[0] - right >= NEXT_ROOM {
                    let gap = right + ACTION_GAP + slide;
                    return this.child(beside().left(ui.px(gap)).child(next));
                }
                let under = ACTION[1] + ACTION_GAP;
                let fits = top + under + TILES_HEIGHT <= self.screen[1];
                let top = if fits {
                    under
                } else {
                    -ACTION_GAP - TILES_HEIGHT
                };
                let gap = self.screen[0] - right - slide;
                this.child(side(top, TILES_HEIGHT).right(ui.px(gap)).child(next))
            })
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left(ui.px(left))
                    .child(self.now(training)),
            )
    }

    /// The same character's steps follow a single picture.
    pub(super) fn tiles(&self, steps: Vec<(&Step, Hsla)>) -> Node {
        let ui = self.ui;
        let mut before = None;
        let tiles = steps.into_iter().map(|(step, color)| {
            let new = before.replace(step.avatar) != Some(step.avatar);
            h_flex()
                .flex_shrink_0()
                .gap(ui.px(FACE_GAP))
                .when(new, |this| this.child(ui.face(step.avatar, FACE)))
                .child(self.word(&step.word, 18., color))
        });
        let tiles: Vec<_> = tiles.collect();
        panel(ui, 0.8)
            .flex_shrink_0()
            .h(ui.px(TILES_HEIGHT))
            .px(ui.px(TILES_PADDING))
            .gap(ui.px(TILES_GAP))
            .children(tiles)
    }

    /// Of `tiles`, about: slightly more than drawn.
    pub(super) fn width(&self, steps: &[(&Step, Hsla)]) -> f32 {
        let mut before = None;
        let widths = steps.iter().map(|(step, _)| {
            let new = before.replace(step.avatar) != Some(step.avatar);
            let face = if new { FACE + FACE_GAP } else { 0. };
            let hold = if step.word.starts_with('h') { 60. } else { 0. };
            let word = 13. * step.word.chars().count() as f32;
            face + word.max(28.) + hold
        });
        let gaps = TILES_GAP * steps.len().saturating_sub(1) as f32;
        widths.sum::<f32>() + gaps + TILES_PADDING * 2.
    }

    pub(super) fn now(&self, training: &Training) -> Node {
        let (text, ui) = (self.text, self.ui);
        let seconds = |tenths: i64| text.seconds(tenths as f64 / 10.);
        let (color, label, done) = match training.moment {
            Moment::Ready => (theme::accent(), text.overlay.when_ready.to_owned(), 0.),
            Moment::Soon(left, done) => {
                let label = format!("{} {}", text.overlay.step_in, seconds(left));
                (theme::accent(), label, done)
            }
            Moment::Now => (theme::green(), text.training.now.to_owned(), 1.),
            Moment::Late(by) => {
                let label = format!("{} {}", text.overlay.step_late, seconds(by));
                (theme::orange(), label, 1.)
            }
        };
        let switch = training.switch.and_then(|slot| self.keys.slots.get(slot));
        // A flash of light tells that the action has changed.
        let flash = 1. - progress(self.motion.step, NEW_STEP);
        panel(ui, 0.8)
            .when(flash > 0., |this| {
                let background: Hsla = rgb(0x0c0d0e).into();
                this.bg(background.blend(color.opacity(0.3 * flash)).opacity(0.8))
            })
            .relative()
            .flex_shrink_0()
            .overflow_hidden()
            .w(ui.px(ACTION[0]))
            .h(ui.px(ACTION[1]))
            .px(ui.px(14.))
            .pb(ui.px(6.))
            .gap(ui.px(13.))
            .border_color(color)
            .child(ui.face(training.now.avatar, 56.))
            .child(
                v_flex()
                    .gap(ui.px(4.))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .line_height(ui.px(18.))
                            // Lighter, to be read over the game.
                            .text_color(color.blend(gpui_kit::white().opacity(0.25)))
                            .child(label),
                    )
                    .child(
                        h_flex()
                            .gap(ui.px(7.))
                            .children(switch.map(|key| key_cap(*key, 15., ui)))
                            .child(self.word(&training.now.word, 25., theme::text())),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .left(ui.px(14.))
                    .right(ui.px(14.))
                    .bottom(ui.px(6.))
                    .h(ui.px(4.))
                    .rounded_full()
                    .bg(rgba(0xffffff1f))
                    .child(div().h_full().rounded_full().w(relative(done)).bg(color)),
            )
    }

    /// The key to press, or the attacks as they are written in rotations.
    pub(super) fn word(&self, word: &str, height: f32, color: Hsla) -> Node {
        let ui = self.ui;
        let key = match word.chars().last() {
            Some('E') => self.keys.skill,
            Some('Q') => self.keys.burst,
            _ => {
                return div()
                    .text_size(ui.px(height))
                    .line_height(ui.px(height * 1.45))
                    .font_weight(FontWeight::BOLD)
                    .text_color(color)
                    .child(word.to_owned());
            }
        };
        h_flex()
            .gap(ui.px(5.))
            .child(key_cap(key, height * 0.85, ui))
            .when(word.starts_with('h'), |this| {
                this.child(
                    div()
                        .text_size(ui.px(12.))
                        .text_color(faint())
                        .child(self.text.overlay.hold),
                )
            })
    }
}

/// Sizes that follow the game's window, as its own interface does.
#[derive(Clone, Copy)]
pub(super) struct Ui {
    pub(super) scale: f32,
    /// The screen's pixels in one of GPUI's.
    pub(super) density: f32,
}

impl Ui {
    pub(super) fn new(window: Size<Pixels>) -> Self {
        let scale = (window.width / px(FULL_SIZE.0)).min(window.height / px(FULL_SIZE.1));
        Self {
            scale: scale.max(SMALLEST),
            density: 1.,
        }
    }

    pub(super) fn px(self, size: f32) -> Pixels {
        px(size * self.scale)
    }

    /// On a whole pixel, for what moves: GPUI rounds each part of a drawing on its own, and a
    /// picture would shake in its frame.
    pub(super) fn whole(self, place: f32) -> Pixels {
        px((place * self.scale * self.density).round() / self.density)
    }

    pub(super) fn face(self, avatar: u64, size: f32) -> Node {
        self.picture("avatars", avatar, size)
    }

    pub(super) fn picture(
        self,
        folder: &'static str,
        name: impl std::fmt::Display,
        size: f32,
    ) -> Node {
        let size = self.px(size);
        div()
            .size(size)
            .flex_shrink_0()
            .rounded_full()
            .overflow_hidden()
            .bg(rgba(0xffffff18))
            .child(Child::Picture {
                folder,
                name: name.to_string(),
                size,
            })
    }
}

pub(super) fn faint() -> Hsla {
    rgb(0xa3a8b1).into()
}

pub(super) fn panel(ui: Ui, opacity: f32) -> Node {
    let background: Hsla = rgb(0x0c0d0e).into();
    h_flex()
        .rounded(ui.px(12.))
        .border_1()
        .border_color(rgba(0xffffff1c))
        .bg(background.opacity(opacity))
}

/// A burst is filled, a skill outlined, with a thick line under it when held.
fn talent_tag(word: &str, talent: Talent, color: Hsla, ui: Ui) -> Node {
    let tag = h_flex()
        .relative()
        .h(ui.px(23.))
        .px(ui.px(7.))
        .rounded(ui.px(5.))
        .text_size(ui.px(15.))
        .line_height(ui.px(20.))
        .border(ui.px(1.5))
        .border_color(color);
    let tag = match talent {
        Talent::Burst => tag.bg(color).text_color(rgb(0x111315)),
        Talent::Skill { held } => tag.text_color(color).when(held, |this| {
            let line = div().absolute().left_0().right_0().bottom_0();
            this.child(line.h(ui.px(3.)).bg(color))
        }),
    };
    tag.child(word.to_owned())
}

/// Drawn like the game's own.
fn key_cap(key: char, size: f32, ui: Ui) -> Node {
    h_flex()
        .h(ui.px(size * 1.75))
        .min_w(ui.px(size * 1.75))
        .px(ui.px(size * 0.45))
        .flex_shrink_0()
        .justify_center()
        .rounded(ui.px(size * 0.33))
        .bg(rgb(0xf4f1ea))
        .text_color(rgb(0x3b4354))
        .text_size(ui.px(size))
        .line_height(ui.px(size * 1.2))
        .font_weight(FontWeight::BOLD)
        .child(key.to_string())
}
