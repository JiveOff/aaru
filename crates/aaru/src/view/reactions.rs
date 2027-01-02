//! When each character triggered a reaction, on the axis of the timeline.

use aaru_core::combat::Triggered;
use aaru_core::combat::reactions::Reaction;

use super::buffs::Axis;
use super::timeline::{GUTTER, MARGIN};
use super::*;

const HEIGHT: f32 = 22.;
const MARK: f32 = 3.;

/// What one character triggered.
pub(super) struct Lane<'a> {
    source: Source,
    triggered: Vec<&'a Triggered>,
}

pub(super) fn lanes(fight: &Fight) -> Vec<Lane<'_>> {
    let sources = fight.reaction_counts().into_iter();
    let lanes = sources.map(|(source, _)| Lane {
        source,
        triggered: fight
            .reactions
            .iter()
            .filter(|r| r.source == source)
            .collect(),
    });
    lanes.collect()
}

/// With how many times, in the order of the first ones.
fn counted<'a>(triggered: impl Iterator<Item = &'a Triggered>) -> Vec<(Reaction, usize)> {
    let mut counts: Vec<(Reaction, usize)> = Vec::new();
    for triggered in triggered {
        match counts.iter_mut().find(|(r, _)| *r == triggered.reaction) {
            Some((_, count)) => *count += 1,
            None => counts.push((triggered.reaction, 1)),
        }
    }
    counts
}

impl Stats {
    /// Nothing for a fight without any.
    pub(super) fn reactions(
        &self,
        lanes: &[Lane],
        axis: Axis,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        if lanes.is_empty() {
            return None;
        }
        let text = self.text();
        let open = self.settings.show_reactions;
        let fold = gauges::fold("fold-reactions", text.fight.triggered, open);
        let fold = fold.on_click(cx.listener(move |this, _, _, cx| {
            this.settings.show_reactions = !open;
            this.save();
            cx.notify();
        }));
        let all = lanes.iter().flat_map(|lane| lane.triggered.iter().copied());
        let legend = counted(all).into_iter().filter(|_| open);
        let legend = legend.map(|(reaction, _)| {
            h_flex()
                .gap(px(5.))
                .child(dot(theme::reaction(reaction)))
                .child(small_text(text.reaction(reaction)))
        });
        let header = h_flex()
            .px_2()
            .py_2()
            .gap_2()
            .justify_between()
            .border_t_1()
            .border_color(theme::border())
            .child(fold)
            .child(
                h_flex()
                    .px_1()
                    .gap_x_3()
                    .flex_wrap()
                    .justify_end()
                    .children(legend),
            );
        let lines = lanes.iter().filter(|_| open).enumerate();
        let lines = lines.map(|(i, lane)| self.lane(i, lane, axis));
        let lines = v_flex()
            .gap_2()
            .when(open, |this| this.pb_3())
            .children(lines);
        Some(v_flex().id("reactions").child(header).child(lines))
    }

    fn lane(&self, index: usize, lane: &Lane, axis: Axis) -> impl IntoElement + use<> {
        let hint = SharedString::from(self.source(lane.source));
        let seen = lane.triggered.iter().filter(|r| axis.shows(r.at, r.at));
        let marks = seen.map(|r| (axis.place(r.at), theme::reaction(r.reaction)));
        h_flex()
            .relative()
            .h(px(HEIGHT))
            .pl(px(GUTTER))
            .pr(px(MARGIN))
            .child(
                div()
                    .id(("reactions-of", index))
                    .absolute()
                    .left(px(16.))
                    .top(px(1.))
                    .tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx))
                    .child(face(lane.source, 20.)),
            )
            .child(div().relative().size_full().child(drawn(marks.collect())))
    }

    pub(super) fn reaction_news(
        &self,
        lanes: &[Lane],
        from: i64,
        to: i64,
    ) -> Option<impl IntoElement + use<>> {
        if !self.settings.show_reactions {
            return None;
        }
        let text = self.text();
        let lines = lanes.iter().flat_map(|lane| {
            let during = lane.triggered.iter().copied();
            let during = during.filter(|r| (from..to).contains(&r.at));
            let counts = counted(during).into_iter();
            counts.map(|(reaction, count)| (lane.source, reaction, count))
        });
        let lines = lines.map(|(source, reaction, count)| {
            h_flex()
                .gap_2()
                .child(face(source, 16.))
                .child(
                    div()
                        .flex_1()
                        .truncate()
                        .text_color(theme::reaction(reaction))
                        .child(text.reaction(reaction)),
                )
                .children((count > 1).then(|| format!("×{count}")))
        });
        let lines: Vec<_> = lines.collect();
        (!lines.is_empty()).then(|| {
            v_flex()
                .pt(px(6.))
                .mt(px(2.))
                .gap(px(5.))
                .border_t_1()
                .border_color(theme::border())
                .child(small_text(text.fight.triggered.into()))
                .children(lines)
        })
    }
}

fn face(source: Source, size: f32) -> AnyElement {
    match source {
        Source::Avatar { avatar, .. } => portrait(avatar, size).into_any_element(),
        _ => Icon::new(IconName::Sparkles)
            .size(px(size))
            .text_color(theme::muted())
            .into_any_element(),
    }
}

fn drawn(marks: Vec<(f32, Hsla)>) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let base = bounds.bottom() - px(1.);
            let line = Bounds::from_corners(point(bounds.left(), base), bounds.bottom_right());
            window.paint_quad(fill(line, theme::border()));
            for (place, color) in marks {
                let x = bounds.left() + bounds.size.width * place - px(MARK / 2.);
                let start = point(x, bounds.top() + px(3.));
                let mark = Bounds::from_corners(start, point(x + px(MARK), base));
                window.paint_quad(fill(mark, color));
            }
        },
    )
    .absolute()
    .inset_0()
}

#[cfg(test)]
mod tests {
    use super::{Reaction, Source, Triggered, counted};

    #[test]
    fn counts_the_same_reaction_together() {
        let triggered = |at, reaction| Triggered {
            at,
            source: Source::Unattributed,
            target: 1,
            reaction,
        };
        let seen = [
            triggered(1, Reaction::Swirl),
            triggered(2, Reaction::Frozen),
            triggered(3, Reaction::Swirl),
        ];
        let expected = [(Reaction::Swirl, 2), (Reaction::Frozen, 1)];
        assert_eq!(counted(seen.iter()), expected);
    }
}
