//! The buffs on the character played: what each one comes from, who gives it, and a ring
//! that empties until it ends. No text by default: it is looked at in the middle of a fight.
//! The amounts are an option.

use std::f32::consts::TAU;

use aaru_core::account::gear;
use aaru_core::combat::buffs::{Origin, Stat, Stats};
use aaru_core::combat::{Active, Element, Source};
use aaru_core::online::images::TALENTS;
use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{FontWeight, Hsla, Styled as _, hsla, rgb, rgba};

use super::node::{Child, Node, Polygon, div, h_flex, v_flex};
use super::preview::{Given, seconds};
use super::{DEMO, Drawing, Model, Ui, color, fighting, panel, theme};
use crate::assets::has_image;
use crate::settings::Settings;
use crate::text::Text;
use crate::view::motion::smooth;
use serde::{Deserialize, Serialize};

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
const EMBLEM: f32 = 0.55;
/// How far the giver's face goes out.
const OUT: [f32; 2] = [0.14, 0.08];
/// Steps of a whole ring: it is only drawn again when it shows.
const STEPS: f32 = 120.;
const ARRIVES: f32 = 0.35;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Buffs {
    tiles: Vec<Tile>,
    small: bool,
    amounts: bool,
    ring: Ring,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ring {
    #[default]
    Element,
    Time,
}

#[derive(Clone, Debug, PartialEq)]
struct Tile {
    image: Option<Image>,
    giver: Option<Image>,
    /// Given by the place: neither an image nor a giver.
    of_place: bool,
    color: Hsla,
    lowers: bool,
    /// In `STEPS`. `None`: nobody knows when it ends.
    left: Option<u8>,
    amount: Option<[String; 2]>,
    /// How much of it has come, from 0 to 1. Only in an example.
    shown: f32,
}

type Image = (&'static str, String);

impl Buffs {
    /// During a fight, or as soon as enemies come: what is given before the first hit counts.
    /// `anytime`: outside fights too.
    pub(super) fn new(model: &Model, settings: &Settings, anytime: bool, now: i64) -> Option<Self> {
        let fights = fighting(model) || model.combat.is_engaged();
        if !settings.shows_buffs() || !fights && !anytime {
            return None;
        }
        let mut active = model.combat.active_buffs(now);
        active.retain(|a| fights || !a.is_lasting(now));
        let amounts = settings.overlay_buff_amounts;
        let text = amounts.then(|| Text::of(settings.language));
        let tiles = active.iter().map(|a| Tile::new(model, a, text));
        Self::of(tiles.collect(), amounts, settings.overlay_buff_ring)
    }

    fn of(tiles: Vec<Tile>, amounts: bool, ring: Ring) -> Option<Self> {
        let small = tiles.len() > LARGE.0;
        (!tiles.is_empty()).then_some(Self {
            tiles,
            small,
            amounts,
            ring,
        })
    }

    /// Does not change size back and forth for a single buff.
    pub(super) fn follow(&mut self, before: &Self) {
        self.small |= before.small && self.tiles.len() + 1 >= LARGE.0;
    }

    pub(super) fn example(text: &Text, amounts: bool, ring: Ring) -> Self {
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
            of_place: false,
            color,
            lowers: false,
            left,
            amount: Some([text.buff_amount(stat, value), text.buff_label(stat)]),
            shown: 1.,
        });
        Self {
            tiles: tiles.into(),
            small: false,
            amounts,
            ring,
        }
    }

    /// Those of a fight told beforehand, `now` seconds after its first hit, on the one played.
    pub(super) fn played(
        given: &'static [Given],
        team: &[(u64, Element)],
        played: usize,
        now: f32,
    ) -> Option<Self> {
        let on = |buff: &&Given| {
            let gone = buff.until.is_some_and(|until| now >= seconds(until));
            buff.on.contains(&played) && now >= seconds(buff.from) && !gone
        };
        let tiles = given.iter().filter(on).map(|buff| {
            let (avatar, element) = team[buff.by];
            let left = buff.until.zip(buff.lasts).map(|(until, lasts)| {
                let share = (seconds(until) - now) / seconds(lasts);
                (share.min(1.) * STEPS).ceil() as u8
            });
            Tile {
                image: Some((buff.image.0.as_str(), buff.image.1.clone())),
                giver: Some(face(avatar)),
                of_place: false,
                color: theme::element(element),
                lowers: false,
                left,
                amount: None,
                shown: smooth(now, (seconds(buff.from), ARRIVES)),
            }
        });
        Self::of(tiles.collect(), false, Ring::Element)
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
        let coming: f32 = self.tiles.iter().map(|tile| 1. - tile.shown).sum();
        [
            length(columns, side, self.gap()) - coming * (side + self.gap()) + PADDING[0] * 2.,
            length(rows, side + text, ROW_GAP) + PADDING[1] * 2.,
        ]
    }
}

fn face(avatar: u64) -> Image {
    ("avatars", avatar.to_string())
}

impl Tile {
    /// Red for what weakens, whatever was chosen.
    fn ring(&self, colors: Ring) -> Hsla {
        match (colors, self.left) {
            _ if self.lowers => theme::red(),
            (Ring::Time, Some(left)) => faded(f32::from(left) / STEPS),
            _ => self.color,
        }
    }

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
        Self {
            image,
            giver,
            of_place: matches!(
                buff.origin(),
                Some(Origin::LeyLine | Origin::Benediction(_))
            ),
            color: tint,
            lowers: active.lowers,
            left: active.left.map(|left| (left.share * STEPS).ceil() as u8),
            amount: amount.map(|(text, (stat, value))| {
                let value = value.map_or("?".into(), |value| text.buff_amount(stat, value));
                [value, text.buff_label(stat)]
            }),
            shown: 1.,
        }
    }
}

fn faded(share: f32) -> Hsla {
    let [red, yellow, green] = [0., 0.125, 0.4];
    let hue = if share > 0.5 {
        yellow + (green - yellow) * (share * 2. - 1.)
    } else {
        red + (yellow - red) * share * 2.
    };
    hsla(hue, 0.75, 0.6, 1.)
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

impl Drawing<'_> {
    pub(super) fn buffs(&self, buffs: &Buffs) -> Node {
        let (ui, side) = (self.ui, buffs.side());
        let [left, top] = self.layout.buffs.position(buffs.size(), self.screen);
        let rows = buffs.tiles.chunks(buffs.per_row()).map(|tiles| {
            let tiles = tiles.iter().map(|t| {
                let icon = tile(t, buffs.ring, side, ui);
                match &t.amount {
                    Some(amount) if buffs.amounts => with_amount(icon, amount, buffs, ui),
                    _ if t.shown < 1. => coming(icon, t.shown, buffs, ui),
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

/// Makes room between the others as it comes.
fn coming(icon: Node, shown: f32, buffs: &Buffs, ui: Ui) -> Node {
    let side = buffs.side();
    let width = side * shown - buffs.gap() * (1. - shown);
    let left = (width - side) / 2.;
    div()
        .relative()
        .flex_shrink_0()
        .w(ui.px(width.max(0.)))
        .ml(ui.px(width.min(0.)))
        .h(ui.px(side))
        .opacity(shown)
        .child(div().absolute().top_0().left(ui.px(left)).child(icon))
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

fn tile(tile: &Tile, colors: Ring, side: f32, ui: Ui) -> Node {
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
            let ring = ring(f32::from(left) / STEPS, side, tile.ring(colors), ui);
            this.child(place(0., 0.).child(ring))
        })
        // A debuff whose end is not known.
        .when(tile.left.is_none() && tile.lowers, |this| {
            this.child(place(0., 0.).child(ring(1., side, theme::red(), ui)))
        })
        .when(tile.of_place && image.is_none(), |this| {
            let edge = side * (1. - EMBLEM) / 2.;
            this.child(place(edge, edge).child(Child::Icon {
                icon: IconName::Atom,
                color: theme::yellow(),
                size: ui.px(side * EMBLEM),
            }))
        })
        .children(image.map(|image| place(edge, edge).child(whole(image, side * IMAGE))))
        .children(giver.map(|(folder, name)| {
            let corner = |out: f32| side * (1. + out) - small;
            let face = ui.picture(folder, name, small).bg(rgb(0x26282c));
            place(corner(OUT[0]), corner(OUT[1])).child(face)
        }))
}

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
        let tile = Buffs::example(
            Text::of(aaru_core::lang::Lang::English),
            false,
            Ring::Element,
        )
        .tiles[0]
            .clone();
        Buffs::of(vec![tile; count], false, Ring::Element).unwrap()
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
        assert!(Buffs::of(Vec::new(), true, Ring::Element).is_none());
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
    fn the_ring_goes_from_green_to_red_only_if_asked() {
        let mut tile = buffs(1).tiles[0].clone();
        let mut ring = |left, lowers, ring| {
            (tile.left, tile.lowers) = (Some(left), lowers);
            tile.ring(ring)
        };
        let element = theme::element(Element::Geo);
        assert_eq!(ring(1, false, Ring::Element), element);
        let hues = [120, 60, 1].map(|left| ring(left, false, Ring::Time).h);
        assert!(hues[0] > hues[1] && hues[1] > hues[2]);
        assert_eq!(ring(120, true, Ring::Time), theme::red());
    }
}
