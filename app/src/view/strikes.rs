//! Each hit of a fight on the timeline, in the place of the curves.

use aaru_core::combat::Tally;

use super::buffs::Axis;
use super::curves::Curves;
use super::*;

/// Of a hit on the chart.
const WIDTH: f32 = 2.;
/// Named beside the mouse, at most.
const NAMED: usize = 6;

pub(super) struct Strike {
    pub at: i64,
    pub damage: f64,
    crit: bool,
    source: Source,
    color: Hsla,
    /// Someone else's, while a character is chosen.
    faded: bool,
}

/// Whether a hit is drawn, and then whether it is faded. The boxes are those of the
/// curves: the team's is for every hit, and characters stand out once ticked.
fn drawn(team: bool, chosen: Option<bool>, any_chosen: bool) -> Option<bool> {
    let chosen = chosen.unwrap_or(false);
    (team || chosen).then_some(any_chosen && !chosen)
}

impl Stats {
    /// During the part of the fight shown, biggest first.
    pub(super) fn strikes(&self, tally: Tally, axis: Axis, curves: &Curves) -> Vec<Strike> {
        let (team, chosen) = self.shown(curves);
        let any = chosen.contains(&true);
        let shown = axis.start..axis.start + axis.step * axis.points as i64;
        let strikes = tally.hits().filter(|hit| shown.contains(&hit.at));
        let strikes = strikes.filter_map(|hit| {
            let player = match hit.source {
                Source::Avatar { avatar, team, .. } => Some((avatar, team)),
                _ => None,
            };
            let chosen = player.and_then(|p| curves.place(p)).map(|i| chosen[i]);
            Some(Strike {
                at: hit.at,
                damage: f64::from(hit.damage),
                crit: hit.crit,
                source: hit.source,
                color: player.map_or(theme::secondary(), |(avatar, _)| curves.color(avatar)),
                faded: drawn(team, chosen, any)?,
            })
        });
        let mut strikes: Vec<Strike> = strikes.collect();
        strikes.sort_by(|a, b| b.damage.total_cmp(&a.damage));
        strikes
    }

    /// The hits between two times: the biggest ones, then how many others.
    pub(super) fn strikes_during(
        &self,
        strikes: &[Strike],
        during: Range<i64>,
    ) -> impl IntoElement + use<> {
        let text = self.text();
        let during = strikes
            .iter()
            .filter(|s| during.contains(&s.at) && !s.faded);
        let count = during.clone().count();
        let named = during.take(NAMED).map(|strike| {
            h_flex()
                .gap_2()
                .child(dot(strike.color))
                .child(div().flex_1().child(self.source(strike.source)))
                .children(strike.crit.then(|| small_text(text.fight.crit.to_owned())))
                .child(text.number(strike.damage))
        });
        v_flex()
            .gap(px(5.))
            .children(named)
            .children((count > NAMED).then(|| small_text(text.more_hits(count - NAMED))))
    }
}

/// A line per hit, as high as its damage. They come biggest first, so that the small ones
/// stay in sight in front of the others.
pub(super) fn chart(strikes: &[Strike], axis: Axis, top: f64) -> impl IntoElement + use<> {
    // Faded ones behind.
    let (faded, bright): (Vec<&Strike>, Vec<_>) = strikes
        .iter()
        .filter(|s| axis.shows(s.at, s.at))
        .partition(|s| s.faded);
    let bars = faded.into_iter().chain(bright).map(|strike| {
        let color = strike.color.opacity(if strike.faded { 0.2 } else { 1. });
        (axis.place(strike.at), (strike.damage / top) as f32, color)
    });
    let bars: Vec<(f32, f32, Hsla)> = bars.collect();
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            for (place, height, color) in bars {
                let x = bounds.left() + bounds.size.width * place - px(WIDTH / 2.);
                let height = (bounds.size.height * height).max(px(1.));
                let start = point(x, bounds.bottom() - height);
                let end = point(x + px(WIDTH), bounds.bottom());
                window.paint_quad(fill(Bounds::from_corners(start, end), color));
            }
        },
    )
    .absolute()
    .inset_0()
}

#[cfg(test)]
mod tests {
    use super::drawn;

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
}
