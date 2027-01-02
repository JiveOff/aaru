//! Map page: the world the player is in, where they are, and the chests around.
//!
//! The background is made of small images, at several levels of detail. The view decodes
//! those in sight and drops the others: Teyvat whole would take gigabytes.

mod camera;
mod cards;
mod draw;
mod floors;
mod import;
mod ink;
mod letters;
mod moves;
mod names;
mod picture;
mod players;
mod quest;
mod routes;
mod side;
mod site;
mod state;
mod trail;

use std::collections::{HashMap, HashSet};

use aaru_core::map as maps;
use aaru_core::map::world::{Chest, Player, State, Task};
use aaru_core::map::{Kind as ChestKind, MAPS, Map, Official};
use aaru_core::online::images;
use draw::{Mark, Picture, Scene, Sign, What};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
pub(super) use import::{ImportFrom, ImportWindow};
use moves::{Layer, Light, Toggle};
pub(super) use picture::PictureWindow;
use routes::label_picture;
use trail::Drawn;

use self::camera::{Camera, Tile, farthest};
use self::picture::Note;
use self::side::{mark_rows, note_rows};
pub(super) use self::state::MapView;
use self::state::{Decoded, forget, plan_layers, shows, shows_challenge};
use super::achievements::check;
use super::motion::slide;
use super::*;
use crate::assets::{damages, read_image};
use crate::settings::MapFilters;

const CLOSEST: f32 = 4.;

/// When the map goes to the player, in pixels of the screen for a metre.
const AROUND: f32 = 0.6;

/// From here, the chests have their picture. Below, they are dots.
const PICTURES_FROM: f32 = 0.3;

/// A press that moves less than this is a click.
const STILL: f32 = 4.;

/// A zoom smaller than this, in powers of two, is done at once.
const SMALL_STEP: f32 = 0.15;

enum Spots {
    Asked,
    Found(Rc<Official>),
    Failed,
}

fn spot(player: &Player) -> [f32; 2] {
    maps::of(player.scene).map_or([0.; 2], |map| map.place(player.at))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Chosen {
    /// Its group and number in the game.
    Chest(u64, u64),
    Spot(u64),
    Challenge(u64, u64),
    Puzzle(u64),
    /// Its group on the official map, and its number.
    Place(u64, u64),
    /// Opened from another page, by its number in the game.
    Quest(u64),
}

impl Stats {
    pub(super) fn map(
        &mut self,
        model: &Model,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let animated = self.animated();
        let view = &mut self.map_view;
        if view.account != model.uid {
            view.account = model.uid;
            view.chosen = None;
            view.only = None;
        }
        view.look_at_only(model);
        view.follow_player(model.world.player, animated);
        view.count_tasks(model);
        view.look();
        if view
            .player
            .is_some_and(|glide| glide.progress() < 1. || glide.turns())
        {
            window.request_animation_frame();
        }
        self.ask_spots(cx);
        self.ask_names(cx);
        self.ask_places(cx);
        self.map_view.look_at_gates(model);
        self.map_view.aim_at_quest(animated);
        self.look_for_gates(cx);
        self.prepare_route(model, cx);
        let camera = self.map_view.look();
        self.map_view.follow_changes(&camera, animated);
        self.look_at_floors(model, &camera, cx);
        if self.map_view.moves.moving() {
            window.request_animation_frame();
        }
        let marks = self.map_view.marks(model);
        self.ask_note(model, cx);
        let trail = self.trail(&camera, model, window, cx);
        let route = self.map_view.drawn_route(model, Instant::now());
        let mut scene = self.scene(camera, marks, trail, route, window, cx);
        let zoom = scene.camera.zoom;
        scene.shown = self.shown_names(scene.names.as_ref(), zoom, model, window);
        h_flex()
            .size_full()
            .items_start()
            .child(match self.route_side(model, cx) {
                Some(side) => side.into_any_element(),
                None => self.map_side(model, cx).into_any_element(),
            })
            .child(self.map_area(scene, model, cx))
            .into_any_element()
    }

    fn switch(&mut self, toggle: Toggle, cx: &mut Context<Self>) {
        let animated = self.animated();
        let view = &mut self.map_view;
        if view.only.is_some()
            && let Some(kinds) = view.kinds_of(toggle)
        {
            view.turn_more(toggle, &kinds, animated);
            return cx.notify();
        }
        if view.only.is_some() && view.is_on(toggle) && !view.is_shown(toggle) {
            // Not on the map: the player asks to see it, not to turn it off.
            view.only = None;
            return cx.notify();
        }
        view.moves.turn(toggle, !view.is_on(toggle), animated);
        let filters = &mut view.filters;
        match toggle {
            Toggle::Group(id) => return self.unfold_group(id, cx),
            Toggle::Materials(id) => return self.unfold_materials(id, cx),
            // They come by themselves.
            Toggle::Official | Toggle::Floor(_) => return,
            _ => {}
        }
        // The player goes back to choosing what shows.
        view.only = None;
        match toggle {
            Toggle::Group(_) | Toggle::Materials(_) | Toggle::Official | Toggle::Floor(_) => {}
            Toggle::Puzzles => {
                view.turn_puzzles(animated);
            }
            Toggle::Points(group) => view.turn_points(group, animated),
            Toggle::Trail => filters.trail ^= true,
            Toggle::Layer(layer) => match layer {
                Layer::Chests(kind) => filters.turn_kind(kind),
                Layer::Points(id) => {
                    filters.turn_point(id);
                    view.choose_again(id);
                    view.site.forget_failures();
                }
                Layer::Puzzle(kind) => filters.turn_puzzle(kind),
                // They go with the opened ones, or alone.
                Layer::Opened => {
                    filters.opened ^= true;
                    if filters.likely_opened != filters.opened {
                        filters.likely_opened = filters.opened;
                        view.moves.turn(
                            Toggle::Layer(Layer::LikelyOpened),
                            filters.opened,
                            animated,
                        );
                    }
                }
                Layer::LikelyOpened => filters.likely_opened ^= true,
                Layer::Unseen => filters.unseen ^= true,
                Layer::ClosedQuests => filters.closed_quests ^= true,
            },
        }
        self.keep_filters(cx);
    }

    fn keep_filters(&mut self, cx: &mut Context<Self>) {
        self.settings.map = self.map_view.filters.clone();
        self.save();
        cx.notify();
    }

    /// Asked once for each world, the first time it is shown.
    fn ask_spots(&mut self, cx: &mut Context<Self>) {
        // The same switch as the background, which comes from the same site.
        let map = self.map_view.map;
        let lang = self.settings.language;
        if self.map_view.lang.replace(lang) != Some(lang) {
            self.map_view.spots.clear();
            self.map_view.names.clear();
            self.map_view.site.notes.clear();
            self.map_view.routes.forget_names();
        }
        if !self.settings.images || self.map_view.spots.contains_key(&map.scene) {
            return;
        }
        self.map_view.spots.insert(map.scene, Spots::Asked);
        cx.spawn(async move |this, cx| {
            let asked = cx.background_executor().spawn(async move { map.ask(lang) });
            let found = asked.await;
            let _ = this.update(cx, |this, cx| {
                this.map_view.left = None;
                let spots = match found {
                    Ok(spots) => {
                        let animated = this.animated();
                        this.map_view.moves.turn(Toggle::Official, true, animated);
                        Spots::Found(spots.into())
                    }
                    Err(e) => {
                        eprintln!("no chests for the map: {e:#}");
                        Spots::Failed
                    }
                };
                this.map_view.spots.insert(map.scene, spots);
                cx.notify();
            });
        })
        .detach();
    }

    fn scene(
        &mut self,
        camera: Camera,
        marks: Vec<Mark>,
        trail: Drawn,
        route: Option<draw::Route>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Scene {
        let bounds = self.map_view.bounds.get();
        let mut tiles = Vec::new();
        let now = Instant::now();
        // Nothing is known of the window before the first frame.
        if bounds.size.width > px(0.) {
            let level = camera.level(window.scale_factor());
            // Not those that a flight only goes over.
            let end = self.map_view.moves.aim().unwrap_or(camera);
            for level in [camera.map.coarsest, end.level(window.scale_factor())] {
                for tile in end.tiles(level, bounds) {
                    let name = tile.name();
                    self.want(&name, cx);
                    self.map_view.picture(&name, now);
                }
            }
            // The coarser levels are under the others: they show until those are there.
            for under in (level..=camera.map.coarsest).rev() {
                for tile in camera.tiles(under, bounds) {
                    let name = tile.name();
                    if let Some(picture) = self.map_view.picture(&name, now) {
                        tiles.push((tile, picture));
                    }
                }
            }
        }
        let mut icons = HashMap::new();
        let oculi = ChestKind::OCULI.map(|(item, ..)| ChestKind::Oculus(item));
        for kind in ChestKind::ALL.into_iter().chain(oculi) {
            let (folder, name) = kind.image();
            let name = format!("{folder}/{name}");
            self.want(&name, cx);
            if let Some(picture) = self.map_view.picture(&name, now) {
                icons.insert(kind, picture);
            }
        }
        let labels = self.label_pictures(now, cx);
        let puzzles = self.puzzle_pictures(now, cx);
        let plans = self.plans(now, cx);
        let shade = self.shade(&plans);
        self.map_view.forget_old_ones(cx);
        let names = self.map_view.names(window);
        let player = self.map_view.on_map();
        Scene {
            names,
            shown: Vec::new(),
            camera,
            scale: window.scale_factor(),
            tiles,
            plans,
            shade,
            icons,
            labels,
            puzzles,
            gates: self.map_view.routes.gates.clone(),
            trail,
            route,
            marks,
            chosen: self.map_view.moves.card(),
            player: player.map(|p| Sign {
                at: camera.map.place(p.at()),
                facing: p.facing(),
            }),
        }
    }

    /// Reads a picture away from the window's thread, once it is on this computer.
    fn want(&mut self, name: &str, cx: &mut Context<Self>) {
        if self.map_view.pictures.contains_key(name) {
            return;
        }
        let damaged = damages(name);
        if !has_image(name) {
            return;
        }
        let name = name.to_owned();
        let decoding = Decoded {
            picture: None,
            used: Instant::now(),
        };
        self.map_view.pictures.insert(name.clone(), decoding);
        cx.spawn(async move |this, cx| {
            let read = {
                let name = name.clone();
                let edge = MAPS.iter().any(|map| name.starts_with(map.folder));
                let read = async move { images::decode(&read_image(&name)?, edge) };
                cx.background_executor().spawn(read).await
            };
            let _ = this.update(cx, |this, cx| {
                let pictures = &mut this.map_view.pictures;
                if let Some(frame) = read {
                    // The page may have been left since.
                    if let Some(decoded) = pictures.get_mut(&name) {
                        decoded.picture = Some(Arc::new(RenderImage::new([frame])));
                        cx.notify();
                    }
                } else if damages(&name) != damaged {
                    // To be downloaded, then read again.
                    pictures.remove(&name);
                    cx.notify();
                }
                // Any other unreadable one stays marked as being decoded: never asked again.
            });
        })
        .detach();
    }

    /// The page is left: its images are read again next time, in a few milliseconds.
    pub(super) fn close_map(&mut self, cx: &mut App) {
        self.map_view.only = None;
        self.map_view.site.forget_failures();
        self.map_view.routes.forget_failures();
        let names = &mut self.map_view.names;
        names.retain(|_, names| !matches!(names, names::Names::Failed));
        let spots = &mut self.map_view.spots;
        spots.retain(|_, spots| !matches!(spots, Spots::Failed));
        for picture in self.map_view.pictures.drain() {
            forget(picture.1, cx);
        }
        self.map_view.trail.close(cx);
        self.map_view.moves.leave();
    }

    fn map_area(&self, scene: Scene, model: &Model, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text().map;
        let kept = self.map_view.bounds.clone();
        let this = cx.weak_entity();
        let card = self.chosen_card(&scene.camera, scene.scale, model, cx);
        let author = self.map_view.routes.author();
        let rights: SharedString = match &scene.route {
            Some(_) if author.is_some() => {
                self.text().route_rights(author.unwrap_or_default()).into()
            }
            Some(route) if route.official => self.text().routes.rights.into(),
            _ => text.rights.into(),
        };
        let measure = move |bounds, _: &mut Window, cx: &mut App| {
            if kept.replace(bounds) != bounds {
                // The images in sight are not the same.
                let this = this.clone();
                cx.defer(move |cx| {
                    let _ = this.update(cx, |_, cx| cx.notify());
                });
            }
        };
        // Apart, for each to have its opacity.
        let scene = Rc::new(scene);
        let part = |part: fn(&Scene, Bounds<Pixels>, &mut Window, &mut App)| {
            let scene = scene.clone();
            let paint = move |bounds, (), window: &mut Window, cx: &mut App| {
                part(&scene, bounds, window, cx)
            };
            // A canvas ignores its own opacity.
            let canvas = canvas(|_, _, _| (), paint).size_full();
            div().absolute().size_full().child(canvas)
        };
        let trail = match self.map_view.only {
            Some(_) => 0.,
            None => self.map_view.light(Toggle::Trail).on,
        };
        // Those of the surface: not over a floor.
        let names = 1. - scene.shade / floors::SHADE;
        let parts = div()
            .absolute()
            .size_full()
            .child(part(Scene::paint_ground))
            .children(plan_layers(&scene))
            .child(part(Scene::paint_trail).opacity(trail))
            .child(part(Scene::paint_named).opacity(1. - 0.7 * names))
            .child(part(Scene::paint_marks))
            .child(part(Scene::paint_names).opacity(names))
            .child(part(Scene::paint_route).opacity(self.map_view.moves.path()))
            .child(part(Scene::paint_player));
        let warning = match self.map_view.spots.get(&self.map_view.map.scene) {
            _ if model.world.shared() => Some(text.co_op),
            _ if !self.settings.images => Some(text.no_images),
            Some(Spots::Failed) => Some(text.failed),
            _ => None,
        };
        let dragged = self.map_view.drag.is_some_and(|(_, moved)| moved > STILL);
        div()
            .id("map")
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .when(dragged, |this| this.cursor_grabbing())
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press_map))
            .on_mouse_move(cx.listener(Self::drag_map))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::release_map))
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.map_view.drag = None),
            )
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                let by = event.delta.pixel_delta(px(40.)).y.as_f32();
                this.zoom_map(2f32.powf(by / 120.), Some(event.position), cx);
                cx.stop_propagation();
            }))
            .child(canvas(measure, |_, (), _, _| ()).absolute().size_full())
            .child(parts)
            .child(self.map_top(model, cx))
            .child(self.beta())
            .children(self.floor_list(model, cx))
            .children(
                warning
                    .map(|warning| {
                        let warning = div().max_w(px(360.)).p_3().child(warning);
                        warning.text_color(theme::secondary()).into_any_element()
                    })
                    .or_else(|| self.explored_here(model))
                    .map(|corner| floating().left_4().bottom_4().child(corner)),
            )
            .children(card)
            .child(self.map_buttons(cx))
            .child(
                div()
                    .absolute()
                    .right(px(10.))
                    .bottom(px(6.))
                    .text_size(px(11.))
                    .text_color(theme::secondary())
                    .child(rights),
            )
    }

    fn press_map(&mut self, event: &MouseDownEvent, _: &mut Window, _: &mut Context<Self>) {
        self.map_view.drag = Some((event.position, 0.));
    }

    fn drag_map(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some((last, moved)) = self.map_view.drag else {
            return;
        };
        // Released outside the window.
        if event.pressed_button != Some(MouseButton::Left) {
            self.map_view.drag = None;
            return;
        }
        let by = event.position - last;
        let [x, y] = [by.x.as_f32(), by.y.as_f32()];
        let moved = moved + x.hypot(y);
        self.map_view.drag = Some((event.position, moved));
        if moved > STILL
            && let Some(camera) = &mut self.map_view.camera
        {
            camera.shift([-x / camera.zoom, -y / camera.zoom]);
            self.map_view.follow = false;
            self.map_view.moves.land();
            cx.notify();
        }
    }

    fn release_map(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        let drag = self.map_view.drag.take();
        cx.notify();
        let Some(camera) = self.map_view.camera else {
            return;
        };
        if drag.is_none_or(|(_, moved)| moved > STILL) {
            return;
        }
        let engine = self.engine.clone();
        let bounds = self.map_view.bounds.get();
        let scale = window.scale_factor();
        let reach = draw::reach(camera.zoom);
        if self.map_view.routes.open {
            let near = |at| {
                let away = camera.place(at, bounds, scale) - event.position;
                let away = away.x.as_f32().hypot(away.y.as_f32());
                (away <= reach).then_some(away)
            };
            let step = self.map_view.step_at(&engine.model(), near);
            if let Some(step) = step {
                self.choose_step(step, cx);
            }
            return;
        }
        let marks = self.map_view.marks(&engine.model());
        // The last ones are above.
        let under = marks.iter().rev().filter_map(|mark| {
            let away = camera.place(mark.at, bounds, scale) - event.position;
            let away = away.x.as_f32().hypot(away.y.as_f32());
            // Shown with its picture from any height.
            let reach = match mark.what {
                What::Place(..) | What::Puzzle(..) | What::Pile(..) => draw::reach(PICTURES_FROM),
                _ if mark.is_to_take() => draw::reach(PICTURES_FROM),
                What::Gate(..) => draw::gate_radius(camera.zoom),
                _ => reach,
            };
            (away <= reach).then_some((mark, away))
        });
        let nearest = under.min_by(|a, b| a.1.total_cmp(&b.1));
        let chosen = nearest.map(|(mark, _)| (mark.which, mark.at, &mark.what));
        if let Some((_, at, What::Place(_, 2..) | What::Puzzle(_, 2..) | What::Pile(..))) = chosen {
            let zoom = (camera.zoom * 2.).min(CLOSEST);
            self.map_view.follow = false;
            let to = Camera {
                centre: at,
                zoom,
                ..camera
            };
            let animated = self.animated();
            self.map_view.go(to, moves::FLIGHT, animated);
            return;
        }
        self.map_view.chosen = chosen.map(|(which, ..)| which);
    }

    /// `None`: around the middle, as with the buttons.
    fn zoom_map(&mut self, factor: f32, at: Option<Point<Pixels>>, cx: &mut Context<Self>) {
        let bounds = self.map_view.bounds.get();
        // The player stays in the middle when the map follows them.
        let at = at.filter(|_| !self.map_view.follow || self.map_view.on_map().is_none());
        let animated = self.animated();
        let view = &mut self.map_view;
        let Some(camera) = view.camera else {
            return;
        };
        // From where the last turn of the wheel leads.
        let end = view.moves.aim();
        let mut to = end.unwrap_or(camera);
        to.zoom(factor, at.unwrap_or(bounds.center()), bounds);
        // A touchpad already sends small steps.
        let small = end.is_none() && factor.log2().abs() < SMALL_STEP;
        view.go(to, moves::ZOOM, animated && !small);
        cx.notify();
    }

    fn map_buttons(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text().map;
        let view = &self.map_view;
        let here = view.player.is_some_and(|p| maps::of(p.to.scene).is_some());
        let following = view.follow && view.on_map().is_some();
        let button = |id, icon, tip: &'static str, active| {
            press(id, tip)
                .size(px(34.))
                .justify_center()
                .hover(|style| style.bg(theme::selected()))
                .child(Icon::new(icon).size(px(16.)).text_color(if active {
                    draw::player()
                } else {
                    theme::text()
                }))
                .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
        };
        floating()
            .right_4()
            .bottom(px(30.))
            .flex()
            .flex_col()
            .overflow_hidden()
            .when(here, |this| {
                this.child(
                    button("map-follow", IconName::LocateFixed, text.follow, following).on_click(
                        cx.listener(|this, _, _, cx| {
                            let animated = this.animated();
                            this.map_view.go_to_player(animated);
                            cx.notify();
                        }),
                    ),
                )
            })
            .child(
                button("map-in", IconName::Plus, text.zoom_in, false)
                    .on_click(cx.listener(|this, _, _, cx| this.zoom_map(1.6, None, cx))),
            )
            .child(
                button("map-out", IconName::Minus, text.zoom_out, false)
                    .on_click(cx.listener(|this, _, _, cx| this.zoom_map(1. / 1.6, None, cx))),
            )
    }

    fn world_menu(&self, model: &Model, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let text = self.text().map;
        let numbers = self.text();
        let left = MAPS.each_ref().map(|map| {
            let count = self.map_view.left_elsewhere(map, model);
            (count > 0).then(|| SharedString::from(numbers.number(count as f64)))
        });
        let elsewhere = left.iter().any(Option::is_some);
        let stats = cx.entity();
        let shown = self.map_view.map;
        Button::new("map-world")
            .quiet()
            .label(text.world(shown))
            .when(elsewhere, |button| button.tooltip(text.left_elsewhere))
            .dropdown_caret(true)
            .dropdown_menu(move |menu, _, _| {
                let worlds = MAPS.iter().zip(left.clone());
                worlds.fold(menu, |menu, (map, left)| {
                    let stats = stats.clone();
                    let name = text.world(map);
                    let spoken = match &left {
                        Some(left) => format!("{name}, {}: {left}", text.nearest),
                        None => name.to_owned(),
                    };
                    let row = move |_: &mut Window, _: &mut App| {
                        h_flex()
                            .w_full()
                            .gap_4()
                            .justify_between()
                            .child(name)
                            .children(left.clone().map(side::yellow_number))
                    };
                    menu.item(
                        PopupMenuItem::element(row)
                            .accessibility_label(spoken)
                            .checked(map == shown)
                            .on_click(move |_, _, cx| {
                                stats.update(cx, |this, cx| this.change_world(map, cx));
                            }),
                    )
                })
            })
    }

    fn map_top(&self, model: &Model, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .absolute()
            .top_4()
            .left_4()
            // Not under the label of the right corner.
            .right(px(230.))
            .flex_wrap()
            .items_stretch()
            .gap_2()
            .child(self.where_am_i(model, cx))
            .children(self.only_label(cx))
    }

    fn where_am_i(&self, model: &Model, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text().map;
        let zone = model.place.as_ref().map(|place| place.details.clone());
        let (color, label, detail) = match self.map_view.player {
            Some(_) if self.map_view.on_map().is_some() => {
                let detail = self.floor_name().or(zone);
                (draw::player(), text.here, detail)
            }
            Some(_) => (theme::muted(), text.elsewhere, None),
            None => (theme::muted(), text.not_playing, None),
        };
        floating().relative().pl_1().pr_3().py_1().child(
            h_flex()
                .gap_2()
                .child(self.world_menu(model, cx))
                .child(dot(color))
                .child(label)
                .children(detail.map(|zone| div().text_color(theme::muted()).child(zone))),
        )
    }

    /// The points of the map come from several places, and can be wrong.
    fn beta(&self) -> impl IntoElement {
        let text = self.text().map;
        // The label is as far from the left as from the top, in corners with the same centre.
        const AROUND: f32 = 4.;
        const ROUND: f32 = 4.;
        let frame = floating().top_4().right_4().p(px(AROUND)).pr(px(10.));
        frame.rounded(px(ROUND + AROUND + 1.)).child(
            h_flex()
                .gap_2()
                .text_size(px(12.))
                .child(
                    h_flex()
                        .h(px(20.))
                        .px(px(6.))
                        .rounded(px(ROUND))
                        .text_size(px(11.))
                        .text_color(theme::accent())
                        .bg(theme::accent().opacity(0.14))
                        .child(text.beta),
                )
                .child(
                    press("map-report", text.report)
                        .text_color(theme::secondary())
                        .hover(|style| style.underline())
                        .on_click(|_, _, cx| settings::open_report(cx))
                        .child(text.report),
                ),
        )
    }
}

fn floating() -> Div {
    div()
        .absolute()
        .rounded(px(8.))
        .border_1()
        .border_color(theme::border())
        .bg(theme::background())
        .shadow_lg()
        // A click here is never for the map behind.
        .block_mouse_except_scroll()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use aaru_core::map::MAPS;
    use aaru_core::map::world::Player;
    use gpui_kit::{Bounds, Pixels, point, px, size};

    use super::camera::{Camera, Tile, farthest};
    use super::state::MapView;
    use super::{AROUND, CLOSEST};

    fn window() -> Bounds<Pixels> {
        Bounds::new(point(px(100.), px(50.)), size(px(800.), px(600.)))
    }

    #[test]
    fn zooming_keeps_what_is_under_the_mouse() {
        let mut camera = Camera {
            map: &MAPS[0],
            centre: [15000., 12000.],
            zoom: 0.5,
        };
        let mouse = point(px(200.), px(500.));
        let before = camera.under(mouse, window());
        camera.zoom(2., mouse, window());
        assert!(MAPS[0].distance(before, camera.under(mouse, window())) < 0.1);
        let back = camera.place(before, window(), 1.);
        assert!((back.x - mouse.x).abs() <= px(1.) && (back.y - mouse.y).abs() <= px(1.));
        camera.zoom(1000., mouse, window());
        assert_eq!(camera.zoom, CLOSEST);
    }

    #[test]
    fn everything_moves_together() {
        let marks = [[15010.3, 12020.8], [14980.1, 11990.6], [15200.7, 12100.2]];
        let from = |step: u16| {
            let camera = Camera {
                map: &MAPS[0],
                centre: [15000. + f32::from(step) * 0.13, 12000.],
                zoom: 0.6,
            };
            let first = camera.place(marks[0], window(), 1.25);
            marks.map(|mark| {
                let away = camera.place(mark, window(), 1.25) - first;
                [away.x, away.y].map(|v| (v.as_f32() * 1.25).round())
            })
        };
        assert!((1..200).all(|step| from(step) == from(0)));
    }

    #[test]
    fn the_arrow_turns_little_by_little() {
        let mut view = MapView::default();
        let player = |facing| Player {
            scene: 3,
            at: [0.; 3],
            facing,
        };
        view.follow_player(Some(player(350.)), true);
        view.follow_player(Some(player(20.)), true);
        let glide = view.player.as_mut().unwrap();
        // Through the north, not the long way round.
        assert!((349. ..360.).contains(&glide.facing()));
        glide.since -= Duration::from_secs(5);
        assert!((glide.facing() - 380.).abs() < 0.1);
    }

    #[test]
    fn shows_several_points_at_once() {
        let around = |points: &[[f32; 2]]| Camera::around(&MAPS[0], points, window());
        assert!(around(&[]).is_none());
        let points = [[12000., 9000.], [15000., 10000.], [13000., 12000.]];
        let camera = around(&points).unwrap();
        assert!(
            points
                .iter()
                .all(|at| window().contains(&camera.place(*at, window(), 1.)))
        );
        // Neither too close to points side by side, nor farther than the whole map.
        assert_eq!(around(&[[10., 10.], [11., 10.]]).unwrap().zoom, AROUND);
        assert_eq!(
            around(&[[0., 0.], [36000., 32000.]]).unwrap().zoom,
            farthest(&MAPS[0])
        );
    }

    #[test]
    fn stays_zoomed_out_while_following() {
        let mut view = MapView::default();
        assert_eq!(view.look().zoom, farthest(&MAPS[0]));
        let player = Player {
            scene: 3,
            at: [1324., 497., 5888.],
            facing: 0.,
        };
        view.follow_player(Some(player), false);
        assert!(view.look().zoom > farthest(&MAPS[0]));
        view.camera = view.camera.map(|c| Camera {
            zoom: farthest(&MAPS[0]),
            ..c
        });
        assert_eq!(view.look().zoom, farthest(&MAPS[0]));
    }

    #[test]
    fn changes_world_with_the_player() {
        let mut view = MapView::default();
        let mut arrive = |scene| {
            let player = Player {
                scene,
                at: [0.; 3],
                facing: 0.,
            };
            view.follow_player(Some(player), true);
            view.look();
            let shown = view.map.scene;
            // The player then looks at Teyvat by hand.
            view.show(&MAPS[0]);
            view.follow = false;
            shown
        };
        assert_eq!(arrive(103), 103);
        // Moving inside this world changes nothing to what was chosen.
        assert_eq!(arrive(103), 3);
        assert_eq!(arrive(102), 102);
        // A domain.
        assert_eq!(arrive(20001), 3);
    }

    #[test]
    fn asks_for_the_images_in_sight_only() {
        let camera = |centre, zoom| Camera {
            map: &MAPS[0],
            centre,
            zoom,
        };
        let close = camera([15000., 12000.], 1.);
        assert_eq!((close.level(1.), close.level(2.)), (0, 0));
        // 800 by 600 metres.
        assert!((12..=20).contains(&close.tiles(0, window()).len()));
        let far = camera([0., 0.], farthest(&MAPS[0]));
        assert_eq!(far.level(1.), 4);
        // Never outside the map.
        let tiles = far.tiles(4, window());
        assert!(tiles.iter().all(|t| t.x < 9 && t.y < 8));
        assert!(tiles.contains(&Tile {
            map: MAPS[0].folder,
            level: 4,
            x: 0,
            y: 0
        }));
    }
}
