//! Page Exploration : une carte par région, avec ses zones.

use aaru_core::exploration::{AREAS, Area};

use super::*;

const CARD_WIDTH: f32 = 330.;

struct Region<'a> {
    name: &'a str,
    /// Nom et avancement, de 0 à 1.
    areas: Vec<(&'a str, f64)>,
}

fn ratio(model: &Model, area: &Area) -> f64 {
    let points = model.account.exploration.get(&area.id);
    area.ratio(points.copied().unwrap_or_default())
}

/// Moyenne de toutes les zones, de 0 à 1.
pub(super) fn explored(model: &Model) -> Option<f64> {
    if model.account.exploration.is_empty() {
        return None;
    }
    let total: f64 = AREAS.iter().map(|a| ratio(model, a)).sum();
    Some(total / AREAS.len().max(1) as f64)
}

impl Stats {
    pub(super) fn exploration(&self, model: &Model, window: &Window) -> AnyElement {
        let text = self.text();
        let Some(all) = explored(model) else {
            return self.nothing_yet(IconName::Compass, text.exploration_empty);
        };
        let mut regions: Vec<Region> = Vec::new();
        for area in AREAS.iter() {
            let Some(zone) = self.zones.zone(area.id) else {
                continue;
            };
            let line = (zone.nom.as_str(), ratio(model, area));
            match regions.iter_mut().find(|r| r.name == zone.region) {
                Some(region) => region.areas.push(line),
                None => regions.push(Region {
                    name: &zone.region,
                    areas: vec![line],
                }),
            }
        }
        let done = AREAS.iter().filter(|a| ratio(model, a) >= 1.0).count();

        // Chaque carte va dans la colonne la plus courte.
        let width = f32::from(window.viewport_size().width) - 232. - 48.;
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
            .child(page_header(text.exploration.into()))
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
                                .child(h_flex().child(bar(all as f32, color(all))))
                                .child(
                                    h_flex()
                                        .items_baseline()
                                        .gap(px(8.))
                                        .child(big(self.explored_text(all)))
                                        .child(div().text_color(theme::muted()).child(format!(
                                            "{done} {} {} {}",
                                            text.of,
                                            AREAS.len(),
                                            text.areas_done
                                        ))),
                                ),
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

    /// 99,9 % ne doit pas se lire 100 %.
    pub(super) fn explored_text(&self, ratio: f64) -> String {
        self.text().percent((ratio * 100.).floor() / 100.)
    }

    fn region(&self, region: &Region) -> impl IntoElement {
        let mean = region.areas.iter().map(|a| a.1).sum::<f64>() / region.areas.len() as f64;
        let image = self.zones.image(region.name);
        let file = image.and_then(|url| url.rsplit('/').next()?.strip_suffix(".png"));
        let lines = region.areas.iter().map(|(name, ratio)| {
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
                        .child(bar(*ratio as f32, color(*ratio))),
                )
                .child(cell(44.).child(small_text(self.explored_text(*ratio))))
        });
        // Une région d'une seule zone du même nom n'a pas besoin de détail.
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
                    .child(match file {
                        Some(file) => picture("regions", file)
                            .size(px(34.))
                            .flex_shrink_0()
                            .into_any_element(),
                        None => h_flex()
                            .size(px(34.))
                            .flex_shrink_0()
                            .justify_center()
                            .child(
                                Icon::new(IconName::Compass)
                                    .size(px(20.))
                                    .text_color(theme::muted()),
                            )
                            .into_any_element(),
                    })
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
                            .text_color(if mean >= 1. {
                                theme::green()
                            } else {
                                theme::text()
                            })
                            .child(self.explored_text(mean)),
                    ),
            )
            .when(!alone, |this| this.children(lines))
    }
}

fn color(ratio: f64) -> Hsla {
    if ratio >= 1. {
        theme::green()
    } else {
        theme::accent()
    }
}
