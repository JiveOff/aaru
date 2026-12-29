//! Damage per second over a fight: the team's curve, and one per character on demand.

use aaru_core::combat::Tally;
use gpui_kit::component::chart::AreaChart;

use super::buffs::Axis;
use super::fight::choice;
use super::*;

pub(super) const HEIGHT: f32 = 160.;
/// Lines across the chart, at most.
const LEVELS: usize = 4;

/// A character, whatever the fight, and whether it is the player's own.
pub(super) type Player = (u64, bool);

pub(super) struct Curves {
    /// `None` without a hit.
    pub axis: Option<Axis>,
    team: Vec<f64>,
    characters: Vec<Curve>,
    /// Each character's, those without a curve too.
    colors: Vec<(u64, Hsla)>,
}

impl Curves {
    pub(super) fn color(&self, avatar: u64) -> Hsla {
        let known = self.colors.iter().find(|(a, _)| *a == avatar);
        known.map_or(theme::secondary(), |(_, color)| *color)
    }

    pub(super) fn place(&self, player: Player) -> Option<usize> {
        self.characters.iter().position(|c| c.player == player)
    }
}

struct Curve {
    player: Player,
    name: SharedString,
    color: Hsla,
    dps: Vec<f64>,
}

/// A curve once chosen.
pub(super) struct Drawn {
    pub name: SharedString,
    pub color: Hsla,
    /// Opacity below the curve.
    fill: f32,
    pub dps: Vec<f64>,
}

#[derive(Clone)]
struct Slice {
    label: SharedString,
    /// One value per curve drawn.
    dps: Vec<f64>,
}

/// Which of the team's curve and the characters' are drawn: never none.
fn shown(team_hidden: bool, chosen: &[Player], players: &[Player]) -> (bool, Vec<bool>) {
    let players: Vec<bool> = players.iter().map(|p| chosen.contains(p)).collect();
    (!team_hidden || !players.contains(&true), players)
}

/// Told apart by a lighter shade when an element comes back.
fn shade(color: Hsla, before: usize) -> Hsla {
    Hsla {
        l: color.l + (0.95 - color.l) * (before as f32 * 0.55).min(0.85),
        ..color
    }
}

impl Stats {
    pub(super) fn curves(&self, fight: &Fight, tally: Tally, model: &Model) -> Curves {
        // The whole fight, even when what the shields took is not counted.
        let (first, last) = fight.dealt().unwrap_or_default();
        let start = tally.start().filter(|_| tally.timed()).unwrap_or(first);
        // What was prepared shows too, without counting: the time starts at 0 on the first hit.
        let lead = start - fight.opening().unwrap_or(start);
        let axis = self.fight_view.axis(start, lead, (last - start).max(0));
        let Axis { step, points, .. } = axis;
        // Slices left out before the first one shown, or empty ones of the opening.
        let before = (axis.start - start) / step;
        let (skipped, empty) = (before.max(0) as usize, (-before).max(0) as usize);
        let per_second = |keep: &dyn Fn(Source) -> bool| {
            let mut slices = tally.timeline_where(start, step, keep);
            slices.splice(..0, std::iter::repeat_n(0.0, empty));
            slices.resize(skipped + points, 0.0);
            slices.drain(..skipped);
            for slice in &mut slices {
                *slice *= 1000.0 / step as f64;
            }
            slices
        };
        let team = per_second(&|_| true);
        // In the team's order, then other players' characters.
        let mut players: Vec<Player> = Vec::new();
        for share in tally.shares() {
            if let Source::Avatar { avatar, team, .. } = share.source
                && !players.contains(&(avatar, team))
            {
                players.push((avatar, team));
            }
        }
        let place = |avatar| fight.team.iter().position(|a| *a == avatar);
        players.sort_by_key(|(avatar, own)| (!own, place(*avatar).unwrap_or(usize::MAX)));
        let idle = fight.team.iter().chain(fight.own.values());
        let all = players.iter().map(|(avatar, _)| avatar).chain(idle);
        let mut plain: Vec<(u64, Hsla)> = Vec::new();
        let mut colors: Vec<(u64, Hsla)> = Vec::new();
        for avatar in all {
            if plain.iter().any(|(a, _)| a == avatar) {
                continue;
            }
            let element = buffs::affinity(fight, model, *avatar);
            let color = element.map_or(theme::secondary(), theme::element);
            let before = plain.iter().filter(|(_, c)| *c == color).count();
            plain.push((*avatar, color));
            colors.push((*avatar, shade(color, before)));
        }
        let color = |avatar| colors.iter().find(|(a, _)| *a == avatar);
        let characters = players.into_iter().map(|player| {
            let (avatar, own) = player;
            let dps = per_second(&|source| {
                matches!(source, Source::Avatar { avatar, team, .. } if (avatar, team) == player)
            });
            let name = self.source(Source::Avatar {
                entity: 0,
                avatar,
                team: own,
            });
            Curve {
                player,
                name: name.into(),
                color: color(avatar).map_or(theme::secondary(), |(_, c)| *c),
                dps,
            }
        });
        Curves {
            characters: characters.collect(),
            colors,
            axis: fight.dealt().map(|_| axis),
            team,
        }
    }

    pub(super) fn shown(&self, curves: &Curves) -> (bool, Vec<bool>) {
        let players: Vec<Player> = curves.characters.iter().map(|c| c.player).collect();
        shown(
            self.fight_view.team_curve_hidden,
            &self.fight_view.curves,
            &players,
        )
    }

    /// The curves, or each hit.
    fn chart_button(
        &self,
        label: &'static str,
        each_hit: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let active = self.fight_view.each_hit == each_hit;
        choice(("chart", usize::from(each_hit)), label, active).on_click(cx.listener(
            move |this, _, _, cx| {
                this.fight_view.each_hit = each_hit;
                cx.notify();
            },
        ))
    }

    /// The title, what to draw, and a box to tick per curve.
    pub(super) fn curves_header(
        &self,
        curves: &Curves,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let text = self.text();
        let (team, shown) = self.shown(curves);
        let alone = !shown.contains(&true);
        let zoom = curves.axis.and_then(|axis| self.zoom_state(axis, cx));
        let kinds = [(text.dps, false), (text.fight.hits, true)];
        let kinds = kinds.map(|(label, each_hit)| self.chart_button(label, each_hit, cx));
        let characters = curves.characters.iter().zip(shown);
        let characters = characters.enumerate().map(|(i, (curve, on))| {
            let player = curve.player;
            tick(i + 1, curve.name.clone(), on, curve.color)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if on {
                        this.fight_view.curves.retain(|p| *p != player);
                    } else {
                        this.fight_view.curves.push(player);
                    }
                    cx.notify();
                }))
                .child(portrait(player.0, 18.))
                .child(curve.name.clone())
        });
        h_flex()
            .px_2()
            .py_2()
            .gap_1()
            .flex_wrap()
            .child(
                small(text.fight.timeline)
                    .px_1()
                    .font_weight(FontWeight::MEDIUM),
            )
            .children(zoom)
            .children(kinds)
            .child(div().flex_1())
            .child(
                tick(0, text.team.into(), team, theme::accent())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        // Alone, it stays.
                        this.fight_view.team_curve_hidden = team && !alone;
                        cx.notify();
                    }))
                    .child(text.team),
            )
            .children(characters)
    }

    pub(super) fn drawn(&self, curves: Curves) -> Vec<Drawn> {
        let text = self.text();
        let (team, shown) = self.shown(&curves);
        let alone = !shown.contains(&true);
        let team = team.then(|| Drawn {
            name: if alone { text.dps } else { text.team }.into(),
            color: theme::accent(),
            fill: 0.15,
            dps: curves.team,
        });
        let characters = curves.characters.into_iter().zip(shown);
        let characters = characters.filter(|(_, on)| *on).map(|(curve, _)| Drawn {
            name: curve.name,
            color: curve.color,
            fill: 0.0,
            dps: curve.dps,
        });
        team.into_iter().chain(characters).collect()
    }
}

/// The curves alone: the time is written below, under who was on the field.
pub(super) fn chart(drawn: &[Drawn], points: usize, top: f64) -> impl IntoElement {
    let slices = (0..points).map(|i| Slice {
        label: i.to_string().into(),
        dps: drawn.iter().map(|curve| curve.dps[i]).collect(),
    });
    let chart = AreaChart::new(slices)
        .x(|s: &Slice| s.label.clone())
        .linear()
        .x_axis(false)
        .grid(false)
        .interactive(false)
        .y_domain(0.0, top)
        .y_padding(0., 0.)
        .id("dps");
    drawn.iter().enumerate().fold(chart, |chart, (i, curve)| {
        chart
            .y(move |s: &Slice| s.dps[i])
            .stroke(curve.color)
            .fill(curve.color.opacity(curve.fill))
    })
}

/// The top of the chart, and the round values worth a line across it.
pub(super) fn scale(highest: f64) -> (f64, Vec<f64>) {
    let top = highest.max(1.0) * 1.08;
    let unit = 10f64.powf((top / LEVELS as f64).log10().floor());
    let steps = [1.0, 2.0, 2.5, 5.0, 10.0].map(|step| step * unit);
    let step = steps.into_iter().find(|step| step * LEVELS as f64 >= top);
    let step = step.unwrap_or(10.0 * unit);
    let levels = (1..=LEVELS).map(|i| i as f64 * step);
    (top, levels.filter(|level| *level <= top).collect())
}

/// A box to tick, in the colour of its curve.
fn tick(id: usize, name: SharedString, on: bool, color: Hsla) -> Press {
    press(("curve", id), name)
        .role(Role::CheckBox)
        .selected(on)
        .px_2()
        .py(px(2.))
        .gap(px(6.))
        .rounded(px(5.))
        .text_size(px(12.))
        .text_color(if on { theme::text() } else { theme::muted() })
        .hover(|style| style.bg(theme::hover()))
        .child(
            h_flex()
                .size(px(12.))
                .justify_center()
                .rounded(px(3.))
                .border_1()
                .border_color(if on { color } else { theme::muted() })
                .when(on, |this| {
                    this.bg(color).child(
                        Icon::new(IconName::Check)
                            .size(px(10.))
                            .text_color(theme::background()),
                    )
                }),
        )
}

/// The point of the chart nearest to the mouse.
pub(super) fn nearest(x: f32, width: f32, points: usize) -> Option<usize> {
    let last = points.checked_sub(1).filter(|last| *last > 0)? as f32;
    Some((x / width * last).round().clamp(0.0, last) as usize)
}

#[cfg(test)]
mod tests {
    use super::{nearest, scale, shown};

    #[test]
    fn always_draws_a_curve() {
        let players = [(1, true), (2, true)];
        assert_eq!(shown(false, &[], &players), (true, vec![false, false]));
        assert_eq!(shown(true, &[], &players), (true, vec![false, false]));
        let chosen = [(2, true)];
        assert_eq!(shown(true, &chosen, &players), (false, vec![false, true]));
        // Chosen in another fight: absent from this one.
        assert!(shown(true, &[(3, true)], &players).0);
    }

    #[test]
    fn follows_the_points_of_the_chart() {
        assert_eq!(nearest(0.0, 100.0, 5), Some(0));
        assert_eq!(nearest(40.0, 100.0, 5), Some(2));
        assert_eq!(nearest(100.0, 100.0, 5), Some(4));
        assert_eq!(nearest(10.0, 100.0, 1), None);
    }

    #[test]
    fn writes_round_values_on_the_chart() {
        assert_eq!(scale(620_000.0).1, [200_000.0, 400_000.0, 600_000.0]);
        assert_eq!(scale(95.0).1, [50.0, 100.0]);
        assert_eq!(scale(0.0).0, 1.08);
    }
}
