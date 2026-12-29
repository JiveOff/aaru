//! Everything else that the official map has, by group: off until the player turns it on.

use aaru_core::map::{Group, Label, Official, Place, Puzzle};

use super::*;

enum Places {
    Asked,
    /// By kind.
    Found(HashMap<u64, Vec<Place>>),
}

#[derive(Default)]
pub(super) struct Site {
    /// Kinds of points to show, on every map.
    on: HashSet<u64>,
    /// Groups unfolded in the list.
    unfolded: HashSet<u64>,
    /// By scene and group.
    places: HashMap<(u64, u64), Places>,
    /// What players wrote about the points chosen so far, in this language. Empty until it
    /// is there.
    pub(super) notes: HashMap<u64, String>,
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
        labels.filter(|(_, label)| self.site.on.contains(&label.id))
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

    fn turn_off(&mut self, group: u64) {
        let groups = self.groups().iter().filter(|known| known.id == group);
        let labels = groups.flat_map(|group| &group.labels).map(|label| label.id);
        for label in labels.collect::<Vec<_>>() {
            self.site.on.remove(&label);
        }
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
                            // Off again: the next click tries once more.
                            site.places.remove(&key);
                            this.map_view.turn_off(id);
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
        let site = &self.map_view.site;
        let mut rows = Vec::new();
        for group in self.map_view.groups() {
            let labels = group.labels.iter();
            if !query.is_empty() {
                let found = labels.filter(|label| label.name.to_lowercase().contains(query));
                rows.extend(found.map(|label| self.label_row(label, cx)));
                continue;
            }
            let unfolded = site.unfolded.contains(&group.id);
            let on = labels.clone().filter(|l| site.on.contains(&l.id)).count();
            rows.push(self.group_row(group, unfolded, on, cx));
            if unfolded {
                rows.extend(labels.map(|label| self.label_row(label, cx)));
            }
        }
        rows
    }

    fn group_row(
        &self,
        group: &Group,
        unfolded: bool,
        on: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = group.id;
        let name = SharedString::from(group.name.clone());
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

    fn label_row(&self, label: &Label, cx: &mut Context<Self>) -> AnyElement {
        let id = label.id;
        let image = label.image.as_ref().and_then(|name| name.split_once('/'));
        let lead = image.map_or_else(
            || menu_icon(IconName::MapPin).into_any_element(),
            |(folder, name)| picture(folder, name).size(px(20.)).into_any_element(),
        );
        filter_row(
            format!("label-{id}"),
            lead,
            label.name.clone(),
            Some(self.text().number(label.count as f64)),
            self.map_view.site.on.contains(&id),
            cx.listener(move |this, _: &ClickEvent, _, cx| {
                let on = &mut this.map_view.site.on;
                if !on.remove(&id) {
                    on.insert(id);
                }
                cx.notify();
            }),
        )
        .into_any_element()
    }
}
