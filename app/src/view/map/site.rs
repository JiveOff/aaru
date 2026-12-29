//! Everything else that the official map has, by group: off until the player turns it on.

use aaru_core::map::{Group, Label, Official, Place, Puzzle};

use super::*;

/// Squares side by side in the list.
const ACROSS: usize = 3;

enum Places {
    Asked,
    /// Asked again when a kind of the group is clicked, or when the page is opened.
    Failed,
    /// By kind.
    Found(HashMap<u64, Vec<Place>>),
}

#[derive(Default)]
pub(super) struct Site {
    /// Groups unfolded in the list.
    unfolded: HashSet<u64>,
    /// By scene and group.
    places: HashMap<(u64, u64), Places>,
    /// What players wrote about the points chosen so far, in this language. Empty until it
    /// is there.
    pub(super) notes: HashMap<u64, String>,
}

impl Site {
    pub(super) fn forget_failures(&mut self) {
        self.places
            .retain(|_, places| !matches!(places, Places::Failed));
    }
}

impl MapView {
    pub(super) fn official(&self) -> Option<&Official> {
        match self.spots.get(&self.map.scene) {
            Some(Spots::Found(official)) => Some(official),
            _ => None,
        }
    }

    fn groups(&self) -> &[Group] {
        self.official().map_or(&[], |official| &official.groups)
    }

    /// The kinds turned on that this map has, with their group.
    fn labels_on(&self) -> impl Iterator<Item = (u64, &Label)> {
        let groups = self.groups().iter();
        let labels = groups.flat_map(|group| group.labels.iter().map(|label| (group.id, label)));
        labels.filter(|(_, label)| self.filters.points.contains(&label.id))
    }

    fn found(&self, group: u64, label: u64) -> &[Place] {
        match self.site.places.get(&(self.map.scene, group)) {
            Some(Places::Found(places)) => places.get(&label).map_or(&[], Vec::as_slice),
            _ => &[],
        }
    }

    /// What the official map has beside a chest that is still to take.
    pub(super) fn beside(&self, chest: &Chest) -> Option<&Puzzle> {
        let left = chest.state != State::Opened;
        self.official().filter(|_| left)?.beside(self.map, chest)
    }

    /// The point of the site that tells the most about what is chosen.
    fn point(&self, model: &Model) -> Option<u64> {
        match self.chosen? {
            Chosen::Spot(id) | Chosen::Puzzle(id) | Chosen::Place(_, id) => Some(id),
            Chosen::Challenge(..) => None,
            Chosen::Chest(group, config) => {
                let mut chests = model.world.chests.iter();
                let chest = chests.find(|c| (c.group, c.config) == (group, config))?;
                let spot = || Some(self.official()?.spot(self.map, chest)?.id);
                self.beside(chest).map(|p| p.id).or_else(spot)
            }
        }
    }

    pub(super) fn note(&self, model: &Model) -> Option<String> {
        let note = self.site.notes.get(&self.point(model)?)?;
        (!note.is_empty()).then(|| note.clone())
    }

    pub(super) fn places(&self) -> impl Iterator<Item = Mark> {
        self.labels_on().flat_map(|(group, label)| {
            self.found(group, label.id).iter().map(|place| {
                let which = Chosen::Place(label.id, place.id);
                Mark {
                    at: place.at,
                    what: What::Place(label.id),
                    state: None,
                    which,
                    chosen: self.chosen == Some(which),
                }
            })
        })
    }
}

impl Stats {
    /// Asks what players wrote about the point chosen, once.
    pub(super) fn ask_note(&mut self, model: &Model, cx: &mut Context<Self>) {
        let map = self.map_view.map;
        let lang = self.settings.language;
        let point = self.map_view.point(model).filter(|_| self.settings.images);
        let Some(id) = point.filter(|id| !self.map_view.site.notes.contains_key(id)) else {
            return;
        };
        self.map_view.site.notes.insert(id, String::new());
        cx.spawn(async move |this, cx| {
            let asked = cx
                .background_executor()
                .spawn(async move { map.ask_note(id, lang) });
            let found = asked.await;
            let _ = this.update(cx, |this, cx| match found {
                Ok(note) if this.settings.language == lang => {
                    this.map_view.site.notes.insert(id, note);
                    cx.notify();
                }
                Ok(_) => {}
                Err(e) => eprintln!("no note for the map: {e:#}"),
            });
        })
        .detach();
    }

    /// Asks for the points of the kinds turned on, a group at a time, once for each world.
    pub(super) fn ask_places(&mut self, cx: &mut Context<Self>) {
        if !self.settings.images {
            return;
        }
        let map = self.map_view.map;
        let on = self.map_view.labels_on().map(|(group, _)| group);
        let missing = on.filter(|id| !self.map_view.site.places.contains_key(&(map.scene, *id)));
        for id in missing.collect::<HashSet<_>>() {
            let key = (map.scene, id);
            self.map_view.site.places.insert(key, Places::Asked);
            cx.spawn(async move |this, cx| {
                let asked = cx
                    .background_executor()
                    .spawn(async move { map.ask_places(id) });
                let found = asked.await;
                let _ = this.update(cx, |this, cx| {
                    let site = &mut this.map_view.site;
                    match found {
                        Ok(places) => {
                            site.places.insert(key, Places::Found(places));
                        }
                        Err(e) => {
                            eprintln!("no points for the map: {e:#}");
                            site.places.insert(key, Places::Failed);
                        }
                    }
                    cx.notify();
                });
            })
            .detach();
        }
    }

    pub(super) fn label_pictures(
        &mut self,
        now: Instant,
        cx: &mut Context<Self>,
    ) -> HashMap<u64, Picture> {
        let on = self.map_view.labels_on();
        let on = on.filter_map(|(_, label)| Some((label.id, label.image.clone()?)));
        let mut pictures = HashMap::new();
        for (id, name) in on.collect::<Vec<_>>() {
            self.want(&name, cx);
            if let Some(picture) = self.map_view.picture(&name, now) {
                pictures.insert(id, picture);
            }
        }
        pictures
    }

    pub(super) fn place_card(
        &self,
        camera: &Camera,
        scale: f32,
        label: u64,
        id: u64,
        note: Option<Div>,
    ) -> Option<AnyElement> {
        let view = &self.map_view;
        let (group, label) = view.labels_on().find(|(_, known)| known.id == label)?;
        let place = view
            .found(group, label.id)
            .iter()
            .find(|place| place.id == id)?;
        let rows = note_rows(note.is_some());
        let body = note
            .into_iter()
            .chain(self.facts(place.at, None).map(small_text));
        let badge = self.text().map.official;
        let head = (label.name.clone().into(), badge, draw::color(None));
        let on_screen = camera.place(place.at, view.bounds.get(), scale);
        Some(self.card(on_screen, place.at, head, rows, body))
    }

    /// The groups to unfold, or the kinds that the search finds.
    pub(super) fn site_rows(&self, query: &str, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let groups = self.map_view.groups().iter();
        if !query.is_empty() {
            let labels = groups.flat_map(|group| &group.labels);
            let found = labels.filter(|label| label.name.to_lowercase().contains(query));
            let found: Vec<&Label> = found.collect();
            return self.tiles(&found, cx).into_iter().collect();
        }
        let mut rows = Vec::new();
        for group in groups {
            let unfolded = self.map_view.site.unfolded.contains(&group.id);
            rows.push(self.group_row(group, unfolded, cx));
            if unfolded {
                rows.extend(self.tiles(&group.labels.iter().collect::<Vec<_>>(), cx));
            }
        }
        rows
    }

    fn group_row(&self, group: &Group, unfolded: bool, cx: &mut Context<Self>) -> AnyElement {
        let id = group.id;
        let name = SharedString::from(group.name.clone());
        let points = &self.map_view.filters.points;
        let on = group.labels.iter().filter(|l| points.contains(&l.id));
        let on = on.count();
        let icon = if unfolded {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        };
        let lead = h_flex()
            .size(px(20.))
            .justify_center()
            .child(menu_icon(icon));
        menu_row(format!("group-{id}"), name.clone(), lead, false)
            .child(div().flex_1().min_w_0().truncate().child(name))
            .children((on > 0).then(|| {
                h_flex()
                    .gap_1()
                    .child(small_text(self.text().number(on as f64)))
                    .child(
                        Icon::new(IconName::Eye)
                            .size(px(14.))
                            .text_color(theme::muted()),
                    )
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                let unfolded = &mut this.map_view.site.unfolded;
                if !unfolded.remove(&id) {
                    unfolded.insert(id);
                }
                cx.notify();
            }))
            .into_any_element()
    }

    /// The kinds as small squares, in lines of `ACROSS`.
    fn tiles(&self, labels: &[&Label], cx: &mut Context<Self>) -> Option<AnyElement> {
        let lines = labels.chunks(ACROSS).map(|line| {
            let missing = ACROSS - line.len();
            let empty = (0..missing).map(|_| div().flex_1().into_any_element());
            let tiles: Vec<_> = line.iter().map(|label| self.tile(label, cx)).collect();
            h_flex().gap_1().children(tiles).children(empty)
        });
        let lines: Vec<_> = lines.collect();
        let some = !lines.is_empty();
        some.then(|| {
            let lines = v_flex().flex_shrink_0().gap_1().p_1().children(lines);
            lines.into_any_element()
        })
    }

    fn tile(&self, label: &Label, cx: &mut Context<Self>) -> AnyElement {
        let id = label.id;
        let on = self.map_view.filters.points.contains(&id);
        let image = label.image.as_ref().and_then(|name| name.split_once('/'));
        let image = image.map_or_else(
            || menu_icon(IconName::MapPin).size(px(18.)).into_any_element(),
            |(folder, name)| picture(folder, name).size(px(30.)).into_any_element(),
        );
        let hint = format!(
            "{} · {}",
            label.name,
            self.text().number(label.count as f64)
        );
        press_column(format!("label-{id}"), label.name.clone())
            .selected(on)
            .flex_1()
            .min_w_0()
            .h(px(74.))
            .p_1()
            .gap_1()
            .rounded(px(6.))
            .border_1()
            .border_color(if on { theme::accent() } else { theme::border() })
            .when(on, |this| this.bg(theme::selected()))
            .text_color(if on {
                theme::text()
            } else {
                theme::secondary()
            })
            .hover(|style| style.bg(theme::hover()))
            .tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx))
            .child(h_flex().h(px(32.)).justify_center().child(image))
            .child(
                div()
                    .h(px(28.))
                    .text_center()
                    .text_size(px(10.5))
                    .line_height(px(14.))
                    .line_clamp(2)
                    .child(label.name.clone()),
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.map_view.site.forget_failures();
                let points = &mut this.map_view.filters.points;
                if !points.remove(&id) {
                    points.insert(id);
                }
                this.keep_filters(cx);
            }))
            .into_any_element()
    }
}
