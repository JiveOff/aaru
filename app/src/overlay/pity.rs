//! The pity over the wish screen, with the count of Capturing Radiance (place and look chosen by
//! Antoine on 2026-12-29). The game never tells which banner is on display: all of them are there,
//! side by side (Antoine chose this form among two on 2026-12-30).

use aaru_core::banners;
use aaru_core::wishes::{Banner, History, Radiance};
use gpui_kit::{FontWeight, Styled as _, px, rgba};

use super::node::{Node, div, h_flex, v_flex};
use super::{Drawing, Model, faint, panel, progress, theme};
use crate::settings::Settings;
use crate::text::Text;

/// Of a name, then of a count.
const LINES: [f32; 2] = [15., 21.];
/// Around the cells. The border is part of it.
const PADDING: [f32; 2] = [4., 7.];
/// The marks of Radiance, side by side.
const MARK: [f32; 2] = [8., 5.];
const MARK_GAP: f32 = 3.;
/// On the left of a cell.
const CELL_PADDING: f32 = 11.;
/// Width of the cell of Radiance, without the pity.
const ALONE: f32 = 78.;

/// Seconds that a count takes to change, by one and by ten or more.
const ROLL: [f32; 2] = [0.6, 1.2];
/// Seconds that a mark of Radiance takes to light up.
const LIGHTS: f32 = 0.8;
/// Then everything is in place.
pub(super) const CHANGE: f32 = 1.2;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Pity {
    /// Wishes since the last 5-star of each banner on offer.
    /// Empty: not wanted.
    since: Vec<(Banner, u32)>,
    /// `None`: not wanted, or the history does not tell.
    radiance: Option<Radiance>,
}

impl Pity {
    fn count(&self, banner: Banner) -> Option<u32> {
        let mut counts = self.since.iter();
        counts.find(|(b, _)| *b == banner).map(|(_, count)| *count)
    }

    /// While the wish screen is open, with a history.
    pub(super) fn new(model: &Model, settings: &Settings, now: i64) -> Option<Self> {
        if model.wishes.wishes.is_empty() {
            return None;
        }
        let opened = model.world.wish_screen(now)?;
        let chronicled = match &model.world.banners {
            Some(banners) => banners.contains(&Banner::Chronicled),
            None => banners::has_chronicled(now, model.wishes.timezone),
        };
        Self::of(&model.wishes.revealed(opened, now), chronicled).wanted(settings)
    }

    /// What the settings ask for. `None`: nothing.
    pub(super) fn wanted(mut self, settings: &Settings) -> Option<Self> {
        if !settings.shows_pity() {
            self.since.clear();
        }
        self.radiance = self.radiance.filter(|_| settings.shows_radiance());
        (!self.since.is_empty() || self.radiance.is_some()).then_some(self)
    }

    fn of(history: &History, chronicled: bool) -> Self {
        let usual = [Banner::Character, Banner::Weapon, Banner::Standard];
        let banners = usual
            .into_iter()
            .chain(chronicled.then_some(Banner::Chronicled));
        Self {
            since: banners
                .map(|banner| (banner, history.pulls(banner).since_five))
                .collect(),
            radiance: history.radiance(),
        }
    }

    /// Made up, for the settings.
    pub(super) fn example() -> Self {
        Self {
            since: vec![
                (Banner::Character, 41),
                (Banner::Weapon, 12),
                (Banner::Standard, 27),
            ],
            radiance: Some(Radiance {
                losses: 2,
                at_least: false,
            }),
        }
    }

    pub(super) fn size(&self) -> [f32; 2] {
        let cells: f32 = self.since.iter().map(|(banner, _)| width(*banner)).sum();
        // Radiance alone.
        let cells = if self.since.is_empty() { ALONE } else { cells };
        let height = LINES.iter().sum::<f32>();
        [cells + PADDING[0] * 2., height + PADDING[1] * 2.]
    }
}

/// Of its cell, with room for its name in any language. GPUI only knows the width of a text once
/// drawn.
fn width(banner: Banner) -> f32 {
    match banner {
        // With Radiance.
        Banner::Character => 86.,
        Banner::Weapon => 64.,
        _ => 79.,
    }
}

/// Seconds that a count takes to change by this much.
fn roll_length(by: u32) -> f32 {
    ROLL[0] + (ROLL[1] - ROLL[0]) * (by as f32 / 10.).min(1.)
}

/// The count on display at this share of the way, and how much of a line it has gone up, giving
/// way to the next one.
fn between(before: u32, after: u32, share: f32) -> (u32, f32) {
    let place = before as f32 + (after as f32 - before as f32) * share;
    (place.floor() as u32, place.fract())
}

fn name(banner: Banner, text: &Text) -> &'static str {
    match banner {
        Banner::Character => text.overlay.pity_character,
        Banner::Weapon => text.overlay.pity_weapon,
        Banner::Chronicled => text.overlay.pity_chronicled,
        Banner::Standard | Banner::Beginner => text.overlay.pity_standard,
    }
}

impl Drawing<'_> {
    pub(super) fn pity(&self, pity: &Pity) -> Node {
        let ui = self.ui;
        let [left, top] = self.layout.pity.position(pity.size(), self.screen);
        let cells = pity.since.iter().enumerate().map(|(i, (banner, since))| {
            // About the characters only.
            let radiance = pity.radiance.filter(|_| *banner == Banner::Character);
            let name = name(*banner, self.text);
            let count = self.rolling(*banner, *since);
            let cell = self.pity_cell(name, width(*banner), Some(count), radiance);
            if i > 0 {
                let line = div().absolute().left_0().top_0().bottom_0();
                cell.child(line.w(px(1.)).bg(rgba(0xffffff1c)))
            } else {
                cell
            }
        });
        let alone = pity.radiance.filter(|_| pity.since.is_empty());
        let alone = alone.map(|r| self.pity_cell(self.text.wishes.radiance, ALONE, None, Some(r)));
        let [wide, high] = pity.size();
        panel(ui, 0.88)
            .absolute()
            .left(ui.px(left))
            .top(ui.px(top))
            .w(ui.px(wide))
            .h(ui.px(high))
            .justify_center()
            .children(cells)
            .children(alone)
    }

    fn pity_cell(
        &self,
        name: &'static str,
        width: f32,
        count: Option<Node>,
        radiance: Option<Radiance>,
    ) -> Node {
        let ui = self.ui;
        let line = |height: f32| {
            h_flex()
                .whitespace_nowrap()
                .h(ui.px(height))
                .line_height(ui.px(height))
        };
        let name = line(LINES[0])
            .text_size(ui.px(11.))
            .text_color(faint())
            .child(name);
        let counts = line(LINES[1])
            .gap(ui.px(6.))
            .text_size(ui.px(17.))
            .font_weight(FontWeight::BOLD)
            .children(count)
            .children(radiance.map(|radiance| self.radiance(radiance)));
        v_flex()
            .relative()
            .flex_shrink_0()
            .w(ui.px(width))
            .pl(ui.px(CELL_PADDING))
            .child(name)
            .child(counts)
    }

    /// A new count comes from below as on a meter, through those in between. After a 5-star, it
    /// goes back down.
    fn rolling(&self, banner: Banner, count: u32) -> Node {
        let ui = self.ui;
        let before = self.motion.rolled.as_ref();
        let before = before.and_then(|(pity, at)| Some((pity.count(banner)?, *at)));
        let at_rest = || div().child(count.to_string());
        let Some((before, at)) = before.filter(|(before, _)| *before != count) else {
            return at_rest();
        };
        let share = progress(Some(at), roll_length(before.abs_diff(count)));
        if share >= 1. {
            return at_rest();
        }
        let (first, risen) = between(before, count, share);
        let number = |number: u32, line: f32| {
            let top = ui.px(line * LINES[1]);
            div().absolute().left_0().top(top).child(number.to_string())
        };
        // Out of sight, zeros give their width: what follows only moves with one more digit or less.
        let digits = (first + 1).to_string().len();
        let widest = div().opacity(0.).child("0".repeat(digits));
        div()
            .relative()
            .overflow_hidden()
            .h(ui.px(LINES[1]))
            .child(widest)
            .child(number(first, -risen))
            .child(number(first + 1, 1. - risen))
    }

    /// One mark for each 50/50 lost.
    fn radiance(&self, radiance: Radiance) -> Node {
        let ui = self.ui;
        let before = self.motion.rolled.as_ref();
        let (before, share) = before.map_or((None, 1.), |(pity, at)| {
            (pity.radiance, progress(Some(*at), LIGHTS))
        });
        let marks = (0..Radiance::CERTAIN).map(|mark| {
            let lit = |radiance: Radiance| f32::from(u8::from(mark < radiance.losses));
            let (from, to) = (lit(before.unwrap_or(radiance)), lit(radiance));
            let light = theme::yellow().opacity(from + (to - from) * share);
            div()
                .w(ui.px(MARK[0]))
                .h(ui.px(MARK[1]))
                .rounded_full()
                .bg(rgba(0xffffff33))
                .child(div().size_full().rounded_full().bg(light))
        });
        let more = radiance
            .at_least
            .then(|| div().text_size(ui.px(11.)).text_color(faint()).child("≥"));
        h_flex().gap(ui.px(MARK_GAP)).children(more).children(marks)
    }
}

#[cfg(test)]
mod tests {
    use aaru_core::decoder::Direction;

    use super::*;

    #[test]
    fn counts_roll_both_ways() {
        assert_eq!(between(32, 42, 0.), (32, 0.));
        assert_eq!(between(32, 42, 0.25), (34, 0.5));
        assert_eq!(between(41, 0, 1.), (0, 0.));
        assert_eq!(between(7, 6, 0.5), (6, 0.5));
        assert!(roll_length(1) < roll_length(10));
        assert!(roll_length(90).max(LIGHTS) <= CHANGE);
    }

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
        let usual = [
            (Banner::Character, 0),
            (Banner::Weapon, 1),
            (Banner::Standard, 0),
        ];
        // Long before the first Chronicled Wish.
        assert_eq!(pity.since, usual);
        assert!(pity.radiance.is_none());
        model.world.banners = Some(vec![Banner::Chronicled]);
        let more = Pity::new(&model, &settings, 1_000).unwrap();
        assert_eq!(more.since.last(), Some(&(Banner::Chronicled, 0)));
        assert!(more.size()[0] > pity.size()[0]);
        assert_eq!(Pity::new(&model, &Settings::default(), 1_000), None);
        // Radiance alone. This history does not tell it.
        let alone = Settings {
            overlay_pity: Some(false),
            overlay_radiance: Some(true),
            ..Settings::default()
        };
        assert_eq!(Pity::new(&model, &alone, 1_000), None);
        let example = Pity::example().wanted(&alone).unwrap();
        assert!(example.since.is_empty() && example.radiance.is_some() && alone.over_game());
        assert!(example.size()[0] < pity.size()[0]);
        model.world.leave();
        assert_eq!(Pity::new(&model, &settings, 1_000), None);
    }
}
