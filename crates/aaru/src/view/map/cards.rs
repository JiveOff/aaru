//! The card of the point that was clicked.

use aaru_core::map::Kind as ChestKind;
use aaru_core::map::world::{Challenge, Chest, Cover, Progress, State};

use super::camera::Camera;
use super::side::{mark_rows, note_rows};
use super::state::state_of;
use super::{Chosen, draw, floating, spot};
use crate::view::*;

const CARD: f32 = 270.;

const GUARD_ROW: f32 = 24.;

impl Stats {
    /// Beside the chest that was clicked.
    pub(super) fn chosen_card(
        &self,
        camera: &Camera,
        scale: f32,
        model: &Model,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let text = self.text().map;
        let note = self.map_view.note(model);
        let note = note.map(|note| small_text(note).whitespace_normal());
        let mut ticked = None;
        let (at, kind, chest) = match self.map_view.chosen? {
            Chosen::Challenge(group, config) => {
                let mut challenges = model.world.challenges.iter();
                let found = challenges.find(|c| (c.group, c.config) == (group, config))?;
                return self.challenge_card(camera, scale, found, cx);
            }
            Chosen::Chest(group, config) => {
                let mut chests = model.world.chests.iter();
                let chest = chests.find(|c| (c.group, c.config) == (group, config))?;
                (self.map_view.map.place(chest.at), chest.kind, Some(chest))
            }
            Chosen::Puzzle(id) => return self.puzzle_card(model, camera, scale, id, note, cx),
            Chosen::Place(label, id) => {
                return self.place_card(model, camera, scale, label, id, note);
            }
            Chosen::Quest(_) => return self.quest_card(model, camera, scale, note),
            Chosen::Spot(id) => {
                let left = self.map_view.left.as_ref()?;
                let spot = left.spots.iter().find(|s| s.id == id)?;
                ticked = left.state(id);
                (spot.at, spot.kind, None)
            }
        };
        let told = ticked.filter(|state| *state == State::Opened);
        let state = chest.map(|c| c.shown()).or(ticked);
        if !self.map_view.shows(kind, state) {
            return None;
        }
        let guards = self.guards(chest);
        let challenge = chest.is_some_and(|c| c.challenge);
        let cover = chest.and_then(|c| c.cover).map(|cover| match cover {
            Cover::Rocks => text.under_rocks,
            Cover::Brambles => text.under_brambles,
            Cover::Ice => text.frozen,
        });
        let detail = match state {
            Some(State::Locked) if cover.is_some() => cover,
            Some(State::Locked) if challenge => Some(text.challenge),
            Some(State::Locked) if guards.is_empty() => Some(text.locked),
            Some(State::Locked) => Some(text.guarded),
            Some(State::LikelyOpened) => Some(text.likely_opened_detail),
            None if matches!(kind, ChestKind::Oculus(_)) => Some(text.oculus_detail),
            None => Some(text.unseen_detail),
            _ => None,
        };
        let facts = self.facts(at, chest.map(|c| (c.at[1], c.opened, c.seen)));
        let unknown = detail == Some(text.locked);
        let detail = detail.map(|d| div().text_color(theme::secondary()).child(d));
        let beside = chest.filter(|_| unknown).and_then(|chest| {
            let puzzle = self.map_view.beside(chest)?;
            let name = self.map_view.official()?.name(puzzle);
            Some(div().child(format!("{} {name}", text.beside)))
        });
        let which = self.map_view.chosen?;
        let mark = match chest {
            Some(chest) => {
                let marked = chest.marked.is_some();
                (marked || chest.state != State::Opened).then_some(marked)
            }
            None => self.can_mark(model, which),
        };
        let by_hand = chest.and_then(|c| c.marked).map(|_| self.marked_words());
        let mark = mark.map(|marked| self.mark_button(which, marked, cx));
        let rows = guards.len()
            + usize::from(beside.is_some())
            + note_rows(note.is_some())
            + mark_rows(mark.is_some());
        let body = detail
            .into_iter()
            .chain(told.and_then(|_| self.words_on(model, which)))
            .chain(by_hand)
            .chain(beside)
            .chain(note)
            .chain(guards)
            .chain(facts.map(small_text))
            .chain(mark);
        let name = self.kind_name(kind);
        let head = (name, text.state(kind, state), draw::color(state));
        Some(self.card(
            camera.place(at, self.map_view.bounds.get(), scale),
            at,
            head,
            rows,
            body,
        ))
    }

    pub(super) fn kind_name(&self, kind: ChestKind) -> SharedString {
        match kind {
            ChestKind::Oculus(item) => self
                .names
                .material(item)
                .unwrap_or_default()
                .to_owned()
                .into(),
            _ => self.text().map.chest(kind).into(),
        }
    }

    /// Only the official map knows it: nothing says whether it is solved.
    fn puzzle_card(
        &self,
        model: &Model,
        camera: &Camera,
        scale: f32,
        id: u64,
        note: Option<Div>,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let view = &self.map_view;
        let left = view.left.as_ref().filter(|_| view.filters.puzzles)?;
        let puzzle = left.puzzles.iter().find(|p| p.id == id)?;
        let state = left.state(id);
        if state.is_some() && !view.filters.opened {
            return None;
        }
        let text = self.text().map;
        let name = view.official()?.name(puzzle).to_owned().into();
        let which = Chosen::Puzzle(id);
        let can_mark = self.can_mark(model, which);
        let ticked = state.and_then(|_| self.words_on(model, which));
        let badge = match state {
            Some(_) if can_mark.is_some() => text.found,
            Some(_) => text.import.ticked,
            None => text.puzzle,
        };
        let mark = can_mark.map(|marked| self.mark_button(which, marked, cx));
        let detail = ticked.unwrap_or_else(|| {
            div()
                .text_color(theme::secondary())
                .child(text.puzzle_detail)
        });
        let facts = self.facts(puzzle.at, None).map(small_text);
        let rows = note_rows(note.is_some()) + mark_rows(mark.is_some());
        let body = std::iter::once(detail).chain(note).chain(facts).chain(mark);
        let head = (name, badge, draw::color(state));
        let place = camera.place(puzzle.at, view.bounds.get(), scale);
        Some(self.card(place, puzzle.at, head, rows, body))
    }

    fn challenge_card(
        &self,
        camera: &Camera,
        scale: f32,
        challenge: &Challenge,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.map_view.shows_challenge(challenge) {
            return None;
        }
        let text = self.text().map;
        let at = self.map_view.map.place(challenge.place());
        let detail = (challenge.progress != Progress::Done).then(|| {
            div()
                .text_color(theme::secondary())
                .child(text.reward(challenge.task))
        });
        let facts = self.facts(at, Some((challenge.place()[1], None, challenge.seen)));
        let marked = challenge.marked.is_some();
        let can_mark = marked || challenge.progress != Progress::Done;
        let which = Chosen::Challenge(challenge.group, challenge.config);
        let mark = can_mark.then(|| self.mark_button(which, marked, cx));
        let rows = mark_rows(mark.is_some());
        let body = detail
            .into_iter()
            .chain(marked.then(|| self.marked_words()))
            .chain(facts.map(small_text))
            .chain(mark);
        let color = draw::color(Some(state_of(challenge)));
        let head = (
            text.task(challenge.task).into(),
            text.progress(challenge.progress),
            color,
        );
        Some(self.card(
            camera.place(at, self.map_view.bounds.get(), scale),
            at,
            head,
            rows,
            body,
        ))
    }

    /// Whether a point of the official map can be marked, and already is. One ticked on the
    /// official map is left alone.
    fn can_mark(&self, model: &Model, which: Chosen) -> Option<bool> {
        let (Chosen::Spot(id) | Chosen::Puzzle(id)) = which else {
            return None;
        };
        let map = self.map_view.map;
        (!model.ticks.has(map, id)).then(|| model.found.has(map, id))
    }

    /// Why a point of the official map shows as found.
    fn words_on(&self, model: &Model, which: Chosen) -> Option<Div> {
        if self.can_mark(model, which) == Some(true) {
            Some(self.marked_words())
        } else {
            self.ticked_words(model)
        }
    }

    fn marked_words(&self) -> Div {
        div()
            .text_color(theme::secondary())
            .child(self.text().map.marked)
    }

    fn mark_button(&self, which: Chosen, marked: bool, cx: &mut Context<Self>) -> Div {
        let text = self.text().map;
        let label = if marked { text.unmark } else { text.mark };
        let button = Button::new("map-mark")
            .framed()
            .label(label)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.mark_found(which, !marked);
                cx.notify();
            }));
        div().pt_1().child(button)
    }

    fn mark_found(&mut self, which: Chosen, found: bool) {
        let map = self.map_view.map;
        let mut model = self.engine.model();
        match which {
            Chosen::Chest(group, config) => {
                model.mark_seen(|world| world.mark_chest(group, config, found));
            }
            Chosen::Challenge(group, config) => {
                model.mark_seen(|world| world.mark_challenge(group, config, found));
            }
            Chosen::Spot(id) | Chosen::Puzzle(id) => model.mark_point(map, id, found),
            Chosen::Place(..) | Chosen::Quest(_) => {}
        }
        drop(model);
        self.map_view.left = None;
    }

    /// Beside `place`, which is `at` on the map. `head`: its title, then its badge.
    pub(super) fn card(
        &self,
        place: Point<Pixels>,
        at: [f32; 2],
        (title, badge, color): (SharedString, &'static str, Hsla),
        rows: usize,
        body: impl Iterator<Item = Div>,
    ) -> AnyElement {
        let bounds = self.map_view.bounds.get();
        let place = place - bounds.origin;
        // On the side with room, and rather not over the player.
        let player = self.map_view.marker();
        let beside = player.is_none_or(|p| p[0] < at[0]) || place.x < px(24. + CARD);
        let right = beside && place.x + px(24. + CARD) < bounds.size.width;
        let x = place.x + px(if right { 24. } else { -24. - CARD });
        let lowest = (bounds.size.height - px(130. + GUARD_ROW * rows as f32)).max(px(0.));
        let shown = self.map_view.moves.card();
        // From the point that was clicked.
        let away = (1. - shown) * if right { -12. } else { 12. };
        floating()
            .opacity(shown)
            .left(x + px(away))
            .top((place.y - px(30.)).clamp(px(0.), lowest))
            .w(px(CARD))
            .p_3()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                h_flex()
                    .items_start()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .px(px(6.))
                            .rounded(px(4.))
                            .text_size(px(11.))
                            .text_color(color)
                            .bg(color.opacity(0.14))
                            .child(badge),
                    ),
            )
            .children(body)
            .into_any_element()
    }

    /// A row for each kind of monster around a locked chest.
    pub(super) fn guards(&self, chest: Option<&Chest>) -> Vec<Div> {
        let guards = chest.map(Chest::guards).unwrap_or_default().into_iter();
        // Several numbers can be the same monster, for the player.
        let kinds = guards.map(|(id, n)| ((self.names.monster(id), gear::monster_icon(id)), n));
        let row = |((name, icon), count): ((String, Option<&'static str>), usize)| {
            let icon = icon.filter(|icon| has_image(&format!("monsters/{icon}")));
            let icon = icon.map_or_else(
                || menu_icon(IconName::Swords).into_any_element(),
                |icon| {
                    picture("monsters", icon)
                        .size(px(20.))
                        .rounded_full()
                        .into_any_element()
                },
            );
            let count = (count > 1).then(|| small_text(format!("× {count}")));
            h_flex()
                .h(px(GUARD_ROW))
                .gap_2()
                .child(h_flex().size(px(20.)).justify_center().child(icon))
                .child(div().min_w_0().truncate().child(name))
                .children(count)
        };
        most_numerous(kinds).into_iter().map(row).collect()
    }

    /// Such as "103 m · 12 m higher · seen 01:27".
    /// `known`: its height, then when it was opened and seen.
    pub(super) fn facts(
        &self,
        at: [f32; 2],
        known: Option<(f32, Option<i64>, i64)>,
    ) -> Option<String> {
        let text = self.text().map;
        let mut facts = Vec::new();
        if let Some(player) = self.map_view.on_map() {
            let away = self.map_view.map.distance(spot(&player.to), at);
            facts.push(format!("{away:.0} m"));
            let climb = known.map_or(0., |(height, ..)| height - player.to.at[1]);
            if climb.abs() >= 10. {
                let way = if climb > 0. { text.higher } else { text.lower };
                facts.push(format!("{:.0} m {way}", climb.abs()));
            }
        }
        if let Some((_, opened, seen)) = known {
            let (label, at) = match opened {
                Some(at) => (text.opened_at, at),
                None => (text.seen_at, seen),
            };
            let today = day_of(at) == Some(Local::now().date_naive());
            let format = if today { "%H:%M" } else { "%d/%m %H:%M" };
            facts.push(format!("{label} {}", clock(at, format)));
        }
        (!facts.is_empty()).then(|| facts.join(" · "))
    }
}

pub(super) fn kind_picture(kind: ChestKind) -> Arriving {
    let (folder, name) = kind.image();
    picture(folder, name).size(px(20.))
}
