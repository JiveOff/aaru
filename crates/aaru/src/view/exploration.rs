//! Exploration page: one card per region, with its areas.

use aaru_core::account::exploration::{AREAS, Area};

use super::*;

const CARD_WIDTH: f32 = 330.;

struct Region<'a> {
    name: &'a str,
    areas: Vec<(&'a str, Progress)>,
}

/// Of one area. `ratio` stops at 1 like in the game, unless the player wants the rest.
#[derive(Clone, Copy)]
struct Progress {
    ratio: f64,
    /// Highest known, only when the rest is shown.
    max: Option<f64>,
    /// Nothing known is left.
    done: bool,
}

impl Progress {
    fn new(area: &Area, points: u64, beyond: bool) -> Self {
        if !beyond {
            let ratio = area.ratio(points);
            let done = ratio >= 1.;
            return Self {
                ratio,
                max: None,
                done,
            };
        }
        let ratio = area.true_ratio(points);
        let max = area.max();
        Self {
            ratio,
            max,
            done: max.is_some_and(|max| ratio >= max),
        }
    }

    /// Of several areas. Without the highest of one of them, that of all is not known either.
    fn together(areas: &[Self]) -> Self {
        let highest = areas.iter().map(|p| p.max.filter(|max| p.ratio <= *max));
        let highest: Option<Vec<f64>> = highest.collect();
        Self {
            ratio: mean(areas.iter().map(|p| p.ratio)),
            max: highest.map(|all| mean(all.into_iter())),
            done: areas.iter().all(|p| p.done),
        }
    }

    /// Length of its bar, from 0 to 1.
    fn filled(self) -> f64 {
        (self.ratio / self.max.unwrap_or(1.)).min(1.)
    }
}

/// Of one or several areas, ready to show.
pub(super) struct Explored {
    pub figure: SharedString,
    /// The figure also gives the highest known.
    pub with_max: bool,
    /// Length of its bar, from 0 to 1.
    pub filled: f32,
    pub done: bool,
}

impl Explored {
    pub(super) fn color(&self) -> Hsla {
        color(self.done)
    }
}

fn mean(values: impl ExactSizeIterator<Item = f64>) -> f64 {
    let count = values.len().max(1);
    values.sum::<f64>() / count as f64
}

fn ratio(model: &Model, area: &Area) -> f64 {
    model.account.explored(area.id).unwrap_or_default()
}

/// Average over all areas, from 0 to 1.
pub(super) fn explored(model: &Model) -> Option<f64> {
    if model.account.exploration.is_empty() {
        return None;
    }
    Some(mean(AREAS.iter().map(|a| ratio(model, a))))
}

impl Stats {
    pub(super) fn exploration(
        &self,
        model: &Model,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let text = self.text();
        if model.account.exploration.is_empty() {
            return self.nothing_yet(IconName::Compass, text.exploration.empty);
        }
        let beyond = self.settings.true_exploration;
        let progress = |area: &Area| Progress::new(area, model.account.points(area.id), beyond);
        let mut regions: Vec<Region> = Vec::new();
        for area in AREAS.iter() {
            let Some(zone) = self.zones.zone(area.id) else {
                continue;
            };
            let line = (zone.name.as_str(), progress(area));
            match regions.iter_mut().find(|r| r.name == zone.region) {
                Some(region) => region.areas.push(line),
                None => regions.push(Region {
                    name: &zone.region,
                    areas: vec![line],
                }),
            }
        }
        let all: Vec<Progress> = AREAS.iter().map(progress).collect();
        let average = mean(all.iter().map(|p| p.ratio));
        let done = all.iter().filter(|p| p.done).count();
        // Those whose highest is unknown can neither be done nor fill the bar.
        let counted: Vec<f64> = all
            .iter()
            .filter(|p| !beyond || p.max.is_some())
            .map(|p| p.filled())
            .collect();
        let summary = format!(
            "{done} {} {} {}",
            text.of,
            counted.len(),
            if beyond {
                text.exploration.areas_at_max
            } else {
                text.exploration.areas_done
            }
        );
        let filled = mean(counted.into_iter());

        // Each card goes into the shortest column.
        let width = f32::from(inner_size(window).width) - 232. - 48.;
        let count = ((width / CARD_WIDTH) as usize).clamp(1, 4);
        let mut columns: Vec<(usize, Vec<AnyElement>)> = (0..count).map(|_| (0, vec![])).collect();
        for region in &regions {
            if let Some((height, cards)) = columns.iter_mut().min_by_key(|(height, _)| *height) {
                *height += region.areas.len() + 3;
                cards.push(self.region(region).into_any_element());
            }
        }
        v_flex()
            .size_full()
            .child(
                page_header(text.menu.exploration.into())
                    .child(div().flex_1())
                    .child(
                        h_flex()
                            .gap_2()
                            .child(small_text(text.exploration.beyond.into()))
                            .child(self.beyond_switch(cx).alone(text.exploration.beyond)),
                    ),
            )
            .child(
                div().flex_1().min_h_0().child(
                    v_flex()
                        .size_full()
                        .p_6()
                        .gap_5()
                        .child(
                            v_flex()
                                .flex_shrink_0()
                                .gap(px(9.))
                                .child(h_flex().child(bar(filled as f32, color(filled >= 1.))))
                                .child(
                                    h_flex()
                                        .items_baseline()
                                        .gap(px(8.))
                                        .child(big(self.average(average)))
                                        .child(div().text_color(theme::muted()).child(summary)),
                                )
                                .when(beyond, |this| {
                                    this.child(
                                        h_flex()
                                            .gap(px(6.))
                                            .child(small_text(
                                                text.exploration.beyond_detail.into(),
                                            ))
                                            .child(self.not_official("exploration-max")),
                                    )
                                }),
                        )
                        .child(h_flex().items_start().gap(px(12.)).children(
                            columns.into_iter().map(|(_, cards)| {
                                v_flex().flex_1().min_w_0().gap(px(12.)).children(cards)
                            }),
                        ))
                        .overflow_y_scrollbar(),
                ),
            )
            .into_any_element()
    }

    pub(super) fn beyond_switch(&self, cx: &mut Context<Self>) -> Toggle {
        Toggle::new("true-exploration")
            .checked(self.settings.true_exploration)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.settings.true_exploration = *on;
                this.save();
                cx.notify();
            }))
    }

    /// Beside a maximum: where it comes from, on hover.
    pub(super) fn not_official(&self, id: &'static str) -> impl IntoElement + use<> {
        let tip = self.text().exploration.max_known;
        let icon = Icon::new(IconName::Info).size(px(14.));
        div()
            .id(id)
            .flex_shrink_0()
            .text_color(theme::muted())
            .hover(|style| style.text_color(theme::text()))
            .child(icon)
            .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
    }

    /// A maximum that the player exceeds is not one: it is left out.
    fn beyond(&self, Progress { ratio, max, .. }: Progress) -> String {
        match max {
            Some(max) if ratio <= max => self.text().explored_of(ratio, max),
            _ => self.average(ratio),
        }
    }

    fn average(&self, ratio: f64) -> String {
        if self.settings.true_exploration {
            self.text().precise(ratio as f32)
        } else {
            self.text().explored(ratio)
        }
    }

    /// `None` when the game has said nothing yet.
    pub(super) fn explored_there(&self, model: &Model, areas: &[u64]) -> Option<Explored> {
        if model.account.exploration.is_empty() {
            return None;
        }
        let beyond = self.settings.true_exploration;
        let areas = AREAS.iter().filter(|area| areas.contains(&area.id));
        let progress = areas.map(|a| Progress::new(a, model.account.points(a.id), beyond));
        let progress: Vec<Progress> = progress.collect();
        if progress.is_empty() {
            return None;
        }
        let all = Progress::together(&progress);
        Some(Explored {
            figure: self.beyond(all).into(),
            with_max: all.max.is_some(),
            filled: mean(progress.iter().map(|p| p.filled())) as f32,
            done: all.done,
        })
    }

    /// The emblem of a region, or a compass for what has none.
    pub(super) fn region_icon(&self, region: Option<&str>, size: f32) -> AnyElement {
        let image = region.and_then(|name| self.zones.image(name));
        // The link ends with the name of the file.
        let file = image.and_then(|url| url.rsplit('/').next()?.strip_suffix(".png"));
        if let Some(file) = file {
            let emblem = picture(if size < 30. { "emblems" } else { "regions" }, file)
                .size(px(size))
                .flex_shrink_0();
            return emblem.into_any_element();
        }
        let compass = Icon::new(IconName::Compass).size(px(size * 0.6));
        h_flex()
            .size(px(size))
            .flex_shrink_0()
            .justify_center()
            .child(compass.text_color(theme::muted()))
            .into_any_element()
    }

    fn region(&self, region: &Region) -> impl IntoElement {
        let average = mean(region.areas.iter().map(|a| a.1.ratio));
        let done = region.areas.iter().all(|a| a.1.done);
        let beyond = self.settings.true_exploration;
        let lines = region.areas.iter().map(|(name, progress)| {
            let (figure, width) = if beyond {
                (self.beyond(*progress), 108.)
            } else {
                (self.text().explored(progress.ratio), 44.)
            };
            h_flex()
                .h(px(28.))
                .gap_3()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(theme::secondary())
                        .child(name.to_string()),
                )
                .child(
                    h_flex()
                        .w(px(64.))
                        .flex_shrink_0()
                        .child(bar(progress.filled() as f32, color(progress.done))),
                )
                .child(cell(width).child(small_text(figure)))
        });
        // A region with a single area of the same name needs no details.
        let alone = region.areas.len() == 1 && region.areas[0].0 == region.name;
        v_flex()
            .p_4()
            .gap_2()
            .rounded(px(10.))
            .border_1()
            .border_color(theme::border())
            .bg(theme::raised())
            .child(
                h_flex()
                    .gap_3()
                    .child(self.region_icon(Some(region.name), 34.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(15.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(region.name.to_owned()),
                    )
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if done { theme::green() } else { theme::text() })
                            .child(if alone {
                                self.beyond(region.areas[0].1)
                            } else {
                                self.average(average)
                            }),
                    ),
            )
            .when(!alone, |this| this.children(lines))
    }
}

fn color(done: bool) -> Hsla {
    if done {
        theme::green()
    } else {
        theme::accent()
    }
}

#[cfg(test)]
mod tests {
    // Not everything: `gpui_kit::test` would replace the usual `#[test]`.
    use super::{AREAS, Progress};

    #[test]
    fn shows_what_is_left_above_one_hundred_only_when_asked() {
        // Starfell Valley, whose highest known is 102.1%.
        let area = AREAS.iter().find(|a| a.id == 1).unwrap();
        let plain = Progress::new(area, 277, false);
        assert_eq!((plain.ratio, plain.max, plain.done), (1., None, true));
        let beyond = Progress::new(area, 277, true);
        assert_eq!((beyond.ratio, beyond.max), (1.014, Some(1.021)));
        assert!(!beyond.done && beyond.filled() < 1.);
        assert!(Progress::new(area, 279, true).done);
    }

    #[test]
    fn several_areas_have_a_highest_when_each_has_one() {
        let progress = |ratio, max| Progress {
            ratio,
            max,
            done: false,
        };
        let known = [progress(1., Some(1.1)), progress(1.1, Some(1.2))];
        let all = Progress::together(&known);
        assert!((all.ratio - 1.05).abs() < 1e-9 && (all.max.unwrap() - 1.15).abs() < 1e-9);
        // Unknown, or exceeded by the player.
        for other in [progress(1., None), progress(1.2, Some(1.1))] {
            assert_eq!(Progress::together(&[known[0], other]).max, None);
        }
    }

    #[test]
    fn an_area_without_a_known_highest_is_never_done() {
        // Dragonspine.
        let area = AREAS.iter().find(|a| a.id == 10).unwrap();
        let progress = Progress::new(area, area.total + 1, true);
        assert_eq!((progress.max, progress.done), (None, false));
        assert_eq!(progress.filled(), 1.);
    }
}
