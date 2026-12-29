//! Damage per second over a fight: the team's curve, and one per character on demand.

use aaru_core::combat::Tally;
use gpui_kit::component::chart::AreaChart;

use super::buffs::Axis;
use super::*;

/// Beyond this, the chart switches to longer slices.
const MAX_SLICES: i64 = 60;
const HEIGHT: f32 = 150.;
/// What the chart leaves for its curves, above the labels of its axis.
const PLOT: f32 = HEIGHT - 18.;

/// A character, whatever the fight, and whether it is the player's own.
pub(super) type Player = (u64, bool);

pub(super) struct Curves {
    /// `None` without a hit.
    pub axis: Option<Axis>,
    team: Vec<f64>,
    characters: Vec<Curve>,
}

struct Curve {
    player: Player,
    name: SharedString,
    color: Hsla,
    dps: Vec<f64>,
}

/// A curve once chosen.
pub(super) struct Drawn {
    name: SharedString,
    color: Hsla,
    /// Opacity below the curve.
    fill: f32,
    dps: Vec<f64>,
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
        let step = (tally.seconds() as i64 / MAX_SLICES + 1) * 1000;
        let per_second = |mut slices: Vec<f64>| {
            for slice in &mut slices {
                *slice *= 1000.0 / step as f64;
            }
            // A single point draws nothing.
            if slices.len() == 1 {
                slices.push(0.0);
            }
            slices
        };
        let team = per_second(tally.timeline(step));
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
        let mut colors: Vec<Hsla> = Vec::new();
        let characters = players.into_iter().map(|player| {
            let (avatar, own) = player;
            let element = buffs::affinity(fight, model, avatar);
            let color = element.map_or(theme::secondary(), theme::element);
            let before = colors.iter().filter(|c| **c == color).count();
            colors.push(color);
            let dealt = tally.timeline_where(step, |source| {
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
                color: shade(color, before),
                dps: per_second(dealt),
            }
        });
        Curves {
            characters: characters.collect(),
            axis: tally.start().map(|start| Axis {
                start,
                step,
                points: team.len(),
            }),
            team,
        }
    }

    fn shown(&self, curves: &Curves) -> (bool, Vec<bool>) {
        let players: Vec<Player> = curves.characters.iter().map(|c| c.player).collect();
        shown(
            self.fight_view.team_curve_hidden,
            &self.fight_view.curves,
            &players,
        )
    }

    /// The title, and a box to tick per curve.
    pub(super) fn curves_header(
        &self,
        curves: &Curves,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let text = self.text();
        let (team, shown) = self.shown(curves);
        let alone = !shown.contains(&true);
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
                small(text.fight.damage_per_second)
                    .px_1()
                    .font_weight(FontWeight::MEDIUM),
            )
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

pub(super) fn chart(drawn: &[Drawn], axis: Option<Axis>, text: &'static Text) -> Div {
    let (step, points) = axis.map_or((1000, 0), |axis| (axis.step, axis.points));
    let slices = (0..points).map(|i| Slice {
        label: seconds(i, step).into(),
        dps: drawn.iter().map(|curve| curve.dps[i]).collect(),
    });
    let chart = AreaChart::new(slices)
        .x(|s: &Slice| s.label.clone())
        .linear()
        .tick_margin((points / 8).max(1))
        .tooltip_value(|_, _, dps| text.number(dps).into())
        .id("dps");
    let chart = drawn.iter().enumerate().fold(chart, |chart, (i, curve)| {
        chart
            .y(move |s: &Slice| s.dps[i])
            .stroke(curve.color)
            .fill(curve.color.opacity(curve.fill))
            .name(curve.name.clone())
    });
    div().h(px(HEIGHT)).child(chart)
}

/// When a slice starts.
fn seconds(slice: usize, step: i64) -> String {
    format!("{} s", slice as i64 * step / 1000)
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

/// The point of the chart nearest to the mouse, and its place across the width.
fn nearest(x: f32, width: f32, points: usize) -> Option<(usize, f32)> {
    let last = points.checked_sub(1).filter(|last| *last > 0)? as f32;
    let index = (x / width * last).round().clamp(0.0, last);
    Some((index as usize, index / last * width))
}

/// A dashed line at the time under the mouse, across the chart and the buffs. Drawn in
/// two parts: under the curves, for the chart's tooltip to stay above it, then over the
/// buffs. From there, the DPS is written at the top.
pub(super) fn time_line(
    axis: Axis,
    over: Option<Vec<Drawn>>,
    text: &'static Text,
) -> impl IntoElement {
    let under = move |mouse: Point<Pixels>, bounds: Bounds<Pixels>, visible: Bounds<Pixels>| {
        if !visible.contains(&mouse) {
            return None;
        }
        let x = (mouse.x - bounds.left()).as_f32();
        let (index, x) = nearest(x, bounds.size.width.as_f32(), axis.points)?;
        Some((index, x, (mouse.y - bounds.top()).as_f32() <= PLOT))
    };
    canvas(
        |_, _, _| (),
        move |bounds, (), window, cx| {
            let visible = bounds.intersect(&window.content_mask().bounds);
            let shown = under(window.mouse_position(), bounds, visible);
            let view = window.current_view();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                let now = under(event.position, bounds, visible);
                if phase == DispatchPhase::Bubble && now != shown {
                    cx.notify(view);
                }
            });
            let Some((index, x, in_chart)) = shown else {
                return;
            };
            let x = bounds.left() + px(x);
            let plot = bounds.top() + px(PLOT);
            let Some(drawn) = &over else {
                return dashes(x, bounds.top(), plot, window);
            };
            dashes(x, plot, bounds.bottom(), window);
            if !in_chart {
                let mut parts = vec![(seconds(index, axis.step), theme::muted())];
                parts.extend(drawn.iter().map(|c| (text.number(c.dps[index]), c.color)));
                label(parts, x, bounds, window, cx);
            }
        },
    )
    .absolute()
    .inset_0()
}

/// By hand: a dashed border on a single side does not show.
fn dashes(x: Pixels, top: Pixels, bottom: Pixels, window: &mut Window) {
    let mut y = top;
    while y < bottom {
        let end = (y + px(4.)).min(bottom);
        let dash = Bounds::from_corners(point(x, y), point(x + px(1.), end));
        window.paint_quad(fill(dash, theme::muted()));
        y += px(7.);
    }
}

/// Beside the line, on the side that has room.
fn label(
    parts: Vec<(String, Hsla)>,
    x: Pixels,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let font = window.text_style().font();
    let mut line = String::new();
    let mut runs = Vec::new();
    for (part, color) in parts {
        let start = line.len();
        if start > 0 {
            line.push_str("   ");
        }
        line.push_str(&part);
        runs.push(TextRun {
            len: line.len() - start,
            font: font.clone(),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        });
    }
    let line = window
        .text_system()
        .shape_line(line.into(), px(12.), &runs, None);
    let size = size(line.width() + px(12.), px(22.));
    let right = x + px(8.);
    let left = if right + size.width <= bounds.right() {
        right
    } else {
        x - px(8.) - size.width
    };
    let place = Bounds::new(point(left, bounds.top() + px(4.)), size);
    window.paint_quad(quad(
        place,
        px(5.),
        theme::raised(),
        px(1.),
        theme::border(),
        BorderStyle::Solid,
    ));
    let origin = place.origin + point(px(6.), px(2.));
    // A label that cannot be drawn is not worth stopping for.
    let _ = line.paint(origin, px(18.), TextAlign::Left, None, window, cx);
}

#[cfg(test)]
mod tests {
    use super::{nearest, shown};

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
        assert_eq!(nearest(0.0, 100.0, 5), Some((0, 0.0)));
        assert_eq!(nearest(40.0, 100.0, 5), Some((2, 50.0)));
        assert_eq!(nearest(100.0, 100.0, 5), Some((4, 100.0)));
        assert_eq!(nearest(10.0, 100.0, 1), None);
    }
}
