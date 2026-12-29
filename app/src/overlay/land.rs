//! The official map behind the radar and the guide: a round or square piece of it.

use std::fmt::Write as _;
use std::sync::Arc;
use std::time::{Duration, Instant};

use aaru_core::images;
use aaru_core::map::{Map, TILE};
use gpui_kit::{
    App, Bounds, Canvas, Corners, Global, Pixels, RenderImage, Styled as _, Window, canvas, point,
    px, size,
};

use super::node::Child;
use crate::assets::{has_image, read_image};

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
    /// Of its corners.
    pub radius: Pixels,
}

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

    /// Which images are there. The others are asked for.
    fn there(self) -> u16 {
        let names = self.names().enumerate();
        let there = names.filter(|(_, (.., name))| {
            let name = name.as_ref();
            name.is_some_and(|name| has_image(&format!("{}/{name}", self.folder)))
        });
        there.map(|(i, _)| 1 << i).sum()
    }

    /// One image out of them all, away from the window's thread.
    fn compose(self) -> Option<RenderImage> {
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
        images::drawn(across as u32, pixels).map(|frame| RenderImage::new([frame]))
    }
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

    /// From its corner to that of the image in this column and row.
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
        *html += "</div>";
    }

    fn paint(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let wanted = self.grid();
        // The one before stays until the new one is made.
        let Some((grid, picture)) = piece(wanted, cx) else {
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

/// The piece wanted, or else the last one of the same map.
fn piece(wanted: Grid, cx: &mut App) -> Option<(Grid, Arc<RenderImage>)> {
    let now = Instant::now();
    let pieces = &mut cx.default_global::<Pieces>().0;
    let place = pieces.iter().position(|piece| piece.grid == wanted);
    let place = place.unwrap_or_else(|| {
        pieces.push(Piece {
            grid: wanted,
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
    if !piece.making && piece.there.count_ones() < (ACROSS * ACROSS) as u32 {
        look(wanted, cx);
    }
    let pieces = &cx.default_global::<Pieces>().0;
    let made = pieces
        .iter()
        .filter(|piece| piece.grid.folder == wanted.folder && piece.picture.is_some());
    let best = made.max_by_key(|piece| (piece.grid == wanted, piece.used))?;
    Some((best.grid, best.picture.clone()?))
}

/// Makes it with the images that are there, now and once more have come.
fn look(wanted: Grid, cx: &mut App) {
    let pieces = &mut cx.default_global::<Pieces>().0;
    let Some(piece) = pieces.iter_mut().find(|piece| piece.grid == wanted) else {
        return;
    };
    piece.making = true;
    let (before, wait) = (piece.there, AGAIN.saturating_sub(piece.looked.elapsed()));
    piece.looked = Instant::now();
    cx.spawn(async move |cx| {
        cx.background_executor().timer(wait).await;
        let make = async move {
            let there = wanted.there();
            (there, (there != before).then(|| wanted.compose()).flatten())
        };
        let (there, picture) = cx.background_executor().spawn(make).await;
        cx.update(|cx| {
            let pieces = &mut cx.default_global::<Pieces>().0;
            let Some(piece) = pieces.iter_mut().find(|piece| piece.grid == wanted) else {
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
    use super::{ACROSS, Land, px};
    use aaru_core::map::MAPS;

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
