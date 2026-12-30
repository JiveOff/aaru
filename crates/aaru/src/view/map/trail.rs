//! Where the player went, over the map: which part of it to show, and its images.
//!
//! The walks known when the images were made are on them. The few that came since, and the
//! one going on, are drawn as shapes above.

use aaru_core::map::trail::{self, Stretch};
use chrono::{Days, NaiveTime};

use super::*;
use crate::accounts;
use ink::Lines;

/// Stretches drawn as shapes before the images are made again.
const LIVE: usize = 12;
/// The most detailed level: the closest zoom shows it at its size on most screens.
const FINEST: i32 = -2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Period {
    /// The last one, while the game is closed.
    Session,
    Today,
    Week,
    Month,
    Always,
}

impl Period {
    pub const ALL: [Self; 5] = [
        Self::Session,
        Self::Today,
        Self::Week,
        Self::Month,
        Self::Always,
    ];

    /// The first moment to show, in Unix milliseconds. `last` is the start of the last
    /// session, in seconds.
    fn start(self, last: i64, today: NaiveDate) -> i64 {
        let days = match self {
            Self::Session => return last.saturating_mul(1000),
            Self::Today => 0,
            Self::Week => 6,
            Self::Month => 29,
            Self::Always => return i64::MIN,
        };
        let start = (today - Days::new(days)).and_time(NaiveTime::MIN);
        let start = start.and_local_timezone(Local).earliest();
        start.map_or(i64::MIN, |start| start.timestamp_millis())
    }
}

/// Account, and version of the trail.
type Source = (Option<u64>, u64);

/// What to show.
#[derive(Clone, Copy, PartialEq)]
struct Wanted {
    source: Source,
    scene: u64,
    period: Period,
    /// The one being played, in Unix seconds; 0 when nothing was walked since Aaru was
    /// opened.
    session: i64,
    today: NaiveDate,
}

/// The walks on the images.
struct Batch {
    /// Never the same for two of them.
    number: u64,
    wanted: Wanted,
    start: i64,
    /// How many of the stretches of this launch it has.
    live: usize,
    /// In metres.
    length: f32,
    lines: Vec<Lines>,
}

impl Batch {
    fn new(number: u64, wanted: Wanted, saved: &[Stretch], done: &[Stretch]) -> Self {
        let all = || saved.iter().chain(done);
        let last = all().map(|s| s.session).max().unwrap_or_default();
        let start = wanted.period.start(last.max(wanted.session), wanted.today);
        let shown = all().filter(|s| s.scene == wanted.scene && s.to >= start);
        let shown: Vec<&Stretch> = shown.collect();
        Self {
            number,
            wanted,
            start,
            live: done.len(),
            length: shown.iter().map(|s| s.length()).sum(),
            lines: maps::of(wanted.scene).map_or_else(Vec::new, |map| Lines::all(map, &shown)),
        }
    }
}

/// An image of a batch.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Square {
    batch: u64,
    level: i32,
    at: [i32; 2],
}

enum Image {
    /// Given up if it is dropped.
    Drawing(#[expect(dead_code, reason = "held to go on")] gpui_kit::Task<()>),
    /// `None` when nothing goes through it.
    Drawn(Option<Picture>),
}

/// A batch at a level, for a screen with this many pixels for a unit of GPUI.
#[derive(Clone)]
struct Layer {
    batch: Arc<Batch>,
    level: i32,
    scale: f32,
}

impl Layer {
    fn new(batch: Arc<Batch>, camera: &Camera, scale: f32) -> Self {
        let coarsest = camera.map.coarsest as f32;
        let level = (1. / (camera.zoom * scale)).log2().round();
        Self {
            batch,
            level: level.clamp(FINEST as f32, coarsest) as i32,
            scale,
        }
    }

    fn is(&self, other: &Self) -> bool {
        (self.batch.number, self.level, self.scale)
            == (other.batch.number, other.level, other.scale)
    }

    fn in_sight(&self, camera: &Camera, bounds: Bounds<Pixels>) -> Vec<Square> {
        let side = maps::TILE * 2f32.powi(self.level);
        let first = camera.under(bounds.origin, bounds);
        let last = camera.under(bounds.bottom_right(), bounds);
        let range = |axis: usize| {
            let size = camera.map.size[axis];
            let from = (first[axis].clamp(0., size) / side) as i32;
            from..(last[axis].clamp(0., size) / side).ceil() as i32
        };
        let row = |y| {
            range(0).map(move |x| Square {
                batch: self.batch.number,
                level: self.level,
                at: [x, y],
            })
        };
        range(1).flat_map(row).collect()
    }
}

pub(super) struct TrailView {
    pub period: Period,
    /// The user asked to erase it all, and has not confirmed yet.
    pub erasing: bool,
    pub failed: bool,
    /// What was in the file. `None` while it is being read.
    saved: Option<(Source, Option<Arc<[Stretch]>>)>,
    /// The batch being made.
    making: Option<(Wanted, gpui_kit::Task<()>)>,
    batch: Option<Arc<Batch>>,
    batches: u64,
    /// The images shown: those of the last batch or of the right level once they are all
    /// there, the ones before until then.
    front: Option<Layer>,
    images: HashMap<Square, Image>,
    /// In metres, of what is shown.
    length: f32,
}

impl Default for TrailView {
    fn default() -> Self {
        Self {
            period: Period::Session,
            erasing: false,
            failed: false,
            saved: None,
            making: None,
            batch: None,
            batches: 0,
            front: None,
            images: HashMap::new(),
            length: 0.,
        }
    }
}

impl TrailView {
    /// Gives everything back: the file is read again next time.
    pub fn close(&mut self, cx: &mut App) {
        for (_, image) in self.images.drain() {
            forget(image, cx);
        }
        *self = Self {
            period: self.period,
            batches: self.batches,
            ..Self::default()
        };
    }

    /// The images are all drawn, or there is nothing to draw.
    fn is_ready(&self, squares: &[Square]) -> bool {
        let drawn = |square| matches!(self.images.get(square), Some(Image::Drawn(_)));
        squares.iter().all(drawn)
    }
}

/// Also leaves the memory of the graphics card.
fn forget(image: Image, cx: &mut App) {
    if let Image::Drawn(Some(picture)) = image {
        cx.drop_image(picture, None);
    }
}

/// What to draw for this frame.
#[derive(Default)]
pub(super) struct Drawn {
    images: Vec<(Square, Picture)>,
    /// Since the images were made, then the stretch being walked, up to the player's marker.
    live: Vec<Vec<[f32; 2]>>,
}

impl Stats {
    pub(super) fn trail(
        &mut self,
        camera: &Camera,
        model: &Model,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Drawn {
        // Until it has faded.
        let on = self.map_view.light(Toggle::Trail).on > 0. && !self.map_view.routes.open;
        // Where the camera goes: the images of the levels on its way would never be seen.
        let camera = &self.map_view.moves.aim().unwrap_or(*camera);
        let view = &mut self.map_view.trail;
        if !on {
            if view.saved.is_some() {
                view.close(cx);
            }
            return Drawn::default();
        }
        let done = model.trail.done();
        let wanted = Wanted {
            source: (model.uid, model.trail.version),
            scene: camera.map.scene,
            period: view.period,
            session: model.trail.session(),
            today: Local::now().date_naive(),
        };
        self.read_trail(wanted.source, model, cx);
        self.gather(wanted, done, cx);
        let images = self.trail_images(camera, wanted, window.scale_factor(), cx);

        let view = &mut self.map_view;
        let front = view.trail.front.as_ref().map(|front| &front.batch);
        let start = front.map_or(i64::MAX, |batch| batch.start);
        let new = done.iter().skip(front.map_or(0, |batch| batch.live));
        let new = new.filter(|s| s.scene == wanted.scene && s.to >= start);
        view.trail.length =
            front.map_or(0., |batch| batch.length) + new.clone().map(Stretch::length).sum::<f32>();
        let mut live: Vec<Vec<[f32; 2]>> =
            new.map(|s| ink::on_map(camera.map, s).collect()).collect();
        live.extend(view.walking(model));
        Drawn { images, live }
    }

    /// What was walked before Aaru was opened, once for each account.
    fn read_trail(&mut self, source: Source, model: &Model, cx: &mut Context<Self>) {
        let view = &mut self.map_view.trail;
        if view.saved.as_ref().is_some_and(|(of, _)| *of == source) {
            return;
        }
        // Nothing of another account, nor what was erased.
        view.close(cx);
        let path = accounts::file(source.0, accounts::TRAIL).filter(|_| model.persistent);
        let Some(path) = path else {
            view.saved = Some((source, Some(Arc::default())));
            return;
        };
        view.saved = Some((source, None));
        // The file also has those of this launch.
        let since = model.trail.done().first().map_or(i64::MAX, |s| s.from);
        cx.spawn(async move |this, cx| {
            let read = async move {
                let mut saved = trail::load(&path);
                saved.retain(|stretch| stretch.from < since);
                saved
            };
            let saved = cx.background_executor().spawn(read).await;
            let _ = this.update(cx, |this, cx| {
                if let Some((of, known)) = &mut this.map_view.trail.saved
                    && *of == source
                {
                    *known = Some(saved.into());
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Makes another batch when the last one is not what is wanted, or is too old.
    fn gather(&mut self, wanted: Wanted, done: &[Stretch], cx: &mut Context<Self>) {
        let view = &mut self.map_view.trail;
        let Some((_, Some(saved))) = &view.saved else {
            return;
        };
        let right = view.batch.as_ref().is_some_and(|batch| {
            batch.wanted == wanted && done.len().saturating_sub(batch.live) <= LIVE
        });
        if right {
            view.making = None;
        }
        let coming = view.making.as_ref().is_some_and(|(of, _)| *of == wanted);
        if right || coming {
            return;
        }
        view.batches += 1;
        let (number, saved, done) = (view.batches, saved.clone(), done.to_vec());
        let making = cx.spawn(async move |this, cx| {
            let make = async move { Batch::new(number, wanted, &saved, &done) };
            let batch = cx.background_executor().spawn(make).await;
            let _ = this.update(cx, |this, cx| {
                let view = &mut this.map_view.trail;
                view.batch = Some(Arc::new(batch));
                view.making = None;
                cx.notify();
            });
        });
        view.making = Some((wanted, making));
    }

    /// Asks for the images in sight that are missing, and gives those to paint.
    fn trail_images(
        &mut self,
        camera: &Camera,
        wanted: Wanted,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> Vec<(Square, Picture)> {
        let bounds = self.map_view.bounds.get();
        let view = &mut self.map_view.trail;
        let same = |layer: &Layer| layer.batch.wanted.scene == wanted.scene;
        view.front = view.front.take().filter(same);
        let back = view
            .batch
            .clone()
            .filter(|b| b.wanted.scene == wanted.scene);
        let mut kept = Vec::new();
        // Nothing is known of the window before the first frame.
        if let Some(batch) = back.filter(|_| bounds.size.width > px(0.)) {
            let back = Layer::new(batch, camera, scale);
            kept = back.in_sight(camera, bounds);
            for square in &kept {
                let layer = &back;
                view.images
                    .entry(*square)
                    .or_insert_with(|| Image::Drawing(ask_image(*square, layer, cx)));
            }
            if view.is_ready(&kept) || view.front.is_none() {
                view.front = Some(back);
            } else if let Some(front) = view.front.as_ref().filter(|front| !front.is(&back)) {
                kept.extend(front.in_sight(camera, bounds));
            }
        }
        // Those that a flight leaves are still in sight.
        let flying = self.map_view.moves.aim().is_some();
        let old = view
            .images
            .extract_if(|square, _| !flying && !kept.contains(square));
        for (_, image) in old {
            forget(image, cx);
        }
        let Some(front) = &view.front else {
            return Vec::new();
        };
        let shown = view.images.iter().filter_map(|(square, image)| {
            let of_front = (square.batch, square.level) == (front.batch.number, front.level);
            match image {
                Image::Drawn(Some(picture)) if of_front => Some((*square, picture.clone())),
                _ => None,
            }
        });
        shown.collect()
    }

    pub(super) fn trail_rows(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let text = self.text().map;
        let view = &self.map_view.trail;
        let on = self.map_view.filters.trail;
        let far = (on && view.length > 0.).then(|| self.text().distance(view.length));
        let periods = Period::ALL.map(|period| {
            chip(text.period(period as usize), view.period == period).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.map_view.trail.period = period;
                    cx.notify();
                },
            ))
        });
        v_flex()
            .flex_shrink_0()
            .child(menu_heading(text.trails))
            .child(self.filter_row(
                "map-trail",
                Toggle::Trail,
                menu_icon(IconName::Route),
                text.trail,
                far,
                cx,
            ))
            .when(on, |this| {
                let line = h_flex().flex_wrap().px_1().pt_1().children(periods);
                let ask = (!view.erasing).then(|| self.erase_button(cx));
                this.child(line.children(ask)).children(self.erase_row(cx))
            })
            .when(!self.settings.trails, |this| {
                this.child(small(text.trail_off).px_2().pt_1())
            })
    }

    /// After the periods.
    fn erase_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let ask = Button::new("erase-trail").label(self.text().map.erase);
        div()
            .ml_1()
            .child(ask.framed().on_click(cx.listener(|this, _, _, cx| {
                this.map_view.trail.erasing = true;
                cx.notify();
            })))
    }

    /// Asks again, or says that it failed.
    fn erase_row(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let text = self.text().map;
        let view = &self.map_view.trail;
        let button = |id, label| Button::new(id).label(label);
        let row = h_flex().px_1().py_1().gap_2();
        if !view.erasing {
            return view.failed.then(|| row.child(small(text.not_erased)));
        }
        // Not under the mouse, for a double click to change nothing.
        let keep = button("keep-trail", self.text().tools.cancel).framed();
        let erase = button("erase-trail-now", text.erase_now).risky();
        let row = row
            .child(keep.on_click(cx.listener(|this, _, _, cx| {
                this.map_view.trail.erasing = false;
                cx.notify();
            })))
            .child(erase.on_click(cx.listener(|this, _, _, cx| {
                let erased = this.engine.model().erase_trail();
                let view = &mut this.map_view.trail;
                view.erasing = false;
                view.failed = erased.is_err();
                cx.notify();
            })));
        Some(row)
    }
}

impl MapView {
    /// The stretch being walked, on the map shown.
    fn walking(&self, model: &Model) -> Option<Vec<[f32; 2]>> {
        let (scene, path) = model.trail.current()?;
        let map = self.map;
        if scene != map.scene {
            return None;
        }
        let place = |at: [f32; 2]| map.place([at[0], 0., at[1]]);
        let mut path: Vec<[f32; 2]> = path.into_iter().map(place).collect();
        // The marker is still on its way to the last position.
        if let Some(player) = self.on_map() {
            if path.len() > 1 {
                path.pop();
            }
            path.push(self.map.place(player.at()));
        }
        Some(path)
    }
}

fn ask_image(square: Square, layer: &Layer, cx: &Context<Stats>) -> gpui_kit::Task<()> {
    let Layer { batch, scale, .. } = layer.clone();
    cx.spawn(async move |this, cx| {
        let draw = async move {
            let (level, at) = (square.level, square.at);
            let pixels = ink::draw(&batch.lines, level, at, scale, draw::player())?;
            images::drawn(ink::SIDE, pixels)
        };
        let drawn = cx.background_executor().spawn(draw).await;
        let _ = this.update(cx, |this, cx| {
            // Out of sight since.
            if let Some(image) = this.map_view.trail.images.get_mut(&square) {
                let picture = drawn.map(|frame| Arc::new(RenderImage::new([frame])));
                *image = Image::Drawn(picture);
                cx.notify();
            }
        });
    })
}

fn stroke(width: f32) -> PathBuilder {
    PathBuilder::default().with_style(PathStyle::Stroke(StrokeOptions {
        line_width: width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..StrokeOptions::default()
    }))
}

impl Drawn {
    pub(super) fn paint(
        &self,
        camera: &Camera,
        scale: f32,
        bounds: Bounds<Pixels>,
        window: &mut Window,
    ) {
        for (square, picture) in &self.images {
            let side = maps::TILE * 2f32.powi(square.level);
            let corner = |by: i32| {
                let at = square.at.map(|n| (n + by) as f32 * side);
                camera.place(at, bounds, scale)
            };
            let place = Bounds::from_corners(corner(0), corner(1));
            // Their border is outside.
            let whole = place.dilate(place.size.width / maps::TILE);
            let picture = picture.clone();
            let _ = window.paint_image(place, whole, Corners::default(), picture, 0, false);
        }
        self.paint_live(camera, scale, bounds, window);
    }

    fn paint_live(&self, camera: &Camera, scale: f32, bounds: Bounds<Pixels>, window: &mut Window) {
        let level = -(camera.zoom * scale).log2().round() as i32;
        let (width, edge) = ink::thickness(level, scale);
        let (width, edge) = (width / scale, edge / scale);
        // All the edges first: a line must not cut another one.
        for (width, color) in [
            (width + 2. * edge, black().opacity(0.45)),
            (width, draw::player()),
        ] {
            let mut shape = stroke(width);
            for path in &self.live {
                let mut path = path.iter().map(|at| camera.place(*at, bounds, scale));
                if let Some(start) = path.next() {
                    shape.move_to(start);
                    path.for_each(|at| shape.line_to(at));
                }
            }
            if let Ok(shape) = shape.build() {
                window.paint_path(shape, color);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use aaru_core::map::MAPS;
    use aaru_core::map::trail::Trail;
    use aaru_core::map::world::Player;
    use chrono::Local;
    use gpui_kit::{Bounds, point, px, size};

    use super::{Batch, CLOSEST, Camera, Layer, Period, Wanted, farthest};

    const DAY: i64 = 86_400_000;

    /// 1 km straight ahead, that started this long ago.
    fn walk(trail: &mut Trail, ago: i64) {
        let start = Local::now().timestamp_millis() - ago;
        for step in 0..=400u16 {
            let player = Player {
                scene: 3,
                at: [f32::from(step) * 2.5, 200., 40.],
                facing: 0.,
            };
            trail.follow(start + i64::from(step) * 500, start / 1000, Some(player));
        }
        trail.cut();
    }

    #[test]
    fn shows_the_period_chosen() {
        let mut trail = Trail::default();
        for ago in [200 * DAY, 20 * DAY, 3 * DAY, 2 * DAY] {
            walk(&mut trail, ago);
        }
        // The first two walks come from the file.
        let (saved, done) = trail.done().split_at(trail.done().len() / 2);
        let length = |period, scene| {
            let wanted = Wanted {
                source: (None, 0),
                scene,
                period,
                session: 0,
                today: Local::now().date_naive(),
            };
            let batch = Batch::new(1, wanted, saved, done);
            (batch.length / 1000.).round()
        };
        assert_eq!(length(Period::Session, 3), 1.);
        assert_eq!(length(Period::Today, 3), 0.);
        assert_eq!(length(Period::Week, 3), 2.);
        assert_eq!(length(Period::Month, 3), 3.);
        assert_eq!(length(Period::Always, 3), 4.);
        assert_eq!(length(Period::Always, 5), 0.);
    }

    #[test]
    fn asks_for_the_images_in_sight_at_their_size() {
        let bounds = Bounds::new(point(px(0.), px(0.)), size(px(1000.), px(600.)));
        let batch = |scene| {
            let wanted = Wanted {
                source: (None, 0),
                scene,
                period: Period::Always,
                session: 0,
                today: Local::now().date_naive(),
            };
            Arc::new(Batch::new(1, wanted, &[], &[]))
        };
        for map in &MAPS {
            for zoom in [farthest(map), 0.1, 0.6, CLOSEST] {
                let camera = Camera {
                    map,
                    centre: map.size.map(|side| side / 2.),
                    zoom,
                };
                let layer = Layer::new(batch(map.scene), &camera, 1.);
                let count = layer.in_sight(&camera, bounds).len();
                assert!((1..=60).contains(&count), "{count} at {zoom}");
            }
        }
    }
}
