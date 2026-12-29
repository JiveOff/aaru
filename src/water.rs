//! Where the water of Teyvat is, read from the colours of the official map: a route does not
//! go across a lake or the sea.

use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::thread;

use anyhow::{Context, Result, bail};
use image::ImageFormat;

use crate::map::{Map, TILE};

/// Enough detail to see a river: a pixel is 8 m wide.
const LEVEL: u32 = 3;
const PIXEL: f32 = 8.;
/// Images asked for at the same time.
const READERS: usize = 6;
/// In these pixels, left, top, right and bottom: a green forest west of Snezhnaya, in the
/// middle of the snow. Its colour is the one of the sea.
const FOREST: [usize; 4] = [1800, 1178, 1912, 1290];

#[derive(Debug, Default, PartialEq)]
pub struct Water {
    /// In pixels of its own, as the height.
    width: usize,
    wet: Vec<bool>,
}

/// The images to read, for `images`. None except for Teyvat: elsewhere, the background has the
/// colours of water without being any.
fn tiles(map: &Map) -> Vec<String> {
    let [across, down] = count(map);
    if map.scene != 3 {
        return Vec::new();
    }
    let names = (0..down).flat_map(|y| (0..across).map(move |x| (x, y)));
    let names = names.map(|(x, y)| format!("{}/{LEVEL}-{x}-{y}", map.folder));
    names.collect()
}

fn count(map: &Map) -> [usize; 2] {
    map.size.map(|side| (side / PIXEL / TILE).ceil() as usize)
}

/// Whether this map has water that `Water` can tell.
pub fn is_known(map: &Map) -> bool {
    !tiles(map).is_empty()
}

impl Water {
    /// `load` gives one of the images, several at a time. An error if one is missing.
    pub fn read(map: &Map, load: impl Fn(&str) -> Option<Vec<u8>> + Sync) -> Result<Self> {
        let side = TILE as usize;
        let [across, down] = count(map);
        let names = tiles(map);
        let next = AtomicUsize::new(0);
        let read = || {
            let mut found = Vec::new();
            while let Some((i, name)) = names.iter().enumerate().nth(next.fetch_add(1, Relaxed)) {
                let bytes = load(name).context("an image of the map is missing")?;
                let image = image::load_from_memory_with_format(&bytes, ImageFormat::WebP)?;
                found.push((i, image.into_rgba8()));
            }
            anyhow::Ok(found)
        };
        let found = thread::scope(|scope| {
            let workers: Vec<_> = (0..READERS).map(|_| scope.spawn(read)).collect();
            let found = workers.into_iter().map(|worker| {
                let found = worker.join();
                found.unwrap_or_else(|_| bail!("an image of the map is unreadable"))
            });
            found.collect::<Result<Vec<_>>>()
        })?;
        let mut water = Self {
            width: across * side,
            wet: vec![false; across * down * side * side],
        };
        for (tile, image) in found.into_iter().flatten() {
            let corner = [tile % across * side, tile / across * side];
            for (x, y, pixel) in image.enumerate_pixels() {
                let (x, y) = (x as usize, y as usize);
                if x < side && y < side {
                    let (x, y) = (corner[0] + x, corner[1] + y);
                    let forest =
                        (FOREST[0]..FOREST[2]).contains(&x) && (FOREST[1]..FOREST[3]).contains(&y);
                    water.wet[y * water.width + x] = !forest && is_water(pixel.0);
                }
            }
        }
        Ok(water)
    }

    #[cfg(test)]
    pub(crate) fn made(map: &Map, wet: impl Fn([f32; 2]) -> bool) -> Self {
        let [width, down] = count(map).map(|tiles| tiles * TILE as usize);
        let place = |i: usize| [(i % width) as f32 * PIXEL, (i / width) as f32 * PIXEL];
        let wet = (0..width * down).map(|i| wet(place(i))).collect();
        Self { width, wet }
    }

    fn at(&self, x: f32, y: f32) -> bool {
        let inside = x >= 0. && y >= 0. && (x as usize) < self.width;
        let place = y as usize * self.width + x as usize;
        inside && self.wet.get(place).copied().unwrap_or_default()
    }

    /// Most of what is around this place of the map.
    fn is_in(&self, at: [f32; 2]) -> bool {
        let around = [-1., 0., 1.];
        let around = around.iter().flat_map(|x| around.map(|y| (*x, y)));
        let wet = around.filter(|(x, y)| self.at(at[0] / PIXEL + x, at[1] / PIXEL + y));
        wet.count() > 4
    }

    /// Pixels of the map to swim in one go, in a straight line: on the ground, stamina comes
    /// back. None from the water or to it: what is there is reached by swimming, as in
    /// Fontaine.
    pub fn between(&self, a: [f32; 2], b: [f32; 2]) -> f32 {
        let steps = ((a[0] - b[0]).hypot(a[1] - b[1]) / PIXEL).ceil();
        let (mut longest, mut wet) = (0, 0);
        for i in 1..steps as u32 {
            let share = i as f32 / steps;
            let [x, y] = [0, 1].map(|axis| (a[axis] + (b[axis] - a[axis]) * share) / PIXEL);
            wet = if self.at(x, y) { wet + 1 } else { 0 };
            longest = longest.max(wet);
        }
        if longest == 0 || self.is_in(a) || self.is_in(b) {
            return 0.;
        }
        longest as f32 * PIXEL
    }
}

/// Measured on 2026-12-29 on every region. Snow and the tundra of Snezhnaya are lighter or
/// less green, and its canyons are bluer.
fn is_water([red, green, blue, opaque]: [u8; 4]) -> bool {
    let [r, g, b] = [red, green, blue].map(|part| f32::from(part) / 255.);
    let light = r.max(g).max(b);
    let spread = light - r.min(g).min(b);
    if opaque < 200 || !(0.2..=0.74).contains(&light) || spread < 0.48 * light || r > g.min(b) {
        return false;
    }
    // Red is the least of the three: from green, 120, to blue, 240.
    let hue = if b > g {
        240. - 60. * (g - r) / spread
    } else {
        120. + 60. * (b - r) / spread
    };
    // The lighter it is, the closer to ice.
    let bluest = match light {
        ..0.36 => 208.,
        ..=0.66 => 199.,
        _ if spread >= 0.62 * light => 192.,
        _ => return false,
    };
    (176. ..=bluest).contains(&hue)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_the_sea_from_the_snow() {
        // Colours of the official map: Cider Lake, its shallows, the sea south of Snezhnaya and
        // the open sea.
        for color in [[52, 127, 135], [57, 160, 181], [27, 84, 97], [21, 63, 84]] {
            assert!(is_water([color[0], color[1], color[2], 255]), "{color:?}");
        }
        // The tundra and its frozen lake, Dragonspine, the grass, a canyon and the outside.
        for color in [
            [163, 208, 236],
            [62, 143, 189],
            [122, 146, 160],
            [116, 133, 56],
            [58, 102, 142],
            [15, 23, 30],
        ] {
            assert!(!is_water([color[0], color[1], color[2], 255]), "{color:?}");
        }
        assert!(!is_water([52, 127, 135, 0]));
    }

    #[test]
    fn reads_the_images_of_teyvat() {
        let [teyvat, enkanomiya] = [&crate::map::MAPS[0], &crate::map::MAPS[1]];
        assert!(is_known(teyvat) && !is_known(enkanomiya));
        assert_eq!(tiles(teyvat).len(), 18 * 16);
        // A lake in the second image of the third row, on its left half.
        let picture = |name: &str| {
            let image = image::RgbaImage::from_fn(256, 256, |x, _| {
                let wet = name.ends_with("/3-1-2") && x < 128;
                image::Rgba(if wet {
                    [52, 127, 135, 255]
                } else {
                    [116, 133, 56, 255]
                })
            });
            let mut out = std::io::Cursor::new(Vec::new());
            image.write_to(&mut out, ImageFormat::WebP).unwrap();
            Some(out.into_inner())
        };
        let water = Water::read(teyvat, picture).unwrap();
        assert!(water.at(256., 512.) && water.at(383., 767.));
        assert!(!water.at(384., 600.) && !water.at(255., 600.) && !water.at(300., 511.));
        // Across it, 1,024 pixels of the map. From the inside, nothing.
        let y = 600. * PIXEL;
        let swim = water.between([200. * PIXEL, y], [500. * PIXEL, y]);
        assert!((1000. ..1050.).contains(&swim), "{swim}");
        assert!(water.between([300. * PIXEL, y], [500. * PIXEL, y]) < 1.);
        assert!(Water::read(teyvat, |_| None).is_err());
    }
}
