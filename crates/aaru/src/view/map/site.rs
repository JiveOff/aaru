//! Everything else that the official map has, by group: off until the player turns it on.

use aaru_core::account::quests::{self, LABEL};
use aaru_core::map::routes::{Gate, Kind as GateKind};
use aaru_core::map::{Group, Label, Official, Place, Puzzle};

use std::collections::{BTreeMap, BTreeSet};

use super::*;
use moves::unfold;

/// Squares side by side in the list.
const ACROSS: usize = 3;
const TILE_WIDTH: f32 = 76.;
const TILE_HEIGHT: f32 = 84.;
/// Between them, and around them all.
const GAP: f32 = 4.;
/// Side of their picture.
const PICTURE: f32 = 30.;
/// Side of the squares whose points make a pile, in pixels of the screen, at least.
const PILE: f32 = 48.;
/// From this zoom, no more piles.
const APART: f32 = 1.;
/// The same for the teleport points: from afar, one for each square of this side at least.
const GATE: f32 = 18.;
const GATES_APART: f32 = 0.5;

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
    pub(super) unfolded: HashSet<u64>,
    /// By scene and group.
    places: HashMap<(u64, u64), Places>,
    /// Where one can teleport to, by scene.
    gates: HashMap<u64, Vec<Gate>>,
    /// The special kinds of teleport points that the player has something of here.
    special: BTreeSet<u64>,
    /// What players wrote about the points chosen so far, in this language. Empty until it
    /// is there.
    pub(super) notes: HashMap<u64, String>,
}

impl Site {
    pub(super) fn special(&self) -> impl Iterator<Item = u64> {
        self.special.iter().copied()
    }

    /// Whether the list can name this kind: not a place that the player has yet to discover.
    fn can_tell(&self, label: u64) -> bool {
        let special = GateKind::of_label(label).is_some_and(GateKind::is_special);
        !special || self.special.contains(&label)
    }

    pub(super) fn forget_failures(&mut self) {
        self.places
            .retain(|_, places| !matches!(places, Places::Failed));
    }
}

impl MapView {
    /// Looks at which special teleport points the player has.
    pub(super) fn look_at_gates(&mut self, model: &Model) {
        let scene = self.map.scene;
        let unlocked = model.account.unlocked(scene);
        let gates = self.site.gates.get(&scene).into_iter().flatten();
        let special = gates.filter(|gate| gate.is_known(unlocked));
        let special = special.filter_map(|gate| match gate.kind {
            GateKind::Special(label) => Some(label),
            _ => None,
        });
        self.site.special = special.collect();
    }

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
    pub(super) fn labels_on(&self) -> impl Iterator<Item = (u64, &Label)> {
        self.labels_among(&self.filters)
    }

    pub(super) fn label(&self, id: u64) -> Option<(u64, &Label)> {
        let mut groups = self.groups().iter();
        groups.find_map(|group| {
            let label = group.labels.iter().find(|label| label.id == id)?;
            Some((group.id, label))
        })
    }

    fn labels_among(&self, filters: &MapFilters) -> impl Iterator<Item = (u64, &Label)> {
        let groups = self.groups().iter();
        let labels = groups.flat_map(|group| group.labels.iter().map(|label| (group.id, label)));
        labels.filter(move |(_, label)| filters.shows_point(label.id))
    }

    pub(super) fn found(&self, group: u64, label: u64) -> &[Place] {
        match self.site.places.get(&(self.map.scene, group)) {
            Some(Places::Found(places)) => places.get(&label).map_or(&[], Vec::as_slice),
            _ => &[],
        }
    }

    pub(super) fn has_failed(&self, group: u64) -> bool {
        let places = self.site.places.get(&(self.map.scene, group));
        matches!(places, Some(Places::Failed))
    }

    /// What the official map has beside a chest that something unknown locks. Beside another one, a puzzle gives
    /// another chest: seen on 2026-12-29 with a Mora chest.
    pub(super) fn beside(&self, chest: &Chest) -> Option<&Puzzle> {
        let known = chest.challenge || chest.cover.is_some() || !chest.guards().is_empty();
        let unknown = chest.state == State::Locked && !known;
        self.official().filter(|_| unknown)?.beside(self.map, chest)
    }

    /// The point of the site that tells the most about what is chosen.
    fn point(&self, model: &Model) -> Option<u64> {
        match self.chosen? {
            Chosen::Spot(id) | Chosen::Puzzle(id) | Chosen::Place(_, id) => {
                Gate::endgame_number(id).is_none().then_some(id)
            }
            Chosen::Quest(_) => self.quest_point(),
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

    /// The game says that its quests are finished, or the player ticked it.
    pub(super) fn is_done(&self, model: &Model, id: u64) -> bool {
        quests::is_done(id, &model.account.quests) || model.ticks.has(self.map, id)
    }

    /// The points of the kinds turned on. From afar, those of a kind that are close to each
    /// other make a pile.
    pub(super) fn places(
        &self,
        model: &Model,
        filters: &MapFilters,
        seen: impl Fn([f32; 2]) -> bool + Copy,
    ) -> impl Iterator<Item = Mark> {
        let zoom = self.camera.map_or(1., |camera| camera.zoom);
        let labels = self.labels_among(filters);
        let labels = labels.filter(|(_, label)| GateKind::of_label(label.id).is_none());
        let own = self.point_of_start().map(|(id, _)| id);
        labels.flat_map(move |(group, label)| {
            let is_chosen = |id| self.chosen == Some(Chosen::Place(label.id, id));
            let is_ticked = |p: &&Place| self.is_done(model, p.id);
            let places = self.found(group, label.id).iter();
            let places = places.filter(move |p| is_chosen(p.id) || self.floors.shows_point(p.id));
            // Drawn on its own.
            let places = places.filter(move |place| Some(place.id) != own);
            let (ticked, places): (Vec<&Place>, Vec<&Place>) = places.partition(is_ticked);
            let ticked = if filters.opened { ticked } else { Vec::new() };
            let is_open = |p: &&Place| label.id == LABEL && quests::is_open(p.id, &model.account);
            let (open, places): (Vec<&Place>, Vec<&Place>) = places.into_iter().partition(is_open);
            let is_quest = label.id == LABEL;
            let closed = (is_quest && !filters.closed_quests).then(Vec::new);
            let places = closed.unwrap_or(places);
            let all = [
                (places, None),
                (open, Some(State::Ready)),
                (ticked, Some(State::Opened)),
            ];
            let all = all.into_iter();
            let all = all.flat_map(move |(places, state)| {
                let (chosen, places): (Vec<&Place>, Vec<&Place>) =
                    places.into_iter().partition(|p| is_chosen(p.id));
                let piles = piles(&places, zoom).into_iter();
                let chosen = chosen.into_iter().map(|p| (p.at, vec![p.id]));
                let all: Vec<_> = piles.chain(chosen).collect();
                all.into_iter().map(move |(at, ids)| (at, ids, state))
            });
            let all = all.filter(move |(at, ..)| seen(*at));
            all.map(move |(at, ids, state)| {
                let which = Chosen::Place(label.id, ids[0]);
                let of_state = match state {
                    Some(State::Opened) => Some(Layer::Opened),
                    None if label.id == LABEL => Some(Layer::ClosedQuests),
                    _ => None,
                };
                let layers = [Some(Layer::Points(label.id)), of_state];
                Mark {
                    at,
                    what: What::Place(label.id, ids.len()),
                    state,
                    which,
                    chosen: is_chosen(ids[0]),
                    size: self.moves.size(&layers, at),
                }
            })
        })
    }

    /// The teleport points turned on. `locked` is only known once Aaru has seen a login.
    pub(super) fn gates(
        &self,
        model: &Model,
        filters: &MapFilters,
        seen: impl Fn([f32; 2]) -> bool,
    ) -> impl Iterator<Item = Mark> {
        let zoom = self.camera.map_or(1., |camera| camera.zoom);
        let unlocked = model.account.unlocked(self.map.scene);
        let on: Vec<_> = self
            .labels_among(filters)
            .map(|(_, label)| label.id)
            .collect();
        let on = |kind| {
            on.iter()
                .find(move |id| GateKind::of_label(**id) == Some(kind))
        };
        let gates = self.site.gates.get(&self.map.scene).into_iter().flatten();
        let gates = gates.filter(|gate| on(gate.kind).is_some() && gate.is_known(unlocked));
        let gates = gates.filter(|gate| {
            let is_chosen = matches!(self.chosen, Some(Chosen::Place(_, id)) if id == gate.id);
            is_chosen || self.floors.shows_point(gate.id)
        });
        let gates = gates.map(|gate| (gate, gate.is_open(unlocked) == Some(false)));
        let mut shown = spread(gates.clone().collect(), zoom);
        // The one chosen stays when the map moves away.
        if let Some(Chosen::Place(_, id)) = self.chosen
            && shown.iter().all(|(gate, _)| gate.id != id)
        {
            shown.extend(gates.filter(|(gate, _)| gate.id == id));
        }
        let shown = shown.into_iter().filter(|(gate, _)| seen(gate.at));
        let marks = shown.filter_map(|(gate, locked)| {
            let label = *on(gate.kind)?;
            let which = Chosen::Place(label, gate.id);
            Some(Mark {
                at: gate.at,
                what: What::Gate(gate.kind, locked),
                state: None,
                which,
                chosen: self.chosen == Some(which),
                size: self.moves.size(&[Some(Layer::Points(label))], gate.at),
            })
        });
        marks.collect::<Vec<_>>().into_iter()
    }

    fn is_locked_gate(&self, model: &Model, id: u64) -> bool {
        let unlocked = model.account.unlocked(self.map.scene);
        let mut gates = self.site.gates.get(&self.map.scene).into_iter().flatten();
        gates.any(|gate| gate.id == id && gate.is_open(unlocked) == Some(false))
    }
}

/// From afar, only one teleport point for each square of the map: a statue or a special one if
/// there is one, then what the player has. The others come when the map gets closer.
fn spread(mut gates: Vec<(&Gate, bool)>, zoom: f32) -> Vec<(&Gate, bool)> {
    if zoom < GATES_APART {
        let side = GATE / 2f32.powf(zoom.log2().floor());
        let square = |gate: &Gate| gate.at.map(|v| (v / side).floor() as i32);
        gates.sort_by_key(|(gate, locked)| {
            (
                square(gate),
                gate.kind != GateKind::Statue && !gate.kind.is_special(),
                *locked,
                gate.id,
            )
        });
        gates.dedup_by_key(|(gate, _)| square(gate));
    }
    gates
}

/// The points of each square of the map, and where to show them. A square covers `PILE` to
/// twice that on the screen: the same ones when the map moves.
fn piles(places: &[&Place], zoom: f32) -> Vec<([f32; 2], Vec<u64>)> {
    if zoom >= APART {
        return places.iter().map(|p| (p.at, vec![p.id])).collect();
    }
    let side = PILE / 2f32.powf(zoom.log2().floor());
    let mut squares: BTreeMap<[i32; 2], Vec<&Place>> = BTreeMap::new();
    for place in places {
        let square = place.at.map(|v| (v / side).floor() as i32);
        squares.entry(square).or_default().push(place);
    }
    let pile = |(square, places): ([i32; 2], Vec<&Place>)| {
        let at = [0, 1].map(|axis| {
            let sum: f32 = places.iter().map(|p| p.at[axis]).sum();
            let middle = sum / places.len() as f32;
            if places.len() == 1 {
                return middle;
            }
            // Not over the pile of the next square.
            let start = square[axis] as f32 * side;
            middle.clamp(start + side * 0.3, start + side * 0.7)
        });
        (at, places.iter().map(|p| p.id).collect())
    };
    squares.into_iter().map(pile).collect()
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
        let searching = !self.query(cx).is_empty();
        let route = self.map_view.chosen_material();
        let on = self.map_view.labels_on().chain(route);
        let missing = on
            .map(|(group, _)| group)
            .chain(self.map_view.listed_groups(searching))
            .chain(self.map_view.quest_group())
            .filter(|id| !self.map_view.site.places.contains_key(&(map.scene, *id)));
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
                            let gates = Gate::among(map, &places);
                            if !gates.is_empty() {
                                site.gates.insert(map.scene, gates);
                            }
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
        let route = self.map_view.chosen_material();
        let filters = self.map_view.filters_drawn();
        let on = self.map_view.labels_among(&filters).chain(route);
        let on = on.chain(self.map_view.quest_label());
        // The teleport points have their own.
        let on = on.filter(|(_, label)| GateKind::of_label(label.id).is_none());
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
        model: &Model,
        camera: &Camera,
        scale: f32,
        label: u64,
        id: u64,
        note: Option<Div>,
    ) -> Option<AnyElement> {
        let view = &self.map_view;
        let (group, label) = view.labels_on().find(|(_, known)| known.id == label)?;
        let mut gates = view.site.gates.get(&view.map.scene).into_iter().flatten();
        let mut places = view.found(group, label.id).iter();
        let at = match gates.find(|gate| gate.id == id) {
            Some(gate) => gate.at,
            None => places.find(|place| place.id == id)?.at,
        };
        let rows = note_rows(note.is_some());
        let finished = quests::is_done(id, &model.account.quests);
        let ticked = finished || model.ticks.has(view.map, id);
        if ticked && !view.filters.opened {
            return None;
        }
        let open = quests::is_open(id, &model.account);
        if !(ticked || open || label.id != LABEL || view.filters.closed_quests) {
            return None;
        }
        let text = self.text();
        let words = match () {
            () if finished => Some(secondary(text.quests.point_done)),
            () if ticked => self.ticked_words(model),
            () => None,
        };
        let facts = self.facts(at, None).map(small_text);
        let quests = self.quest_lines(model, id);
        let rows = rows + quests.len();
        let body = words.into_iter().chain(quests).chain(note).chain(facts);
        let badge = if view.is_locked_gate(model, id) {
            text.map.is_locked
        } else if finished {
            text.quests.is_done
        } else if ticked {
            text.map.import.ticked
        } else if open {
            text.quests.is_open
        } else {
            text.map.official
        };
        let name = Gate::endgame_number(id).and_then(|number| text.routes.endgame(number));
        let name = name.map_or_else(|| label.name.clone().into(), SharedString::from);
        let state = match () {
            () if ticked => Some(State::Opened),
            () => open.then_some(State::Ready),
        };
        let head = (name, badge, draw::color(state));
        let on_screen = camera.place(at, view.bounds.get(), scale);
        Some(self.card(on_screen, at, head, rows, body))
    }

    /// The groups to unfold, or the kinds that the search finds.
    pub(super) fn site_rows(&self, query: &str, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let groups = self.map_view.groups().iter();
        if !query.is_empty() {
            let labels = groups.flat_map(|group| &group.labels);
            let labels = labels.filter(|label| self.map_view.site.can_tell(label.id));
            let found = labels.filter(|label| label.name.to_lowercase().contains(query));
            let found: Vec<&Label> = found.collect();
            let lines = self.tiles(&found, cx);
            return (!lines.is_empty())
                .then(|| tile_block(lines))
                .into_iter()
                .collect();
        }
        let mut rows = Vec::new();
        for group in groups {
            let toggle = Toggle::Group(group.id);
            let light = self.map_view.light(toggle);
            rows.push(self.group_row(group, light, cx));
            if light.on > 0. || light.moves() {
                let labels = group.labels.iter();
                let labels = labels.filter(|label| self.is_listed(label));
                let lines = self.tiles(&labels.collect::<Vec<_>>(), cx);
                let count = lines.len() as f32;
                let full = count * (TILE_HEIGHT + GAP) + GAP;
                let lines = lines.into_iter().enumerate();
                let lines = lines.map(|(i, line)| slide(light.line(i), line));
                let block = tile_block(lines.map(IntoElement::into_any_element).collect());
                rows.push(unfold(light, block, (full, self.map_view.room())));
            }
        }
        rows
    }

    /// In its group. The World Quests have their own row, above the chests.
    fn is_listed(&self, label: &Label) -> bool {
        self.map_view.site.can_tell(label.id) && label.id != quests::LABEL
    }

    fn group_row(&self, group: &Group, light: Light, cx: &mut Context<Self>) -> AnyElement {
        let id = group.id;
        let name = SharedString::from(group.name.clone());
        let filters = &self.map_view.filters;
        let on = group
            .labels
            .iter()
            .filter(|l| filters.shows_point(l.id) && self.is_listed(l));
        let on = on.count();
        menu_row(format!("group-{id}"), name.clone(), chevron(light), false)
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
            .on_click(cx.listener(move |this, _, _, cx| this.switch(Toggle::Group(id), cx)))
            .into_any_element()
    }

    pub(super) fn unfold_group(&mut self, id: u64, cx: &mut Context<Self>) {
        let unfolded = &mut self.map_view.site.unfolded;
        if !unfolded.remove(&id) {
            unfolded.insert(id);
        }
        cx.notify();
    }

    /// The kinds as small squares, in lines of `ACROSS`.
    fn tiles(&self, labels: &[&Label], cx: &mut Context<Self>) -> Vec<AnyElement> {
        let lines = labels.chunks(ACROSS).map(|line| {
            let tiles: Vec<_> = line.iter().map(|label| self.tile(label, cx)).collect();
            h_flex().gap(px(GAP)).children(tiles).into_any_element()
        });
        lines.collect()
    }

    fn tile(&self, label: &Label, cx: &mut Context<Self>) -> AnyElement {
        let id = label.id;
        let toggle = Toggle::Layer(Layer::Points(id));
        let on = self.map_view.is_on(toggle);
        let light = self.map_view.light(toggle);
        // It grows into place when it is turned on.
        let side = px((PICTURE * (0.72 + 0.28 * light.pop())).round());
        let image = label.image.as_ref().and_then(|name| name.split_once('/'));
        let image = image.map_or_else(
            || {
                menu_icon(IconName::MapPin)
                    .size(side * 0.6)
                    .into_any_element()
            },
            |(folder, name)| picture(folder, name).size(side).into_any_element(),
        );
        let hint = format!(
            "{} · {}",
            label.name,
            self.text().number(label.count as f64)
        );
        press_column(format!("label-{id}"), label.name.clone())
            .selected(on)
            .w(px(TILE_WIDTH))
            .flex_shrink_0()
            .h(px(TILE_HEIGHT))
            .p(px(3.))
            .gap_1()
            .rounded(px(6.))
            .border_1()
            .border_color(theme::border().blend(theme::accent().opacity(light.on)))
            .bg(theme::selected().opacity(light.on))
            .text_color(theme::secondary().blend(theme::text().opacity(light.on)))
            .hover(|style| style.bg(theme::hover()))
            .tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx))
            .child(h_flex().h(px(32.)).justify_center().child(image))
            .child(
                div()
                    .w_full()
                    .h(px(39.))
                    .text_center()
                    .text_size(px(10.))
                    .line_height(px(13.))
                    .line_clamp(3)
                    .child(label.name.clone()),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.switch(toggle, cx)))
            .into_any_element()
    }
}

fn secondary(words: &'static str) -> Div {
    div().text_color(theme::secondary()).child(words)
}

fn tile_block(lines: Vec<AnyElement>) -> AnyElement {
    let lines = v_flex()
        .flex_shrink_0()
        .gap(px(GAP))
        .p(px(GAP))
        .children(lines);
    lines.into_any_element()
}

/// Of a group: it turns when the group unfolds.
pub(super) fn chevron(light: Light) -> Div {
    let turned = radians(light.on * std::f32::consts::FRAC_PI_2);
    let icon = menu_icon(IconName::ChevronRight).rotate(turned);
    h_flex().size(px(20.)).justify_center().child(icon)
}

#[cfg(test)]
mod tests {
    use super::{APART, Gate, GateKind, Place, piles, spread};
    use aaru_core::map::MAPS;
    use std::collections::HashMap;

    #[test]
    fn close_points_make_a_pile_until_the_map_is_near() {
        let place = |id, x| Place {
            id,
            at: [x, 10.],
            floor: 0,
        };
        let places = [place(1, 10.), place(2, 30.), place(3, 900.)];
        let places: Vec<&Place> = places.iter().collect();
        let count = |zoom| {
            let piles = piles(&places, zoom);
            piles.iter().map(|(_, ids)| ids.len()).collect::<Vec<_>>()
        };
        assert_eq!(count(0.02), [3]);
        assert_eq!(count(0.5), [2, 1]);
        assert_eq!(count(APART), [1, 1, 1]);
        // Alone, a point is where it is.
        assert_eq!(piles(&places, 0.5)[1].0, [900., 10.]);
    }

    #[test]
    fn from_afar_one_teleport_point_stands_for_its_neighbours() {
        let place = |id, x| Place {
            id,
            at: [x, 10.],
            floor: 0,
        };
        let places = HashMap::from([
            (3, vec![place(1, 10.), place(2, 20.), place(4, 9000.)]),
            (2, vec![place(3, 30.)]),
            (32, vec![place(5, 40.)]),
        ]);
        let mut gates = Gate::among(&MAPS[0], &places);
        gates.retain(|gate| Gate::endgame_number(gate.id).is_none());
        let shown = |locked: &[u64], zoom| {
            let gates = gates.iter().map(|gate| (gate, locked.contains(&gate.id)));
            let shown = spread(gates.collect(), zoom);
            let mut shown: Vec<_> = shown.iter().map(|(gate, _)| gate.id).collect();
            shown.sort_unstable();
            shown
        };
        // Not the plant.
        assert_eq!(shown(&[], 1.), [1, 2, 3, 4]);
        // The statue, even locked.
        assert_eq!(shown(&[3], 0.05), [3, 4]);
        let gates: Vec<_> = gates
            .iter()
            .filter(|g| g.kind != GateKind::Statue)
            .collect();
        let first = spread(vec![(gates[0], true), (gates[1], false)], 0.05);
        assert_eq!(first.len(), 1);
        assert!(!first[0].1);
    }
}
