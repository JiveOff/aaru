//! The list of what can be gathered.

use std::collections::BTreeMap;

use aaru_core::map::guide::Source;
use aaru_core::map::{Label, routes as core};
use moves::unfold;

use super::{GROUPS, ROW, label_picture, note, two_lines};
use crate::view::map::*;

impl Stats {
    pub(in crate::view::map) fn material_rows(
        &self,
        model: &Model,
        query: &str,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let text = self.text();
        if !self.settings.images {
            return vec![note(text.routes.no_images)];
        }
        let view = &self.map_view;
        if !query.is_empty() {
            let found = view.materials();
            let found = found.filter(|(_, label)| label.name.to_lowercase().contains(query));
            let rows: Vec<_> = found
                .map(|(_, label)| self.material_row(model, label, None, cx))
                .collect();
            return if rows.is_empty() {
                vec![note(text.map.nothing_found)]
            } else {
                rows
            };
        }
        let mut rows = Vec::new();
        let guided = model.guide.as_ref().filter(|guide| guide.map == view.map);
        let guided = guided.and_then(|guide| {
            let mut all = view.materials();
            all.find(|(_, label)| guide.source == Source::Label(label.id))
        });
        if let Some((_, label)) = guided {
            rows.push(menu_heading(text.routes.under_way).into_any_element());
            rows.push(self.material_row(model, label, None, cx));
        }
        let favorites = &self.settings.map.favorite_labels;
        let favorites = view
            .materials()
            .filter(|(_, label)| favorites.contains(&label.id));
        let favorites: Vec<_> = favorites.collect();
        if !favorites.is_empty() {
            rows.push(menu_heading(text.routes.favorites).into_any_element());
        }
        for (_, label) in favorites {
            rows.push(self.row_of("favorite", model, label, None, cx));
        }
        let missing = missing(model, core::is_gathered);
        if !missing.is_empty() && view.official().is_some() {
            rows.push(menu_heading(text.routes.goals).into_any_element());
        }
        for (item, count) in missing {
            let mut all = view.materials();
            match all.find(|(_, label)| core::item_of(label.id) == Some(item)) {
                Some((_, label)) => rows.push(self.material_row(model, label, Some(count), cx)),
                None if view.official().is_some() => rows.push(self.absent_row(item, count)),
                None => {}
            }
        }
        let groups = view.official().map_or(&[][..], |official| &official.groups);
        for id in GROUPS {
            let Some(group) = groups.iter().find(|group| group.id == id) else {
                continue;
            };
            let light = view.light(Toggle::Materials(id));
            rows.push(self.fold_row(id, group.name.clone().into(), light, cx));
            if light.on > 0. || light.moves() {
                let labels = group.labels.iter().filter(|label| label.count > 0);
                let mut labels: Vec<_> = labels.collect();
                labels.sort_by_key(|label| view.is_locked(label.id));
                let full = labels.len() as f32 * ROW;
                let labels = labels.into_iter().enumerate();
                let lines = labels.map(|(i, label)| {
                    slide(light.line(i), self.material_row(model, label, None, cx))
                });
                let block = v_flex().flex_shrink_0().children(lines);
                rows.push(unfold(light, block, (full, view.room())));
            }
        }
        rows
    }

    fn fold_row(
        &self,
        id: u64,
        name: SharedString,
        light: Light,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let lead = site::chevron(light);
        menu_row(format!("route-group-{id}"), name.clone(), lead, false)
            .flex_shrink_0()
            .child(div().flex_1().min_w_0().truncate().child(name))
            .on_click(cx.listener(move |this, _, _, cx| this.switch(Toggle::Materials(id), cx)))
            .into_any_element()
    }

    pub(in crate::view::map) fn unfold_materials(&mut self, id: u64, cx: &mut Context<Self>) {
        let turned = &mut self.map_view.routes.turned;
        if !turned.remove(&id) {
            turned.insert(id);
        }
        cx.notify();
    }

    /// `missing`: how many a goal still needs.
    fn material_row(
        &self,
        model: &Model,
        label: &Label,
        missing: Option<u64>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let guide = model.guide.as_ref();
        let guided = guide.is_some_and(|guide| guide.source == Source::Label(label.id));
        let kind = match missing {
            _ if guided => "under-way",
            Some(_) => "goal",
            None => "material",
        };
        self.row_of(kind, model, label, missing, cx)
    }

    /// `kind`: which list it is in.
    fn row_of(
        &self,
        kind: &'static str,
        model: &Model,
        label: &Label,
        missing: Option<u64>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let text = self.text();
        let id = label.id;
        let guide = model.guide.as_ref();
        let guide = guide
            .filter(|guide| guide.map == self.map_view.map && guide.source == Source::Label(id));
        let source = Source::Label(id);
        let left = model.unfinished.of(&source, self.map_view.map.scene);
        let detail = match (guide, missing) {
            (Some(guide), _) => {
                let (done, all) = guide.progress();
                small_text(text.gathered(done, all))
            }
            (None, Some(count)) => {
                small_text(text.missing_items(count)).text_color(theme::accent())
            }
            (None, None) => small_text(match left {
                Some(left) => text.gathered(left.progress.0, left.progress.1),
                None => text.to_gather(label.count as usize),
            }),
        };
        press(format!("route-{kind}-{id}"), label.name.clone())
            .h(px(ROW))
            .flex_shrink_0()
            .px_2()
            .gap(px(10.))
            .rounded(px(6.))
            .hover(|style| style.bg(theme::hover()))
            .child(label_picture(label.image.as_deref(), 30.))
            .child(two_lines(label.name.clone(), detail))
            .children(self.map_view.is_locked(id).then(|| {
                let tip = text.routes.to_unlock;
                div()
                    .id(format!("route-{kind}-{id}-locked"))
                    .flex_shrink_0()
                    .child(menu_icon(IconName::Lock))
                    .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.map_view.routes.forget_failures();
                this.map_view.routes.choose(Source::Label(id));
                this.change_blocks();
                cx.notify();
            }))
            .into_any_element()
    }

    fn absent_row(&self, item: u64, count: u64) -> AnyElement {
        let text = self.text();
        let name = self.names.material(item).unwrap_or_default().to_owned();
        let detail = format!("{} · {}", text.missing_items(count), text.routes.not_here);
        h_flex()
            .h(px(ROW))
            .flex_shrink_0()
            .px_2()
            .gap(px(10.))
            .opacity(0.6)
            .child(picture("materials", item).size(px(30.)).flex_shrink_0())
            .child(two_lines(name, small_text(detail)))
            .into_any_element()
    }
}

pub(in crate::view::map) fn missing(
    model: &Model,
    wanted: impl Fn(u64) -> bool,
) -> Vec<(u64, u64)> {
    let mut all: BTreeMap<u64, u64> = BTreeMap::new();
    for (_, plan) in model.plans() {
        for need in plan.missing().filter(|need| wanted(need.item)) {
            *all.entry(need.item).or_default() += need.missing();
        }
    }
    let mut all: Vec<_> = all.into_iter().collect();
    all.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    all
}
