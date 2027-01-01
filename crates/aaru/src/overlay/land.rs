//! The official map behind the radar and the guide: a round or square piece of it.

use std::fmt::Write as _;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use aaru_core::map::floors::Floor;
use aaru_core::map::{Map, TILE};
use aaru_core::online::images;
use gpui_kit::{
    App, Bounds, Canvas, Corners, Global, Pixels, RenderImage, Styled as _, Window, canvas, point,
    px, size,
};

use super::node::Child;
use crate::assets::{damages, has_image, read_image};

/// Images side by side in the piece drawn over the game: the one in the middle is where the
/// middle of the piece is, and each is at least as large as half of it.
const ACROSS: usize = 3;
const SIDE: usize = TILE as usize;
/// One over the game, one in the settings, and those they leave.
const KEPT: usize = 4;
/// To look again for the images that were not there.
const AGAIN: Duration = Duration::from_secs(1);

pub struct Land {
    pub map: &'static Map,
    /// In pixels of the map.
    pub centre: [f32; 2],
    /// Pixels of the screen for one of the map.
    pub zoom: f32,
    pub side: Pixels,
    pub radius: Pixels,
    pub plan: Option<Arc<Plan>>,
}

#[derive(Debug, PartialEq)]
pub struct Plan {
    /// For `images`.
    pub image: String,
    /// Its left, top, right and bottom on the map.
    pub area: [f32; 4],
}

impl Plan {
    pub fn of(floor: &Floor) -> Arc<Self> {
        Arc::new(Self {
            image: floor.image.clone(),
            area: floor.area,
        })
    }
}

/// What the plan of a floor leaves of the light of the map.
const SHADE: f32 = 0.34;
/// In `Piece::there`, after the images.
const PLAN: u16 = 1 << (ACROSS * ACROSS);

/// The images that it needs: the place of the first one, on the map.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Grid {
    folder: &'static str,
    level: u32,
    first: [i32; 2],
}

impl Grid {
    fn names(self) -> impl Iterator<Item = (usize, usize, Option<String>)> {
        (0..ACROSS * ACROSS).map(move |i| {
            let (column, row) = (i % ACROSS, i / ACROSS);
            let x = u32::try_from(self.first[0] + column as i32);
            let y = u32::try_from(self.first[1] + row as i32);
            let name = x.ok().zip(y.ok());
            let name = name.map(|(x, y)| format!("{}-{x}-{y}", self.level));
            (column, row, name)
        })
    }

    /// Side of an image, in pixels of the map.
    fn side(self) -> f32 {
        TILE * 2f32.powi(self.level as i32)
    }

    fn there(self, plan: Option<&Plan>) -> u16 {
        let plan = plan.is_some_and(|plan| has_image(&plan.image));
        self.tiles_there() | if plan { PLAN } else { 0 }
    }

    /// Which images are there. The others are asked for.
    fn tiles_there(self) -> u16 {
        let names = self.names().enumerate();
        let there = names.filter(|(_, (.., name))| {
            let name = name.as_ref();
            name.is_some_and(|name| has_image(&format!("{}/{name}", self.folder)))
        });
        there.map(|(i, _)| 1 << i).sum()
    }

    fn damages(self, plan: Option<&Plan>) -> usize {
        let names = self.names().filter_map(|(.., name)| name);
        let tiles = names.map(|name| damages(&format!("{}/{name}", self.folder)));
        tiles.sum::<usize>() + plan.map_or(0, |plan| damages(&plan.image))
    }

    fn compose(self, plan: Option<&Plan>) -> Option<RenderImage> {
        let across = SIDE * ACROSS;
        let mut pixels = vec![0; across * across * 4];
        for (column, row, name) in self.names() {
            let name = name.map(|name| format!("{}/{name}", self.folder));
            let name = name.filter(|name| has_image(name));
            let image = name.and_then(|name| images::decode(&read_image(&name)?, false));
            let Some(image) = image else { continue };
            let image = image.buffer();
            let width = image.width() as usize * 4;
            for (y, line) in image.as_raw().chunks_exact(width).take(SIDE).enumerate() {
                let line = &line[..width.min(SIDE * 4)];
                let start = ((row * SIDE + y) * across + column * SIDE) * 4;
                pixels[start..start + line.len()].copy_from_slice(line);
            }
        }
        let picture = plan.filter(|plan| has_image(&plan.image));
        let picture = picture.and_then(|plan| Some((plan, opened(&plan.image)?)));
        if let Some((plan, picture)) = picture {
            self.lay(plan.area, picture.buffer(), &mut pixels);
        }
        images::drawn(across as u32, pixels).map(|frame| RenderImage::new([frame]))
    }
}

impl Grid {
    /// The plan over the darkened map. `area`: as in `Plan`.
    fn lay(self, area: [f32; 4], picture: &images::RgbaImage, pixels: &mut [u8]) {
        let across = SIDE * ACROSS;
        let step = self.side() / TILE;
        let [left, top, right, bottom] = area;
        let scale = [
            picture.width() as f32 / (right - left),
            picture.height() as f32 / (bottom - top),
        ];
        // From afar, a pixel here stands for several of the plan.
        let count = (step * scale[0]).round().clamp(1., 4.) as usize;
        for (i, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            for value in &mut pixel[..3] {
                *value = (f32::from(*value) * SHADE) as u8;
            }
            let at = |axis: usize, place: usize, part: usize| {
                let part = (part as f32 + 0.5) / count as f32;
                let first = self.first[axis] as f32 * self.side();
                let from = first + (place as f32 + part) * step - area[axis];
                (from * scale[axis]).floor()
            };
            let mut sum = [0.; 4];
            for part in 0..count * count {
                let x = at(0, i % across, part % count);
                let y = at(1, i / across, part / count);
                if x < 0. || y < 0. {
                    continue;
                }
                let Some(found) = picture.get_pixel_checked(x as u32, y as u32) else {
                    continue;
                };
                let alpha = f32::from(found.0[3]) / 255.;
                for (sum, value) in sum.iter_mut().zip(&found.0[..3]) {
                    *sum += f32::from(*value) * alpha;
                }
                sum[3] += alpha;
            }
            let parts = (count * count) as f32;
            let clear = 1. - sum[3] / parts;
            for (value, sum) in pixel.iter_mut().zip(&sum[..3]) {
                *value = (f32::from(*value) * clear + sum / parts) as u8;
            }
            pixel[3] = pixel[3].max((255. * (1. - clear)) as u8);
        }
    }
}

/// The last plan read: the next piece often needs the same.
fn opened(name: &str) -> Option<Arc<images::Frame>> {
    static LAST: Mutex<Option<(String, Arc<images::Frame>)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    if last.as_ref().is_none_or(|(known, _)| known != name) {
        *last = None;
        let plan = images::decode(&read_image(name)?, false)?;
        *last = Some((name.to_owned(), Arc::new(plan)));
    }
    last.as_ref().map(|(_, plan)| plan.clone())
}

impl Land {
    fn grid(&self) -> Grid {
        let half = f32::from(self.side) / 2.;
        let levels = 0..self.map.coarsest;
        let mut wide = levels.filter(|level| TILE * 2f32.powi(*level as i32) * self.zoom >= half);
        let level = wide.next().unwrap_or(self.map.coarsest);
        let side = TILE * 2f32.powi(level as i32);
        Grid {
            folder: self.map.folder,
            level,
            first: self.centre.map(|v| (v / side).floor() as i32 - 1),
        }
    }

    fn corner(&self, grid: Grid, axis: usize, place: usize) -> f32 {
        let at = (grid.first[axis] + place as i32) as f32 * grid.side();
        (at - self.centre[axis]) * self.zoom + f32::from(self.side) / 2.
    }

    pub(super) fn write(&self, html: &mut String) {
        let grid = self.grid();
        let (side, radius) = (f32::from(self.side), f32::from(self.radius));
        // A string never refuses.
        let _ = write!(
            html,
            "<div style=\"position:relative;overflow:hidden;width:{side}px;height:{side}px;border-radius:{radius}px\">"
        );
        // They overlap a little: no line between them.
        let shown = grid.side() * self.zoom + 0.6;
        for (column, row, name) in grid.names() {
            let (left, top) = (self.corner(grid, 0, column), self.corner(grid, 1, row));
            let inside = |start: f32| start < side && start + shown > 0.;
            let Some(name) = name.filter(|_| inside(left) && inside(top)) else {
                continue;
            };
            let name = format!("{}/{name}", grid.folder);
            if has_image(&name) {
                let _ = write!(
                    html,
                    "<img src=\"/images/{name}\" style=\"position:absolute;left:{left:.2}px;top:{top:.2}px;width:{shown:.2}px;height:{shown:.2}px;border-radius:0\">"
                );
            }
        }
        if let Some(plan) = self.plan.as_ref().filter(|plan| has_image(&plan.image)) {
            let [left, top] =
                [0, 1].map(|axis| (plan.area[axis] - self.centre[axis]) * self.zoom + side / 2.);
            let [wide, high] =
                [0, 1].map(|axis| (plan.area[axis + 2] - plan.area[axis]) * self.zoom);
            let _ = write!(
                html,
                "<div style=\"position:absolute;left:0;top:0;width:100%;height:100%;background:rgba(0,0,0,{:.2})\"></div><img src=\"/images/{}\" style=\"position:absolute;left:{left:.2}px;top:{top:.2}px;width:{wide:.2}px;height:{high:.2}px;max-width:none;border-radius:0\">",
                1. - SHADE,
                plan.image
            );
        }
        *html += "</div>";
    }

    fn paint(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let wanted = self.grid();
        // The one before stays until the new one is made.
        let Some((grid, picture)) = piece(wanted, self.plan.as_ref(), cx) else {
            return;
        };
        let corner = point(px(self.corner(grid, 0, 0)), px(self.corner(grid, 1, 0)));
        let across = px(grid.side() * self.zoom * ACROSS as f32);
        let whole = Bounds::new(bounds.origin + corner, size(across, across));
        let place = bounds.intersect(&whole);
        if place.is_empty() {
            return;
        }
        let corners = Corners::all(self.radius);
        let _ = window.paint_image(place, whole, corners, picture, 0, false);
    }
}

impl gpui_kit::IntoElement for Land {
    type Element = Canvas<()>;

    fn into_element(self) -> Self::Element {
        let side = self.side;
        let paint = move |bounds, (), window: &mut Window, cx: &mut App| {
            self.paint(bounds, window, cx);
        };
        canvas(|_, _, _| (), paint).size(side)
    }
}

impl From<Land> for Child {
    fn from(land: Land) -> Self {
        Self::Land(land)
    }
}

struct Piece {
    grid: Grid,
    plan: Option<Arc<Plan>>,
    /// The images it is made of, one bit for each.
    there: u16,
    /// `None` until it is made.
    picture: Option<Arc<RenderImage>>,
    making: bool,
    looked: Instant,
    used: Instant,
}

#[derive(Default)]
struct Pieces(Vec<Piece>);

impl Global for Pieces {}

fn piece(wanted: Grid, plan: Option<&Arc<Plan>>, cx: &mut App) -> Option<(Grid, Arc<RenderImage>)> {
    let now = Instant::now();
    let pieces = &mut cx.default_global::<Pieces>().0;
    let is_it = |piece: &Piece| piece.grid == wanted && piece.plan.as_ref() == plan;
    let place = pieces.iter().position(is_it);
    let place = place.unwrap_or_else(|| {
        pieces.push(Piece {
            grid: wanted,
            plan: plan.cloned(),
            there: 0,
            picture: None,
            making: false,
            looked: now.checked_sub(AGAIN).unwrap_or(now),
            used: now,
        });
        pieces.len() - 1
    });
    let piece = &mut pieces[place];
    piece.used = now;
    let all = (PLAN - 1) | if plan.is_some() { PLAN } else { 0 };
    if !piece.making && piece.there != all {
        look(wanted, plan.cloned(), cx);
    }
    let pieces = &cx.default_global::<Pieces>().0;
    let made = pieces
        .iter()
        .filter(|piece| piece.grid.folder == wanted.folder && piece.picture.is_some());
    let best = made.max_by_key(|piece| (is_it(piece), piece.used))?;
    Some((best.grid, best.picture.clone()?))
}

/// Makes it with the images that are there, now and once more have come.
fn look(wanted: Grid, plan: Option<Arc<Plan>>, cx: &mut App) {
    let same = plan.clone();
    let is_it = move |piece: &&mut Piece| piece.grid == wanted && piece.plan == same;
    let pieces = &mut cx.default_global::<Pieces>().0;
    let Some(piece) = pieces.iter_mut().find(&is_it) else {
        return;
    };
    piece.making = true;
    let (before, wait) = (piece.there, AGAIN.saturating_sub(piece.looked.elapsed()));
    piece.looked = Instant::now();
    cx.spawn(async move |cx| {
        cx.background_executor().timer(wait).await;
        let make = async move {
            let damaged = wanted.damages(plan.as_deref());
            let there = wanted.there(plan.as_deref());
            let picture = (there != before)
                .then(|| wanted.compose(plan.as_deref()))
                .flatten();
            // One was found damaged meanwhile, and left a hole: to be made again.
            let whole = wanted.damages(plan.as_deref()) == damaged;
            (if whole { there } else { 0 }, picture)
        };
        let (there, picture) = cx.background_executor().spawn(make).await;
        cx.update(|cx| {
            let pieces = &mut cx.default_global::<Pieces>().0;
            let Some(piece) = pieces.iter_mut().find(&is_it) else {
                return;
            };
            piece.making = false;
            let mut gone = Vec::new();
            if let Some(picture) = picture {
                piece.there = there;
                gone.extend(piece.picture.replace(Arc::new(picture)));
            }
            pieces.sort_by_key(|piece| std::cmp::Reverse(piece.used));
            gone.extend(
                pieces
                    .drain(KEPT.min(pieces.len())..)
                    .filter_map(|p| p.picture),
            );
            for picture in gone {
                cx.drop_image(picture, None);
            }
            // Also to look for those still missing.
            cx.refresh_windows();
        });
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::{ACROSS, Grid, Land, SIDE, px};
    use aaru_core::map::MAPS;

    #[test]
    fn the_plan_lies_where_it_is_on_the_map() {
        let grid = Grid {
            folder: "",
            level: 1,
            first: [10, 20],
        };
        // Two pixels for one of the map, half of it see-through.
        let picture = aaru_core::online::images::RgbaImage::from_fn(400, 200, |x, _| {
            [200, 100, 0, if x < 200 { 255 } else { 0 }].into()
        });
        let corner = [10. * 512. + 100., 20. * 512. + 40.];
        let area = [corner[0], corner[1], corner[0] + 200., corner[1] + 100.];
        let across = SIDE * ACROSS;
        let mut pixels = vec![100; across * across * 4];
        grid.lay(area, &picture, &mut pixels);
        let at = |x: usize, y: usize| &pixels[(y * across + x) * 4..][..3];
        let dark = [34, 34, 34];
        assert_eq!([at(50, 20), at(99, 69)], [[200, 100, 0]; 2]);
        assert_eq!([at(49, 20), at(50, 19), at(100, 20), at(99, 70)], [dark; 4]);
    }

    #[test]
    fn the_images_cover_the_piece() {
        for zoom in [0.05, 0.2, 0.7, 1.5] {
            for x in [10_000., 10_240., 10_239.9] {
                let land = Land {
                    map: &MAPS[0],
                    centre: [x, 9_000.],
                    zoom,
                    side: px(222.),
                    radius: px(111.),
                    plan: None,
                };
                let grid = land.grid();
                for axis in [0, 1] {
                    assert!(land.corner(grid, axis, 0) <= 0., "{zoom} {x}");
                    assert!(land.corner(grid, axis, ACROSS) >= 222., "{zoom} {x}");
                }
            }
        }
    }
}
