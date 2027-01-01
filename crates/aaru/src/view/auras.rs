//! What is left of each element on an enemy during a fight, on the axis of the timeline.

use std::collections::BTreeMap;

use aaru_core::combat::{Aura, AuraLevel, EntityId};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};

use super::buffs::Axis;
use super::timeline::{GUTTER, MARGIN};
use super::*;

const HEIGHT: f32 = 26.;
/// Under this, in U, nothing shows.
const TRACE: f32 = 0.005;
/// Hits stop an element for a moment: how long it stays cannot be told from that.
const HELD: f32 = 0.01;

/// One element on one enemy.
pub(super) struct Track<'a> {
    aura: Aura,
    changes: Vec<&'a AuraLevel>,
    /// Nothing is known of the enemy after this.
    end: i64,
}

/// What is there without a break: places on the chart, with what is left in U.
#[derive(Debug, Default, PartialEq)]
struct Stretch {
    points: Vec<(f32, f32)>,
    /// Whether it goes on beyond what is shown.
    before: bool,
    after: bool,
}

impl Track<'_> {
    /// Just before this time.
    fn at(&self, time: i64) -> Option<AuraLevel> {
        let known = self.changes.partition_point(|level| level.at < time);
        let last = self.changes.get(known.checked_sub(1)?)?;
        Some(last.later(time.min(self.end)))
    }

    fn highest(&self) -> f32 {
        self.changes
            .iter()
            .map(|level| level.left)
            .fold(0., f32::max)
    }

    /// What was left before and after, and the most in between if it came and went. Nothing if
    /// the element was not there.
    fn news(&self, from: i64, to: i64) -> Option<Vec<f32>> {
        if from > self.end {
            return None;
        }
        let left = |time| self.at(time).map_or(0., |level| level.left);
        let (before, after) = (left(from), left(to));
        let during = self.changes.iter().filter(|l| (from..to).contains(&l.at));
        let most = during.map(|level| level.left).fold(0., f32::max);
        match (before < TRACE, after < TRACE) {
            (true, true) if most < TRACE => None,
            (true, true) => Some(vec![0., most, 0.]),
            _ if (before - after).abs() < TRACE => Some(vec![after]),
            _ => Some(vec![before, after]),
        }
    }

    fn stretches(&self, axis: Axis) -> Vec<Stretch> {
        let first = axis.start + axis.step / 2;
        let last = first + axis.step * (axis.points as i64 - 1).max(1);
        let ends = self.changes.iter().skip(1).map(|next| next.at);
        let mut stretches: Vec<(Stretch, i64)> = Vec::new();
        for (level, next) in self.changes.iter().zip(ends.chain([self.end])) {
            let gone = match level.rate > 0. {
                true => level.at + (level.left / level.rate * 1000.) as i64,
                false => i64::MAX,
            };
            let stop = next.min(gone);
            let (from, to) = (level.at.max(first), stop.min(last));
            if level.left < TRACE || from >= to {
                continue;
            }
            let points = [from, to].map(|time| (axis.place(time), level.later(time).left));
            match stretches.last_mut().filter(|(_, until)| *until == from) {
                Some((stretch, until)) => {
                    stretch.points.extend(points);
                    stretch.after = stop > last;
                    *until = to;
                }
                None => {
                    let stretch = Stretch {
                        points: points.into(),
                        before: level.at < first,
                        after: stop > last,
                    };
                    stretches.push((stretch, to));
                }
            }
        }
        stretches.into_iter().map(|(stretch, _)| stretch).collect()
    }
}

fn tracks_of(fight: &Fight, enemy: EntityId) -> Vec<Track<'_>> {
    let mut tracks: BTreeMap<Aura, Vec<&AuraLevel>> = BTreeMap::new();
    for level in fight.auras.iter().filter(|level| level.target == enemy) {
        tracks.entry(level.aura).or_default().push(level);
    }
    let hits = fight.hits.iter().chain(&fight.absorbed);
    let hits = hits.filter(|hit| hit.target == enemy).map(|hit| hit.at);
    let told = tracks.values().flatten().map(|level| level.at);
    let end = hits.chain(told).max().unwrap_or_default();
    let tracks = tracks
        .into_iter()
        .map(|(aura, changes)| Track { aura, changes, end });
    tracks.filter(|track| track.highest() >= TRACE).collect()
}

/// Those that had an element, the one that took the most damage first.
fn enemies(fight: &Fight) -> Vec<EntityId> {
    let mut damage: BTreeMap<EntityId, f64> = BTreeMap::new();
    for level in &fight.auras {
        damage.entry(level.target).or_default();
    }
    for hit in fight.hits.iter().chain(&fight.absorbed) {
        if let Some(sum) = damage.get_mut(&hit.target) {
            *sum += f64::from(hit.damage);
        }
    }
    let mut enemies: Vec<_> = damage.into_iter().collect();
    enemies.sort_by(|(_, a), (_, b)| b.total_cmp(a));
    enemies.into_iter().map(|(enemy, _)| enemy).collect()
}

/// Several enemies of the same kind get a number.
fn numbered(names: Vec<String>) -> Vec<SharedString> {
    let count = |names: &[String], name: &String| names.iter().filter(|n| *n == name).count();
    let label = |(i, name): (usize, &String)| match count(&names, name) {
        1 => name.clone().into(),
        _ => format!("{name} {}", count(&names[..=i], name)).into(),
    };
    names.iter().enumerate().map(label).collect()
}

fn color(aura: Aura) -> Hsla {
    match aura {
        Aura::Pyro => theme::element(Affinity::Pyro),
        Aura::Hydro => theme::element(Affinity::Hydro),
        Aura::Cryo => theme::element(Affinity::Cryo),
        Aura::Electro => theme::element(Affinity::Electro),
        Aura::Dendro | Aura::BurningFuel => theme::element(Affinity::Dendro),
        Aura::Quicken => theme::green(),
        Aura::Frozen => theme::secondary(),
        Aura::Burning => theme::red(),
    }
}

fn icon(aura: Aura, size: f32) -> AnyElement {
    let state = |name| {
        let icon = Icon::new(name).size(px(size)).text_color(color(aura));
        icon.into_any_element()
    };
    match aura {
        Aura::Pyro => element_icon(Affinity::Pyro, size),
        Aura::Hydro => element_icon(Affinity::Hydro, size),
        Aura::Cryo => element_icon(Affinity::Cryo, size),
        Aura::Electro => element_icon(Affinity::Electro, size),
        Aura::Dendro | Aura::BurningFuel => element_icon(Affinity::Dendro, size),
        Aura::Quicken => state(IconName::Sprout),
        Aura::Frozen => state(IconName::Snowflake),
        Aura::Burning => state(IconName::Flame),
    }
}

impl Stats {
    /// The enemies to choose from, the one shown first, and its elements. Nothing for the
    /// fights saved before they were kept.
    pub(super) fn tracks<'a>(&self, fight: &'a Fight) -> (Vec<Choice>, Vec<Track<'a>>) {
        let enemies = enemies(fight);
        let chosen = self.fight_view.auras_of;
        let chosen = chosen.filter(|enemy| enemies.contains(enemy));
        let Some(chosen) = chosen.or_else(|| enemies.first().copied()) else {
            return Default::default();
        };
        let names = enemies.iter().map(|id| self.fighter(fight.enemies.get(id)));
        let names = numbered(names.collect());
        let choices = enemies.into_iter().zip(names);
        let choices = choices.map(|(enemy, name)| Choice {
            enemy,
            name,
            shown: enemy == chosen,
        });
        (choices.collect(), tracks_of(fight, chosen))
    }

    pub(super) fn auras(
        &self,
        enemies: &[Choice],
        tracks: &[Track],
        axis: Axis,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        if tracks.is_empty() {
            return None;
        }
        let open = self.settings.show_auras;
        let fold = gauges::fold("fold-auras", self.text().fight.auras, open);
        let fold = fold.on_click(cx.listener(move |this, _, _, cx| {
            this.settings.show_auras = !open;
            this.save();
            cx.notify();
        }));
        let header = h_flex()
            .px_2()
            .py_2()
            .gap_2()
            .justify_between()
            .border_t_1()
            .border_color(theme::border())
            .child(fold)
            .children(open.then(|| choose(enemies, cx)).flatten());
        let highest = tracks.iter().map(Track::highest).fold(1., f32::max);
        let lines = tracks.iter().filter(|_| open).enumerate();
        let lines = lines.map(|(i, track)| {
            let hint = SharedString::from(self.text().aura(track.aura));
            h_flex()
                .relative()
                .h(px(HEIGHT))
                .pl(px(GUTTER))
                .pr(px(MARGIN))
                .child(
                    div()
                        .id(("aura", i))
                        .absolute()
                        .left(px(16.))
                        .top(px(3.))
                        .tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx))
                        .child(icon(track.aura, 20.)),
                )
                .child(div().relative().size_full().child(slopes(
                    track.stretches(axis),
                    highest,
                    color(track.aura),
                )))
        });
        let lines = v_flex()
            .gap_3()
            .when(open, |this| this.pb_3())
            .children(lines);
        Some(v_flex().id("auras").child(header).child(lines))
    }

    pub(super) fn aura_news(
        &self,
        enemies: &[Choice],
        tracks: &[Track],
        from: i64,
        to: i64,
    ) -> Option<impl IntoElement + use<>> {
        if !self.settings.show_auras {
            return None;
        }
        let text = self.text();
        let lines = tracks.iter().filter_map(|track| {
            let left = track.news(from, to)?;
            // A frozen enemy thaws faster and faster.
            let steady = track.aura != Aura::Frozen;
            let after = track.at(to).filter(|after| after.rate > HELD && steady);
            let still = after.map(|after| after.left / after.rate);
            let still = still.filter(|seconds| *seconds >= 0.05);
            Some(
                h_flex()
                    .gap_2()
                    .child(icon(track.aura, 16.))
                    .child(div().flex_1().truncate().child(text.aura(track.aura)))
                    .children(still.map(|seconds| small_text(text.still(seconds))))
                    .child(text.units(&left)),
            )
        });
        let lines: Vec<_> = lines.collect();
        let shown = enemies
            .iter()
            .find(|choice| choice.shown && enemies.len() > 1);
        let title = match shown {
            Some(enemy) => format!("{} · {}", text.fight.auras, enemy.name),
            None => text.fight.auras.to_owned(),
        };
        (!lines.is_empty()).then(|| {
            v_flex()
                .pt(px(6.))
                .mt(px(2.))
                .gap(px(5.))
                .border_t_1()
                .border_color(theme::border())
                .child(small_text(title))
                .children(lines)
        })
    }
}

#[derive(Clone)]
pub(super) struct Choice {
    enemy: EntityId,
    name: SharedString,
    shown: bool,
}

fn choose(enemies: &[Choice], cx: &mut Context<Stats>) -> Option<AnyElement> {
    let name = enemies.iter().find(|choice| choice.shown)?.name.clone();
    if enemies.len() == 1 {
        return Some(small_text(name.into()).px_1().into_any_element());
    }
    let (stats, enemies) = (cx.entity(), enemies.to_vec());
    let button = Button::new("auras-of")
        .framed()
        .label(name)
        .dropdown_caret(true)
        .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
            enemies.iter().fold(menu, |menu, choice| {
                let (stats, enemy) = (stats.clone(), choice.enemy);
                let item = PopupMenuItem::new(choice.name.clone()).checked(choice.shown);
                menu.item(item.on_click(move |_, _, cx| {
                    stats.update(cx, |this, cx| {
                        this.fight_view.auras_of = Some(enemy);
                        cx.notify();
                    });
                }))
            })
        });
    Some(button.into_any_element())
}

fn slopes(stretches: Vec<Stretch>, highest: f32, color: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let base = bounds.bottom();
            let place = |(x, left): (f32, f32)| {
                let height = (bounds.size.height - px(1.)) * (left / highest);
                point(bounds.left() + bounds.size.width * x, base - height)
            };
            let line = Bounds::from_corners(
                point(bounds.left(), base - px(1.)),
                point(bounds.right(), base),
            );
            window.paint_quad(fill(line, theme::border()));
            for stretch in &stretches {
                let Some((first, last)) = stretch.points.first().zip(stretch.points.last()) else {
                    continue;
                };
                let (first, last) = ((first.0, 0.), (last.0, 0.));
                let points = stretch.points.iter().copied();
                let mut area = PathBuilder::fill();
                area.move_to(place(first));
                points.clone().for_each(|p| area.line_to(place(p)));
                area.line_to(place(last));
                area.close();
                let start = (!stretch.before).then_some(first);
                let end = (!stretch.after).then_some(last);
                let mut outline = start.into_iter().chain(points).chain(end).map(place);
                let mut edge = PathBuilder::stroke(px(1.));
                if let Some(start) = outline.next() {
                    edge.move_to(start);
                }
                outline.for_each(|p| edge.line_to(p));
                // A shape that cannot be drawn is not worth stopping for.
                if let Ok(area) = area.build() {
                    window.paint_path(area, color.opacity(0.25));
                }
                if let Ok(edge) = edge.build() {
                    window.paint_path(edge, color);
                }
            }
        },
    )
    .absolute()
    .inset_0()
}

#[cfg(test)]
mod tests {
    use super::{Aura, AuraLevel, Axis, Track, numbered};

    fn level(at: i64, left: f32, rate: f32) -> AuraLevel {
        AuraLevel {
            at,
            target: 1,
            aura: Aura::Hydro,
            left,
            rate,
        }
    }

    fn axis(start: i64, points: usize) -> Axis {
        Axis {
            origin: 0,
            total: 10_000,
            lead: 0,
            start,
            step: 1000,
            points,
        }
    }

    fn track(changes: &[AuraLevel]) -> Track<'_> {
        Track {
            aura: Aura::Hydro,
            changes: changes.iter().collect(),
            end: 9500,
        }
    }

    #[test]
    fn an_element_goes_away_little_by_little() {
        let changes = [
            level(1500, 0.8, 0.1),
            level(3500, 0.2, 0.1),
            level(7500, 0.8, 0.1),
            level(8500, 0.0, 0.0),
        ];
        let track = track(&changes);
        let stretches = track.stretches(axis(0, 11));
        let places = |i: usize| -> Vec<(f32, f32)> {
            let points = stretches[i].points.iter();
            let round = |v: f32| (v * 100.).round() / 100.;
            points.map(|(x, left)| (round(*x), round(*left))).collect()
        };
        // Nothing is told when it goes by itself.
        assert_eq!(places(0), [(0.1, 0.8), (0.3, 0.6), (0.3, 0.2), (0.5, 0.0)]);
        assert_eq!(places(1), [(0.7, 0.8), (0.8, 0.7)]);
        assert_eq!(stretches.len(), 2);
        assert!(!stretches[0].before && !stretches[1].after);
    }

    #[test]
    fn a_zoom_cuts_it_where_it_was() {
        let changes = [level(500, 0.8, 0.1)];
        let track = track(&changes);
        let stretches = track.stretches(axis(2000, 3));
        assert_eq!(stretches.len(), 1);
        assert!(stretches[0].before && stretches[0].after);
        let (x, left) = stretches[0].points[0];
        assert!(x == 0.0 && (left - 0.6).abs() < 0.001);
    }

    #[test]
    fn tells_what_a_hit_takes() {
        let changes = [
            level(1000, 0.8, 0.0),
            level(2000, 0.4, 0.0),
            level(3000, 0.0, 0.0),
            level(4000, 0.8, 0.0),
            level(4200, 0.0, 0.0),
        ];
        let track = track(&changes);
        assert_eq!(track.news(0, 500), None);
        assert_eq!(track.news(1200, 1800), Some(vec![0.8]));
        assert_eq!(track.news(2000, 2001), Some(vec![0.8, 0.4]));
        assert_eq!(track.news(3000, 3001), Some(vec![0.4, 0.0]));
        assert_eq!(track.news(3900, 4300), Some(vec![0.0, 0.8, 0.0]));
        assert_eq!(track.news(9600, 9700), None);
    }

    #[test]
    fn enemies_of_the_same_kind_have_a_number() {
        let names = ["Slime", "Hilichurl", "Slime"].map(String::from);
        assert_eq!(numbered(names.into()), ["Slime 1", "Hilichurl", "Slime 2"]);
    }
}
