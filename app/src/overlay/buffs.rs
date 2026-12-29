//! The buffs on the character played: what each one comes from, who gives it, and a ring
//! that empties until it ends. No text by default: it is looked at in the middle of a fight.
//! The amounts are an option (both asked by Antoine on 2026-12-29).

use std::f32::consts::TAU;

use aaru_core::buffs::{Origin, Stat, Stats};
use aaru_core::combat::{Active, Element, Left, Source};
use aaru_core::gear;
use aaru_core::images::TALENTS;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{FontWeight, Hsla, Styled as _, rgb, rgba};

use super::node::{Child, Node, Polygon, div, h_flex, v_flex};
use super::{DEMO, Drawing, Model, Ui, color, fighting, panel, theme};
use crate::assets::has_image;
use crate::settings::Settings;
use crate::text::Text;

/// Side of a buff in a row this long at most, then in several rows.
const LARGE: (usize, f32) = (6, 46.);
const SMALL: (usize, f32) = (9, 34.);
const GAP: f32 = 14.;
/// With the amounts: between two buffs, then above the text, and its two lines.
const WIDE_GAP: f32 = 30.;
const LINES: [f32; 3] = [5., 17., 14.];
const ROW_GAP: f32 = 10.;
/// The border is part of it.
const PADDING: [f32; 2] = [14., 11.];
/// Thickness of the ring, for a side of 1. The same goes for the lengths below.
const RING: f32 = 0.075;
const IMAGE: f32 = 0.7;
const GIVER: f32 = 0.46;
/// How far the giver's face goes out.
const OUT: [f32; 2] = [0.14, 0.08];
/// Steps of a whole ring: it is only drawn again when it shows.
const STEPS: f32 = 120.;
/// Milliseconds left, and share, under which the end is close.
const SOON: (i64, f32) = (5_000, 1. / 3.);
/// Seconds that each made-up buff lasts.
const EXAMPLE_LASTS: f32 = 20.;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Buffs {
    tiles: Vec<Tile>,
    small: bool,
    amounts: bool,
}

#[derive(Clone, Debug, PartialEq)]
struct Tile {
    image: Option<Image>,
    giver: Option<Image>,
    color: Hsla,
    /// In `STEPS`. `None`: nobody knows when it ends.
    left: Option<u8>,
    /// How much, and of what.
    amount: Option<[String; 2]>,
}

/// Folder and name.
type Image = (&'static str, String);

impl Buffs {
    /// During a fight, or as soon as enemies come: what is given before the first hit counts.
    pub(super) fn new(model: &Model, settings: &Settings, now: i64) -> Option<Self> {
        if !settings.overlay_buffs || !fighting(model) && !model.combat.is_engaged() {
            return None;
        }
        let active = model.combat.active_buffs(now);
        let amounts = settings.overlay_buff_amounts;
        let text = amounts.then(|| Text::of(settings.language));
        let tiles = active.iter().map(|a| Tile::new(model, a, text));
        Self::of(tiles.collect(), amounts)
    }

    fn of(tiles: Vec<Tile>, amounts: bool) -> Option<Self> {
        let small = tiles.len() > LARGE.0;
        (!tiles.is_empty()).then_some(Self {
            tiles,
            small,
            amounts,
        })
    }

    /// Does not change size back and forth for a single buff.
    pub(super) fn follow(&mut self, before: &Self) {
        self.small |= before.small && self.tiles.len() + 1 >= LARGE.0;
    }

    /// Made up, for the settings.
    pub(super) fn example(text: &Text, amounts: bool) -> Self {
        let [mavuika, citlali, xilonen, bennett] =
            DEMO.map(|(avatar, element, _)| (avatar, theme::element(element)));
        let talent = |name: &str| (TALENTS, name.to_owned());
        let tiles = [
            (
                xilonen,
                ("weapons", "11516".to_owned()),
                Some(98),
                Stat::ElementDamage(Element::Geo),
                0.256,
            ),
            (
                xilonen,
                ("artifacts", "15037_0".to_owned()),
                Some(84),
                Stat::ElementDamage(Element::Geo),
                0.4,
            ),
            (
                mavuika,
                talent("UI_Talent_S_Mavuika_05"),
                Some(60),
                Stat::AtkRatio,
                0.3,
            ),
            (
                citlali,
                talent("UI_Talent_S_Citlali_01"),
                Some(24),
                Stat::FlatDamage,
                1_800.,
            ),
            (
                citlali,
                talent("UI_Talent_S_Citlali_02"),
                None,
                Stat::Mastery,
                250.,
            ),
            (bennett, talent("Skill_E_Bennett_01"), None, Stat::Atk, 897.),
        ];
        let tiles = tiles.map(|((avatar, color), image, left, stat, value)| Tile {
            image: Some(image),
            giver: Some(face(avatar)),
            color,
            left,
            amount: Some([text.buff_amount(stat, value), text.buff_label(stat)]),
        });
        Self {
            tiles: tiles.into(),
            small: false,
            amounts,
        }
    }

    /// The same, after this many seconds of a made-up fight that goes on.
    pub(super) fn after(mut self, time: f32) -> Self {
        for tile in &mut self.tiles {
            if let Some(left) = &mut tile.left {
                let share = (f32::from(*left) / STEPS - time / EXAMPLE_LASTS).rem_euclid(1.);
                *left = (share * STEPS).ceil() as u8;
                if share * EXAMPLE_LASTS * 1_000. < SOON.0 as f32 {
                    tile.color = theme::red();
                }
            }
        }
        self
    }

    fn side(&self) -> f32 {
        if self.small { SMALL.1 } else { LARGE.1 }
    }

    /// How many in each row, all but the last one.
    fn per_row(&self) -> usize {
        let count = self.tiles.len();
        count.div_ceil(count.div_ceil(SMALL.0).max(1)).max(1)
    }

    fn gap(&self) -> f32 {
        if self.amounts { WIDE_GAP } else { GAP }
    }

    pub(super) fn size(&self) -> [f32; 2] {
        let (columns, side) = (self.per_row(), self.side());
        let rows = self.tiles.len().div_ceil(columns);
        let text = if self.amounts { LINES.iter().sum() } else { 0. };
        let length = |count: usize, side: f32, gap: f32| count as f32 * (side + gap) - gap;
        [
            length(columns, side, self.gap()) + PADDING[0] * 2.,
            length(rows, side + text, ROW_GAP) + PADDING[1] * 2.,
        ]
    }
}

fn face(avatar: u64) -> Image {
    ("avatars", avatar.to_string())
}

impl Tile {
    fn new(model: &Model, active: &Active, text: Option<&Text>) -> Self {
        let buff = &active.buff;
        let image = match buff.origin() {
            Some(Origin::Weapon(id)) => Some(("weapons", id.to_string())),
            // Some sets have no flower.
            Some(Origin::Set(id)) => {
                let mut slots = (0..5).map(|slot| format!("{id}_{slot}"));
                let name = slots.find(|name| has_image(&format!("artifacts/{name}")));
                name.map(|name| ("artifacts", name))
            }
            _ => buff.talent_image().map(|name| (TALENTS, name.to_owned())),
        };
        let (giver, tint) = match buff.source {
            Source::Avatar { avatar, .. } => (Some(face(avatar)), color(model, avatar)),
            Source::Monster(id) => {
                let icon = gear::monster_icon(id);
                (
                    icon.map(|icon| ("monsters", icon.to_owned())),
                    theme::secondary(),
                )
            }
            _ => (None, theme::secondary()),
        };
        let element = model.combat.on_field;
        let element = element.and_then(|avatar| model.roster.element(avatar));
        let amount = text.zip(main_stat(&active.stats, element));
        let ends = active.left.is_some_and(is_ending);
        Self {
            image,
            giver,
            color: if ends || active.lowers {
                theme::red()
            } else {
                tint
            },
            left: active.left.map(|left| (left.share * STEPS).ceil() as u8),
            amount: amount.map(|(text, (stat, value))| {
                let value = value.map_or("?".into(), |value| text.buff_amount(stat, value));
                [value, text.buff_label(stat)]
            }),
        }
    }
}

/// The one that matters most to damage: a single amount fits. `element`: of who has it.
fn main_stat(stats: &Stats, element: Option<Element>) -> Option<(Stat, Option<f32>)> {
    let rank = |stat: Stat| match stat.parts().0 {
        Stat::ElementDamage(own) if Some(own) == element => 0,
        Stat::Damage => 1,
        Stat::FlatDamage => 2,
        Stat::ReactionDamage(_) => 3,
        Stat::ElementDamage(_) => 4,
        Stat::Atk | Stat::AtkRatio => 5,
        Stat::CritDamage => 6,
        Stat::CritRate => 7,
        Stat::Mastery => 8,
        Stat::Hp | Stat::HpRatio | Stat::Def | Stat::DefRatio => 9,
        _ => 10,
    };
    stats.iter().min_by_key(|(stat, _)| rank(*stat)).copied()
}

fn is_ending(left: Left) -> bool {
    left.share < SOON.1 && left.ms.is_none_or(|ms| ms < SOON.0)
}

impl Drawing<'_> {
    pub(super) fn buffs(&self, buffs: &Buffs) -> Node {
        let (ui, side) = (self.ui, buffs.side());
        let [left, top] = self.layout.buffs.position(buffs.size(), self.screen);
        let rows = buffs.tiles.chunks(buffs.per_row()).map(|tiles| {
            let tiles = tiles.iter().map(|t| {
                let icon = tile(t, side, ui);
                match &t.amount {
                    Some(amount) if buffs.amounts => with_amount(icon, amount, buffs, ui),
                    _ => icon,
                }
            });
            h_flex()
                .justify_center()
                .gap(ui.px(buffs.gap()))
                .children(tiles)
        });
        let [width, height] = buffs.size();
        panel(ui, 0.8)
            .absolute()
            .left(ui.px(left))
            .top(ui.px(top))
            .w(ui.px(width))
            .h(ui.px(height))
            .justify_center()
            .child(v_flex().gap(ui.px(ROW_GAP)).children(rows))
    }
}

/// The text is wider than the icon, and must not push the others.
fn with_amount(icon: Node, [amount, label]: &[String; 2], buffs: &Buffs, ui: Ui) -> Node {
    let side = buffs.side();
    let (large, small) = if buffs.small {
        (12.5, 10.)
    } else {
        (14.5, 11.)
    };
    let line = |text: &String, size: f32, height: f32| {
        h_flex()
            .justify_center()
            .whitespace_nowrap()
            .h(ui.px(height))
            .text_size(ui.px(size))
            .line_height(ui.px(height))
            .child(text.clone())
    };
    let text = v_flex()
        .absolute()
        .top(ui.px(side + LINES[0]))
        .left(ui.px(-WIDE_GAP / 2.))
        .w(ui.px(side + WIDE_GAP))
        .child(line(amount, large, LINES[1]).font_weight(FontWeight::BOLD))
        .child(line(label, small, LINES[2]).text_color(theme::secondary()));
    div()
        .relative()
        .flex_shrink_0()
        .w(ui.px(side))
        .h(ui.px(side + LINES.iter().sum::<f32>()))
        .child(icon)
        .child(text)
}

fn tile(tile: &Tile, side: f32, ui: Ui) -> Node {
    // Alone, the giver takes the place of what they give with.
    let (image, giver) = match (&tile.image, &tile.giver) {
        (Some(image), giver) => (Some(image), giver.as_ref()),
        (None, giver) => (giver.as_ref(), None),
    };
    let whole = |(folder, name): &Image, size: f32| Child::Whole {
        folder,
        name: name.clone(),
        size: ui.px(size),
    };
    let edge = side * (1. - IMAGE) / 2.;
    let place = |left: f32, top: f32| div().absolute().left(ui.px(left)).top(ui.px(top));
    let small = side * GIVER;
    div()
        .relative()
        .flex_shrink_0()
        .size(ui.px(side))
        .rounded_full()
        .bg(rgb(0x1b1d20))
        .child(place(0., 0.).child(ring(1., side, rgba(0xffffff26).into(), ui)))
        .when_some(tile.left, |this, left| {
            let ring = ring(f32::from(left) / STEPS, side, tile.color, ui);
            this.child(place(0., 0.).child(ring))
        })
        // A debuff whose end is not known.
        .when(tile.left.is_none() && tile.color == theme::red(), |this| {
            this.child(place(0., 0.).child(ring(1., side, tile.color, ui)))
        })
        .children(image.map(|image| place(edge, edge).child(whole(image, side * IMAGE))))
        .children(giver.map(|(folder, name)| {
            let corner = |out: f32| side * (1. + out) - small;
            let face = ui.picture(folder, name, small).bg(rgb(0x26282c));
            place(corner(OUT[0]), corner(OUT[1])).child(face)
        }))
}

/// From the top, clockwise.
fn ring(share: f32, side: f32, color: Hsla, ui: Ui) -> Polygon {
    let parts = (share * STEPS / 2.).ceil().max(1.) as usize;
    let at = |radius: f32, part: usize| {
        let angle = part as f32 / parts as f32 * share * TAU;
        let half = side / 2.;
        [half + radius * angle.sin(), half - radius * angle.cos()].map(|l| ui.px(l))
    };
    let (outer, inner) = (side / 2., side * (0.5 - RING));
    let out = (0..=parts).map(|part| at(outer, part));
    let back = (0..=parts).rev().map(|part| at(inner, part));
    Polygon {
        corners: out.chain(back).collect(),
        color,
        size: ui.px(side),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn buffs(count: usize) -> Buffs {
        let tile = Buffs::example(Text::of(aaru_core::lang::Lang::English), false).tiles[0].clone();
        Buffs::of(vec![tile; count], false).unwrap()
    }

    #[test]
    fn shows_what_matters_most_to_damage() {
        let stats = vec![
            (Stat::HealingReceived, Some(0.4)),
            (Stat::Atk, Some(100.)),
            (Stat::ElementDamage(Element::Cryo), Some(0.2)),
        ];
        let main = main_stat(&stats, Some(Element::Cryo));
        assert_eq!(main, Some(stats[2]));
        let furina = vec![stats[0], (Stat::Damage, Some(0.75))];
        let (stat, value) = main_stat(&furina, Some(Element::Pyro)).unwrap();
        let text = Text::of(aaru_core::lang::Lang::English);
        assert_eq!(text.buff_label(stat), "DMG");
        assert_eq!(text.buff_amount(stat, value.unwrap()), "+75%");
    }

    #[test]
    fn stays_compact_with_many_buffs() {
        assert_eq!(buffs(6).size(), [374., 68.]);
        for count in 1..=30 {
            assert!(buffs(count).size()[0] <= 446., "{count}");
        }
        assert_eq!(buffs(9).per_row(), 9);
        assert_eq!(buffs(10).per_row(), 5);
        assert_eq!(buffs(14).per_row(), 7);
        assert!(Buffs::of(Vec::new(), true).is_none());
    }

    #[test]
    fn does_not_change_size_for_one_buff() {
        let before = buffs(7);
        let after = |count| {
            let mut after = buffs(count);
            after.follow(&before);
            after.small
        };
        assert!(before.small && after(6) && after(5) && !after(4));
    }

    #[test]
    fn warns_only_near_the_end() {
        let ending = |share, ms| is_ending(Left { share, ms });
        assert!(ending(0.2, Some(3_000)) && ending(0.2, None));
        assert!(!ending(0.8, Some(4_000)) && !ending(0.3, Some(9_000)));
    }
}
