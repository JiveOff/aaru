//! Which part of the map is in sight.

use aaru_core::map as maps;
use aaru_core::map::Map;

use super::CLOSEST;
use crate::view::*;

/// Pixels of the screen for one of the map: the longest side of the smallest view, and the
/// largest zoom.
const SMALLEST: f32 = 920.;

/// What the middle of the window shows.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Camera {
    pub(super) map: &'static Map,
    pub(super) centre: [f32; 2],
    pub(super) zoom: f32,
}

/// The zoom that shows the whole map in a small window.
pub(super) fn farthest(map: &Map) -> f32 {
    SMALLEST / map.size[0].max(map.size[1])
}

impl Camera {
    /// From the map to the screen, on whole pixels, `scale` of them for a unit. GPUI rounds
    /// each side of what it draws: the whole map moves by whole pixels, or its parts would
    /// tremble against each other while it follows the player.
    pub(super) fn place(&self, at: [f32; 2], bounds: Bounds<Pixels>, scale: f32) -> Point<Pixels> {
        let snap = |v: f32| (v * scale).round() / scale;
        let middle = bounds.center();
        let on = |middle: Pixels, axis: usize| {
            let origin = snap(snap(middle.as_f32()) - self.centre[axis] * self.zoom);
            px(snap(origin + at[axis] * self.zoom))
        };
        point(on(middle.x, 0), on(middle.y, 1))
    }

    pub(super) fn under(&self, at: Point<Pixels>, bounds: Bounds<Pixels>) -> [f32; 2] {
        let from = at - bounds.center();
        [
            self.centre[0] + from.x.as_f32() / self.zoom,
            self.centre[1] + from.y.as_f32() / self.zoom,
        ]
    }

    /// Whatever is under `at` stays there.
    pub(super) fn zoom(&mut self, factor: f32, at: Point<Pixels>, bounds: Bounds<Pixels>) {
        let kept = self.under(at, bounds);
        self.zoom = (self.zoom * factor).clamp(farthest(self.map), CLOSEST);
        let now = self.under(at, bounds);
        self.shift([kept[0] - now[0], kept[1] - now[1]]);
    }

    pub(super) fn shift(&mut self, by: [f32; 2]) {
        for ((centre, by), size) in self.centre.iter_mut().zip(by).zip(self.map.size) {
            *centre = (*centre + by).clamp(0., size);
        }
    }

    /// The part of the map in sight, `margin` pixels of the screen wider.
    pub(super) fn sight(&self, bounds: Bounds<Pixels>, margin: f32) -> [[f32; 2]; 2] {
        let bounds = bounds.dilate(px(margin));
        [
            self.under(bounds.origin, bounds),
            self.under(bounds.bottom_right(), bounds),
        ]
    }

    /// The level whose images are the closest to the pixels of the screen.
    pub(super) fn level(&self, scale: f32) -> u32 {
        let level = (1. / (self.zoom * scale)).log2() + 0.3;
        level.clamp(0., self.map.coarsest as f32) as u32
    }

    /// Columns and rows of the images in sight, at this level.
    pub(super) fn tiles(&self, level: u32, bounds: Bounds<Pixels>) -> Vec<Tile> {
        let side = maps::TILE * 2f32.powi(level as i32);
        let first = self.under(bounds.origin, bounds);
        let last = self.under(bounds.bottom_right(), bounds);
        let range = |axis: usize| {
            let count = (self.map.size[axis] / side).ceil() as u32;
            let from = (first[axis] / side).max(0.) as u32;
            let to = (last[axis] / side).max(0.) as u32 + 1;
            from..to.min(count)
        };
        let row = |y| {
            range(0).map(move |x| Tile {
                map: self.map.folder,
                level,
                x,
                y,
            })
        };
        range(1).flat_map(row).collect()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct Tile {
    /// Folder of its images.
    pub(super) map: &'static str,
    pub(super) level: u32,
    pub(super) x: u32,
    pub(super) y: u32,
}

impl Tile {
    pub(super) fn name(self) -> String {
        format!("{}/{}-{}-{}", self.map, self.level, self.x, self.y)
    }
}
