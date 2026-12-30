//! A quest that the player opened from another page, and the World Quests of the official map.

use aaru_core::account::quests::{self, GROUP, LABEL, Quest, Status};
use aaru_core::map::Label;

use super::draw::What;
use super::*;

/// In metres, between a point of the site and where the game starts the same quest.
const SAME_PLACE: f32 = 150.;

/// Drawn like a chest: ready when it can be done now.
fn state(status: Status) -> Option<State> {
    match status {
        Status::Done => Some(State::Opened),
        Status::Open => Some(State::Ready),
        _ => None,
    }
}

impl MapView {
    /// The quest opened from another page.
    fn quest(&self) -> Option<&'static Quest> {
        match self.chosen {
            Some(Chosen::Quest(id)) => quests::find(id),
            _ => None,
        }
    }

    /// Its point on the official map, when it is on this one.
    pub(super) fn quest_point(&self) -> Option<u64> {
        let (scene, id) = self.quest()?.point?;
        (scene == self.map.scene).then_some(id)
    }

    /// Its point needs the World Quests of the site, even when they are off.
    pub(super) fn quest_group(&self) -> Option<u64> {
        self.quest_point().map(|_| GROUP)
    }

    /// For its picture.
    pub(super) fn quest_label(&self) -> Option<(u64, &Label)> {
        self.quest()?;
        self.label(LABEL)
    }

    fn quest_start(&self) -> Option<[f32; 2]> {
        let (scene, at) = self.quest()?.start?;
        (scene == self.map.scene).then(|| self.map.place(at))
    }

    /// Its point, unless the site shows a later step: the game starts it elsewhere.
    pub(super) fn point_of_start(&self) -> Option<(u64, [f32; 2])> {
        let id = self.quest_point()?;
        let mut places = self.found(GROUP, LABEL).iter();
        let at = places.find(|place| place.id == id)?.at;
        let start = self.quest_start();
        let is_near = start.is_none_or(|start| self.map.distance(start, at) < SAME_PLACE);
        is_near.then_some((id, at))
    }

    /// Its point, or where the game starts it.
    fn quest_place(&self) -> Option<[f32; 2]> {
        let point = self.point_of_start().map(|(_, at)| at);
        point.or_else(|| self.quest_start())
    }

    /// Goes to the quest, then to its point once the site has given it.
    pub(super) fn aim_at_quest(&mut self, animated: bool) {
        let place = self.quest_place();
        if place == self.aimed {
            return;
        }
        self.aimed = place;
        let point = self.point_of_start().map(|(id, _)| id);
        let floor = point.and_then(|id| self.floors.of_point(id));
        self.floors.open(floor);
        if let Some(centre) = place {
            let zoom = self.camera.map_or(AROUND, |camera| camera.zoom.max(AROUND));
            let map = self.map;
            self.follow = false;
            self.go(Camera { map, centre, zoom }, moves::FLIGHT, animated);
        }
    }

    pub(super) fn quest_mark(&self, model: &Model) -> Option<Mark> {
        let (quest, at) = (self.quest()?, self.quest_place()?);
        Some(Mark {
            at,
            what: What::Place(LABEL, 1),
            state: state(quest.status(&model.account, &model.roster)),
            which: Chosen::Quest(quest.id()),
            chosen: true,
            size: 1.,
        })
    }
}

impl Stats {
    /// The map to open for a quest: the one of its point, or else of its start.
    pub(in crate::view) fn quest_map(&self, quest: &Quest) -> Option<&'static Map> {
        let point = quest.point.filter(|_| self.settings.images);
        let start = quest.start.map(|(scene, _)| scene);
        maps::of(point.map(|(scene, _)| scene).or(start)?)
    }

    pub(in crate::view) fn show_on_map(
        &mut self,
        quest: &Quest,
        map: &'static Map,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (player, uid) = {
            let model = self.engine.model();
            (model.world.player, model.uid)
        };
        let view = &mut self.map_view;
        // The page would go to the player when it opens, and to the points of their account.
        view.follow_player(player, false);
        view.account = uid;
        view.show(map);
        view.routes.close();
        view.chosen = Some(Chosen::Quest(quest.id()));
        (view.follow, view.aimed) = (false, None);
        self.go(Page::Map, window, cx);
    }

    /// The World Quests, before the chests: Aaru follows them by itself.
    pub(super) fn quest_rows(&self, model: &Model, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some((_, label)) = self.map_view.label(LABEL) else {
            return Vec::new();
        };
        let map = self.map_view.map;
        let found = self.map_view.found(GROUP, LABEL).iter();
        let done = found.filter(|place| self.map_view.is_done(model, place.id));
        // The site only gives its points once they are shown.
        let done = match done.count() {
            0 => quests::points_done(map.scene, &model.account.quests),
            done => done,
        };
        let row = self.filter_row(
            "map-quests",
            Toggle::Layer(Layer::Points(LABEL)),
            label_picture(label.image.as_deref(), 20.),
            label.name.clone(),
            Some(self.found_among(done, label.count as usize)),
            cx,
        );
        let text = self.text().quests;
        let heading = menu_heading(text.on_the_map).into_any_element();
        let is_on = self.map_view.filters.shows_point(LABEL);
        let closed = (is_on && !model.account.quests.is_empty()).then(|| {
            let toggle = Toggle::Layer(Layer::ClosedQuests);
            let dot = dot(draw::color(None));
            self.filter_row("map-quests-closed", toggle, dot, text.closed, None, cx)
        });
        [heading, row].into_iter().chain(closed).collect()
    }

    /// Beside the quest opened from another page.
    pub(super) fn quest_card(
        &self,
        model: &Model,
        camera: &Camera,
        scale: f32,
        note: Option<Div>,
    ) -> Option<AnyElement> {
        let view = &self.map_view;
        let (quest, at) = (view.quest()?, view.quest_place()?);
        let text = self.text().quests;
        let status = quest.status(&model.account, &model.roster);
        let badge = match status {
            Status::Done => text.is_done,
            Status::Open => text.is_open,
            Status::Waiting => text.waiting,
            _ => text.is_todo,
        };
        let first = matches!(
            status,
            Status::After(_) | Status::Rank(_) | Status::Level(..)
        );
        let first = self.status_words(status).filter(|_| first);
        let title = self.quest_texts.title(quest).to_owned();
        let chapter = self.quest_texts.chapter(quest);
        let approximate = view.point_of_start().is_none().then_some(text.approximate);
        let rows = note_rows(note.is_some() || approximate.is_some());
        let body = chapter.map(|chapter| div().text_color(theme::secondary()).child(chapter));
        let body = body.into_iter().chain(first.map(small_text));
        let body = body.chain(note);
        let body = body.chain(approximate.map(small));
        let gems =
            (quest.primogems > 0).then(|| div().child(primogems(self.text(), quest.primogems)));
        let body = body.chain(gems);
        let body = body.chain(self.facts(at, None).map(small_text));
        let head = (title.into(), badge, draw::color(state(status)));
        let on_screen = camera.place(at, view.bounds.get(), scale);
        Some(self.card(on_screen, at, head, rows, body))
    }

    /// The quests of a point, each with its state.
    pub(super) fn quest_lines(&self, model: &Model, point: u64) -> Vec<Div> {
        let quests = quests::at(point).into_iter().map(|quest| {
            let status = quest.status(&model.account, &model.roster);
            let done = matches!(status, Status::Done);
            h_flex()
                .gap_2()
                .items_start()
                .child(div().pt(px(3.)).child(check(done)))
                .child(
                    v_flex()
                        .min_w_0()
                        .when(done, |this| this.text_color(theme::secondary()))
                        .child(self.quest_texts.title(quest).to_owned())
                        .children(self.status_words(status).map(small_text)),
                )
        });
        quests.collect()
    }
}
