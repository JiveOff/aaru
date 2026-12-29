//! The pity over the wish screen, with the count of Capturing Radiance (place and look chosen by
//! Antoine on 2026-12-29). Nothing known in the packets tells which banner is on display:
//! characters and weapons are both there.

use aaru_core::wishes::{Banner, History, Radiance};
use gpui_kit::{FontWeight, Hsla, Styled as _, relative, rgba};

use super::node::{Node, div, h_flex, v_flex};
use super::{Drawing, Model, faint, panel, theme};
use crate::settings::Settings;

const WIDTH: f32 = 176.;
/// The border is part of it.
const PADDING: [f32; 2] = [14., 12.];
/// A line of text, the space under it, and the bar.
const ROW: [f32; 3] = [20., 4., 5.];
const ROW_GAP: f32 = 11.;
const PIP_GAP: f32 = 6.;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Pity {
    /// Wishes since the last 5-star, and those after which one is certain: characters, then
    /// weapons. `None`: not wanted.
    counts: Option<[[u32; 2]; 2]>,
    /// `None`: not wanted, or the history does not tell.
    radiance: Option<Radiance>,
}

impl Pity {
    /// While the wish screen is open, with a history.
    pub(super) fn new(model: &Model, settings: &Settings, now: i64) -> Option<Self> {
        if model.wishes.wishes.is_empty() {
            return None;
        }
        let opened = model.world.wish_screen(now)?;
        Self::of(&model.wishes.revealed(opened, now)).wanted(settings)
    }

    fn of(history: &History) -> Self {
        let since = |banner: Banner| {
            let certain = banner.hard_pity().unwrap_or_default();
            [history.pulls(banner).since_five, certain]
        };
        Self {
            counts: Some([Banner::Character, Banner::Weapon].map(since)),
            radiance: history.radiance(),
        }
    }

    /// What the settings ask for. `None`: nothing.
    pub(super) fn wanted(self, settings: &Settings) -> Option<Self> {
        let pity = Self {
            counts: self.counts.filter(|_| settings.shows_pity()),
            radiance: self.radiance.filter(|_| settings.shows_radiance()),
        };
        (pity.rows() > 0).then_some(pity)
    }

    fn rows(&self) -> usize {
        self.counts.map_or(0, |counts| counts.len()) + usize::from(self.radiance.is_some())
    }

    /// Made up, for the settings.
    pub(super) fn example() -> Self {
        Self {
            counts: Some([[41, 90], [12, 80]]),
            radiance: Some(Radiance {
                losses: 2,
                at_least: false,
            }),
        }
    }

    pub(super) fn size(&self) -> [f32; 2] {
        let rows = self.rows() as f32;
        let row = ROW.iter().sum::<f32>();
        [WIDTH, rows * (row + ROW_GAP) - ROW_GAP + PADDING[1] * 2.]
    }
}

impl Drawing<'_> {
    pub(super) fn pity(&self, pity: &Pity) -> Node {
        let ui = self.ui;
        let [left, top] = self.layout.pity.position(pity.size(), self.screen);
        let [width, height] = pity.size();
        let text = self.text;
        let count = |name, [since, certain]: [u32; 2]| {
            let share = since as f32 / certain.max(1) as f32;
            let bar = self.bar(theme::green(), share.min(1.)).w_full();
            self.pity_row(name, since.to_string(), certain, bar)
        };
        let names = [text.overlay.pity_character, text.overlay.pity_weapon];
        let counts = pity.counts.into_iter().flatten();
        let counts: Vec<_> = names
            .into_iter()
            .zip(counts)
            .map(|(name, counts)| count(name, counts))
            .collect();
        let radiance = pity.radiance.map(|radiance| {
            let sign = if radiance.at_least { "≥ " } else { "" };
            let pips = (0..Radiance::CERTAIN).map(|pip| {
                let lost = f32::from(u8::from(pip < radiance.losses));
                self.bar(theme::yellow(), lost).flex_1()
            });
            let pips = h_flex().w_full().gap(ui.px(PIP_GAP)).children(pips);
            let losses = format!("{sign}{}", radiance.losses);
            self.pity_row(text.wishes.radiance, losses, Radiance::CERTAIN, pips)
        });
        panel(ui, 0.88)
            .absolute()
            .left(ui.px(left))
            .top(ui.px(top))
            .w(ui.px(width))
            .h(ui.px(height))
            .justify_center()
            .child(
                v_flex()
                    .w(ui.px(width - PADDING[0] * 2.))
                    .gap(ui.px(ROW_GAP))
                    .children(counts)
                    .children(radiance),
            )
    }

    fn pity_row(&self, name: &'static str, count: String, certain: u32, bar: Node) -> Node {
        let ui = self.ui;
        let small = |text: String| div().text_size(ui.px(12.)).text_color(faint()).child(text);
        let count = h_flex()
            .items_baseline()
            .child(
                div()
                    .text_size(ui.px(18.))
                    .font_weight(FontWeight::BOLD)
                    .child(count),
            )
            .child(small(format!("/{certain}")));
        let line = h_flex()
            .justify_between()
            .whitespace_nowrap()
            .h(ui.px(ROW[0]))
            .line_height(ui.px(ROW[0]))
            .child(small(name.to_owned()))
            .child(count);
        v_flex().gap(ui.px(ROW[1])).child(line).child(bar)
    }

    fn bar(&self, color: Hsla, share: f32) -> Node {
        let bar = div().h_full().rounded_full().bg(color).w(relative(share));
        div()
            .h(self.ui.px(ROW[2]))
            .rounded_full()
            .bg(rgba(0xffffff1f))
            .child(bar)
    }
}

#[cfg(test)]
mod tests {
    use aaru_core::decoder::Direction;

    use super::*;

    #[test]
    fn shows_only_over_the_wish_screen() {
        let settings = Settings {
            overlay_pity: Some(true),
            ..Settings::default()
        };
        let mut model = Model::new(&settings).unwrap();
        let wishes = r#"{"timezone": 1, "wishes": [
            {"id": 1, "gacha": 302, "time": "2026-12-01T12:00:00", "stars": 3, "item": 0}
        ]}"#;
        let open = |model: &mut Model| {
            model.world.command(1_000, Direction::Sent, 27996, &[]);
        };
        open(&mut model);
        assert_eq!(Pity::new(&model, &settings, 1_000), None, "no history");
        model.wishes = serde_json::from_str(wishes).unwrap();
        let pity = Pity::new(&model, &settings, 1_000).unwrap();
        assert_eq!(pity.counts, Some([[0, 90], [1, 80]]));
        assert!(pity.radiance.is_none() && pity.size()[1] < Pity::example().size()[1]);
        assert_eq!(Pity::new(&model, &Settings::default(), 1_000), None);
        // Radiance alone. This history does not tell it.
        let alone = Settings {
            overlay_pity: Some(false),
            overlay_radiance: Some(true),
            ..Settings::default()
        };
        assert_eq!(Pity::new(&model, &alone, 1_000), None);
        let example = Pity::example().wanted(&alone).unwrap();
        assert!(example.counts.is_none() && example.radiance.is_some() && alone.over_game());
        assert!(example.size()[1] < pity.size()[1]);
        model.world.leave();
        assert_eq!(Pity::new(&model, &settings, 1_000), None);
    }
}
