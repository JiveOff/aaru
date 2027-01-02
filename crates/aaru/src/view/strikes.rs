//! Each hit of a fight on the timeline, in the place of the curves.

use aaru_core::combat::origins::Origin;
use aaru_core::combat::{Hit, Move, Tally};

use super::buffs::{self, Axis, HitKey};
use super::curves::Curves;
use super::dialog::dialog_scroll;
use super::fight::Outcome;
use super::*;

/// Of a hit on the chart, and of one under the mouse.
const WIDTH: f32 = 2.;
const WIDER: f32 = 4.;
const WINDOW: f32 = 960.;
/// Described beside the mouse, at most.
const NAMED: usize = 3;
/// Hits closer than this part of the chart are one for the mouse: about 3 pixels.
const APART: i64 = 400;

pub(super) struct Strike<'a> {
    pub hit: &'a Hit,
    color: Hsla,
    faded: bool,
}

/// A window with one or several hits of the timeline, and the buffs of the one chosen.
pub(super) struct HitWindow {
    hits: Rc<[HitKey]>,
    focus: FocusHandle,
    scroll: ScrollHandle,
}

/// Whether a hit is drawn, and then whether it is faded. The boxes are those of the
/// curves: the team's is for every hit, and characters stand out once ticked.
fn drawn(team: bool, chosen: Option<bool>, any_chosen: bool) -> Option<bool> {
    let chosen = chosen.unwrap_or(false);
    (team || chosen).then_some(any_chosen && !chosen)
}

/// Cuts sorted times into groups, each at most `width` long.
fn groups(times: &[i64], width: i64) -> Vec<Range<usize>> {
    let mut groups: Vec<Range<usize>> = Vec::new();
    for (i, at) in times.iter().enumerate() {
        match groups.last_mut() {
            Some(group) if at - times[group.start] <= width => group.end = i + 1,
            _ => groups.push(i..i + 1),
        }
    }
    groups
}

/// What the mouse can point at: the hits that are not faded, those too close to be told
/// apart together, biggest first.
pub(super) fn targets<'a, 'b>(strikes: &'b [Strike<'a>], axis: Axis) -> Vec<Vec<&'b Strike<'a>>> {
    let bright: Vec<&Strike> = strikes.iter().filter(|s| !s.faded).collect();
    let times: Vec<i64> = bright.iter().map(|s| s.hit.at).collect();
    let groups = groups(&times, axis.step * axis.points as i64 / APART);
    let groups = groups.into_iter().map(|group| {
        let mut group = bright[group].to_vec();
        group.sort_by(|a, b| b.hit.damage.total_cmp(&a.hit.damage));
        group
    });
    groups.collect()
}

impl Stats {
    pub(super) fn strikes<'a>(
        &self,
        tally: Tally<'a>,
        axis: Axis,
        curves: &Curves,
    ) -> Vec<Strike<'a>> {
        let (team, chosen) = self.shown(curves);
        let any = chosen.contains(&true);
        let shown = axis.start..axis.start + axis.step * axis.points as i64;
        let strikes = tally.hits().filter(|hit| shown.contains(&hit.at));
        let strikes = strikes.filter(|hit| axis.shows(hit.at, hit.at));
        let strikes = strikes.filter_map(|hit| {
            let player = match hit.source {
                Source::Avatar { avatar, team, .. } => Some((avatar, team)),
                _ => None,
            };
            let chosen = player.and_then(|p| curves.place(p)).map(|i| chosen[i]);
            Some(Strike {
                hit,
                color: player.map_or(theme::secondary(), |(avatar, _)| curves.color(avatar)),
                faded: drawn(team, chosen, any)?,
            })
        });
        let mut strikes: Vec<Strike> = strikes.collect();
        strikes.sort_by_key(|s| s.hit.at);
        strikes
    }

    /// The hits under the mouse. Alone, one also has the buffs behind it.
    pub(super) fn strike_details(
        &self,
        fight: &Fight,
        group: &[&Strike],
    ) -> impl IntoElement + use<> {
        let text = self.text();
        let several = group.len() > 1;
        let total: f64 = group.iter().map(|s| f64::from(s.hit.damage)).sum();
        let total = several.then(|| {
            h_flex()
                .justify_between()
                .child(small_text(text.hits_at_once(group.len())))
                .child(small_text(text.number(total)))
        });
        let named = group.iter().take(NAMED);
        let named = named.map(|strike| self.strike(fight, strike));
        let others = group.len().saturating_sub(NAMED);
        let buffs = match group {
            [alone] => Some(self.strike_buffs(fight, alone.hit)),
            _ => None,
        };
        v_flex()
            .gap(px(6.))
            .children(total)
            .children(named)
            .children((others > 0).then(|| small_text(text.more_hits(others))))
            .children(buffs)
            .children(
                self.fight_view
                    .on_chart
                    .then(|| faint(text.fight.click_hit)),
            )
    }

    /// `hits`: biggest first. That one starts unfolded.
    pub(super) fn open_hits(
        &mut self,
        hits: Rc<[HitKey]>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focus = cx.focus_handle();
        // For Escape.
        focus.focus(window, cx);
        self.fight_view.open_hit = hits.first().copied();
        self.fight_view.hit_window = Some(HitWindow {
            hits,
            focus,
            scroll: ScrollHandle::new(),
        });
        cx.notify();
    }

    fn close_hits(&mut self, cx: &mut Context<Self>) {
        self.fight_view.hit_window = None;
        self.fight_view.open_hit = None;
        cx.notify();
    }

    /// The same lines as in the list of the page, which may be far below, or not have them:
    /// it stops after a while.
    pub(super) fn hit_window(
        &self,
        model: &Model,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let HitWindow {
            hits: keys,
            focus,
            scroll,
        } = self.fight_view.hit_window.as_ref()?;
        let fight = &*self.displayed(model)?.played();
        let dealt = fight.hits.iter().map(|hit| (hit, Outcome::Dealt));
        let absorbed = fight.absorbed.iter().map(|hit| (hit, Outcome::Absorbed));
        let hits = dealt.chain(absorbed);
        let mut hits: Vec<(&Hit, Outcome)> = hits
            .filter(|(hit, _)| keys.contains(&buffs::key(hit)))
            .collect();
        hits.sort_by(|(a, _), (b, _)| b.damage.total_cmp(&a.damage));
        let text = self.text();
        let title = match hits.len() {
            0 => return None,
            1 => text.fight.hit.to_owned(),
            count => text.hits_at_once(count),
        };
        let lines = hits.into_iter().enumerate().map(|(i, (hit, outcome))| {
            let line = self.hit_line(fight, hit, outcome, i, cx);
            let open = self.is_open(hit, outcome);
            let details = open.then(|| self.hit_details(fight, hit));
            v_flex().child(line).children(details)
        });
        let lines = v_flex().children(lines.collect::<Vec<_>>());
        let panel = self
            .dialog_panel(WINDOW, title, Self::close_hits, cx)
            .child(dialog_scroll("hit-lines", 440., scroll, lines));
        Some(self.dialog(
            "hit-window",
            focus,
            Self::close_hits,
            |_, _, _| (),
            panel,
            cx,
        ))
    }

    fn strike(&self, fight: &Fight, strike: &Strike) -> impl IntoElement + use<> {
        let text = self.text();
        let hit = strike.hit;
        let avatar = match hit.source {
            Source::Avatar { avatar, .. } => Some(avatar),
            _ => None,
        };
        let own = avatar.map(|_| match attack(fight, hit) {
            Some(step) => format!("{} {step}", text.origin(hit.origin)),
            None => text.origin(hit.origin).to_owned(),
        });
        let reaction = fight.reaction_behind(hit);
        let action = reaction.map(|r| text.reaction(r)).or(own);
        let on_shield = fight.absorbed.iter().any(|h| std::ptr::eq(h, hit));
        let facts = [
            Some(text.element(hit.element).to_owned()),
            action,
            hit.direct().map(|reaction| text.reaction(reaction)),
            hit.boost.map(|reaction| text.reaction(reaction)),
            on_shield.then(|| text.fight.on_shield.to_owned()),
            // Only worth a word when there is a choice.
            (fight.enemies.len() > 1)
                .then(|| format!("→ {}", self.fighter(fight.enemies.get(&hit.target)))),
        ];
        let facts: Vec<String> = facts.into_iter().flatten().collect();
        let crit = hit.crit.then(|| {
            div()
                .flex_shrink_0()
                .text_color(theme::yellow())
                .child(text.fight.crit)
        });
        v_flex()
            .gap(px(2.))
            .child(
                h_flex()
                    .gap_2()
                    .child(dot(strike.color))
                    .children(avatar.map(|avatar| portrait(avatar, 18.)))
                    .child(div().flex_1().truncate().child(self.source(hit.source)))
                    .children(crit)
                    .child(
                        div()
                            .text_size(px(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(text.number(f64::from(hit.damage))),
                    ),
            )
            .child(
                h_flex()
                    .gap(px(6.))
                    .pl(px(16.))
                    .child(element_icon(hit.element, 14.))
                    .child(small_text(facts.join(" · ")).flex_1().min_w_0()),
            )
    }

    /// Added up, on the character then on the enemy.
    fn strike_buffs(&self, fight: &Fight, hit: &Hit) -> impl IntoElement + use<> {
        let text = self.text();
        let target = self.fighter(fight.enemies.get(&hit.target));
        let names = [self.source(hit.source), target];
        let sides = fight.hit_buffs(hit).into_iter().zip(names);
        let sides = sides.filter(|(lines, _)| !lines.is_empty());
        v_flex().gap(px(4.)).children(sides.map(|(lines, name)| {
            let total = aaru_core::combat::buffs::sum(lines.iter().flat_map(|line| &line.stats));
            v_flex()
                .child(small_text(text.buffs_on(&name)))
                .child(buffs::effects(&text.buff_total(&total)))
        }))
    }
}

/// "N3", when an attack of the string came out with this very hit.
fn attack(fight: &Fight, hit: &Hit) -> Option<String> {
    let Source::Avatar { avatar, .. } = hit.source else {
        return None;
    };
    if hit.origin != Origin::Attack || hit.indirect {
        return None;
    }
    let mut casts = fight.casts.iter();
    casts.find_map(|cast| match cast.kind {
        _ if (cast.at, cast.avatar) != (hit.at, avatar) => None,
        Move::Normal(step) => Some(format!("N{step}")),
        Move::Charged => Some("C".into()),
        Move::Plunge => Some("P".into()),
        _ => None,
    })
}

/// A line per hit, as high as its damage. The small ones stay in sight in front of the
/// others, and those under the mouse stand out.
pub(super) fn chart(
    strikes: &[Strike],
    under: Option<&[&Strike]>,
    axis: Axis,
    top: f64,
) -> impl IntoElement + use<> {
    let is_under = |strike: &Strike| {
        under.is_some_and(|group| group.iter().any(|s| std::ptr::eq(s.hit, strike.hit)))
    };
    let mut order: Vec<(bool, &Strike)> = strikes.iter().map(|s| (is_under(s), s)).collect();
    order.sort_by(|(a_under, a), (b_under, b)| {
        // Drawn from the back to the front.
        let rank = |under: bool, strike: &Strike| (under, !strike.faded);
        rank(*a_under, a)
            .cmp(&rank(*b_under, b))
            .then(b.hit.damage.total_cmp(&a.hit.damage))
    });
    let bars = order.into_iter().map(|(is_under, strike)| {
        let opacity = match (is_under, strike.faded) {
            (true, _) => 1.,
            (_, true) => 0.2,
            // Something else is under the mouse.
            _ if under.is_some() => 0.5,
            _ => 1.,
        };
        let width = if is_under { WIDER } else { WIDTH };
        let height = (f64::from(strike.hit.damage) / top) as f32;
        let color = strike.color.opacity(opacity);
        (axis.place(strike.hit.at), width, height, color)
    });
    let bars: Vec<(f32, f32, f32, Hsla)> = bars.collect();
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            for (place, width, height, color) in bars {
                let x = bounds.left() + bounds.size.width * place - px(width / 2.);
                let height = (bounds.size.height * height).max(px(1.));
                let start = point(x, bounds.bottom() - height);
                let end = point(x + px(width), bounds.bottom());
                window.paint_quad(fill(Bounds::from_corners(start, end), color));
            }
        },
    )
    .absolute()
    .inset_0()
}

#[cfg(test)]
mod tests {
    use super::{drawn, groups};

    #[test]
    fn a_chosen_character_stands_out() {
        // Nobody chosen: every hit, those of nobody too.
        assert_eq!(drawn(true, Some(false), false), Some(false));
        assert_eq!(drawn(true, None, false), Some(false));
        // The others stay behind, unless the team is left out.
        assert_eq!(drawn(true, Some(true), true), Some(false));
        assert_eq!(drawn(true, Some(false), true), Some(true));
        assert_eq!(drawn(false, Some(false), true), None);
        assert_eq!(drawn(false, None, true), None);
    }

    #[test]
    fn points_at_close_hits_together() {
        assert!(groups(&[], 40).is_empty());
        // Never longer than the width, however close the next one is.
        let times = [0, 100, 130, 141, 150, 300];
        assert_eq!(groups(&times, 40), [0..1, 1..3, 3..5, 5..6]);
    }
}
