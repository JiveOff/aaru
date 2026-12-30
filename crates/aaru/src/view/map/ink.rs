//! The walks of the player drawn in advance, on transparent images laid over the map: as
//! shapes, a year of them would take a second for each frame.

use std::ops::Range;

use aaru_core::map::trail::Stretch;
use aaru_core::map::{Map, TILE};
use gpui_kit::{Hsla, Rgba};

/// Stretches looked at together to know if they are in sight.
const TOGETHER: usize = 16;
/// Of a line, seen from close then with the whole map in sight, in pixels of the screen.
const WIDTH: f32 = 2.5;
const THINNEST: f32 = 1.2;
/// On each side.
const EDGE: f32 = 1.4;
/// Points closer than this, in pixels of the image, are not all drawn.
const APART: f32 = 0.7;
/// Around each image, which GPUI cannot draw side by side without a line between them.
const BORDER: u32 = 1;
pub(super) const SIDE: u32 = TILE as u32 + 2 * BORDER;

/// How thick the lines are, and their edge, in pixels of the images of this level.
pub(super) fn thickness(level: i32, scale: f32) -> (f32, f32) {
    // From afar, thick lines would hide the land.
    let near = (2f32.powi(-level) / scale / super::PICTURES_FROM).min(1.);
    let width = THINNEST + (WIDTH - THINNEST) * near;
    (width * scale, EDGE * near.max(0.4) * scale)
}

/// Stretches that follow each other, on the map.
pub(super) struct Lines {
    points: Vec<[f32; 2]>,
    /// The points of each stretch, or of several without a gap.
    parts: Vec<Range<usize>>,
    first: [f32; 2],
    last: [f32; 2],
}

/// Where this stretch goes on the map.
pub(super) fn on_map(map: &Map, stretch: &Stretch) -> impl Iterator<Item = [f32; 2]> {
    let points = stretch.path.iter();
    points.map(|at| map.place([at[0] as f32, 0., at[1] as f32]))
}

impl Lines {
    pub fn all(map: &Map, stretches: &[&Stretch]) -> Vec<Self> {
        let some = stretches.chunks(TOGETHER);
        some.map(|some| Self::new(map, some)).collect()
    }

    fn new(map: &Map, stretches: &[&Stretch]) -> Self {
        let mut points: Vec<[f32; 2]> = Vec::new();
        let mut parts: Vec<Range<usize>> = Vec::new();
        for stretch in stretches {
            let mut path = on_map(map, stretch).peekable();
            match parts.last_mut() {
                Some(part) if path.peek() == points.last() => {
                    points.extend(path.skip(1));
                    part.end = points.len();
                }
                _ => {
                    let from = points.len();
                    points.extend(path);
                    parts.push(from..points.len());
                }
            }
        }
        let side = |pick: fn(f32, f32) -> f32, from: f32| {
            let all = points.iter();
            all.fold([from; 2], |a, b| [pick(a[0], b[0]), pick(a[1], b[1])])
        };
        Self {
            first: side(f32::min, f32::MAX),
            last: side(f32::max, f32::MIN),
            points,
            parts,
        }
    }
}

/// How far each pixel is from the nearest line, up to `reach`.
struct Ink {
    away: Vec<f32>,
    reach: f32,
    touched: bool,
}

impl Ink {
    fn line(&mut self, from: [f32; 2], to: [f32; 2]) {
        let last = (SIDE - 1) as f32;
        let range = |axis: usize| {
            let low = (from[axis].min(to[axis]) - self.reach - 0.5).ceil().max(0.);
            let high = (from[axis].max(to[axis]) + self.reach - 0.5).floor();
            (low <= last && high >= 0.).then(|| low as usize..=high.min(last) as usize)
        };
        let (Some(columns), Some(rows)) = (range(0), range(1)) else {
            return;
        };
        let along = [to[0] - from[0], to[1] - from[1]];
        let squared = (along[0] * along[0] + along[1] * along[1]).max(f32::EPSILON);
        for y in rows {
            for x in columns.clone() {
                let at = [x as f32 + 0.5 - from[0], y as f32 + 0.5 - from[1]];
                let part = ((at[0] * along[0] + at[1] * along[1]) / squared).clamp(0., 1.);
                let away = (at[0] - along[0] * part).hypot(at[1] - along[1] * part);
                let known = &mut self.away[y * SIDE as usize + x];
                if away < *known {
                    *known = away;
                    self.touched = true;
                }
            }
        }
    }
}

/// The pixels of the image at this column and row, for `images::drawn`. `None` when nothing
/// goes through it.
pub(super) fn draw(
    lines: &[Lines],
    level: i32,
    at: [i32; 2],
    scale: f32,
    color: Hsla,
) -> Option<Vec<u8>> {
    // Pixels of the map for one of the image.
    let unit = 2f32.powi(level);
    let (width, edge) = thickness(level, scale);
    let half = width / 2.;
    // Half a pixel more, to smooth the sides.
    let reach = half + edge + 0.5;
    let corner = at.map(|n| n as f32 * TILE * unit - BORDER as f32 * unit);
    let margin = reach * unit;
    let across = SIDE as f32 * unit;
    let mut ink = Ink {
        away: vec![reach; (SIDE * SIDE) as usize],
        reach,
        touched: false,
    };
    let place = |p: &[f32; 2]| [0, 1].map(|axis| (p[axis] - corner[axis]) / unit);
    let near = |some: &&Lines| {
        (0..2).all(|axis| {
            some.first[axis] <= corner[axis] + across + margin
                && some.last[axis] >= corner[axis] - margin
        })
    };
    for some in lines.iter().filter(near) {
        for part in &some.parts {
            let points = &some.points[part.clone()];
            let mut path = points.iter().map(place);
            let Some(mut last) = path.next() else {
                continue;
            };
            let count = path.len();
            for (n, to) in path.enumerate() {
                if n + 1 == count || (to[0] - last[0]).hypot(to[1] - last[1]) >= APART {
                    ink.line(last, to);
                    last = to;
                }
            }
        }
    }
    ink.touched.then(|| {
        let color = Rgba::from(color);
        let pixel = |away: &f32| {
            // The line over its edge, which is black.
            let line = (half + 0.5 - away).clamp(0., 1.);
            let under = (reach - away).clamp(0., 1.) * 0.45;
            let alpha = line + under * (1. - line);
            let part = line / alpha.max(f32::EPSILON);
            [color.b * part, color.g * part, color.r * part, alpha]
                .map(|v| (v * 255.).round() as u8)
        };
        ink.away.iter().flat_map(pixel).collect()
    })
}

#[cfg(test)]
mod tests {
    use aaru_core::map::MAPS;
    use gpui_kit::black;

    use super::*;

    fn stretch(path: &[[i32; 2]]) -> Stretch {
        Stretch {
            scene: 3,
            session: 0,
            from: 0,
            to: 0,
            path: path.to_vec(),
        }
    }

    fn opacity(image: &[u8], x: u32, y: u32) -> u8 {
        image[((y * SIDE + x) * 4 + 3) as usize]
    }

    #[test]
    fn stretches_without_a_gap_are_one_line() {
        let walks = [
            stretch(&[[0, 0], [100, 0]]),
            stretch(&[[100, 0], [100, 50]]),
            stretch(&[[500, 0], [600, 0]]),
        ];
        let lines = Lines::all(&MAPS[0], &walks.each_ref());
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].parts, [0..3, 3..5]);
    }

    #[test]
    fn draws_what_goes_through_and_nothing_else() {
        // Towards the north: a vertical line.
        let walk = stretch(&[[0, 0], [1000, 0]]);
        let lines = Lines::all(&MAPS[0], &[&walk]);
        let start = MAPS[0].place([500., 0., 0.]);
        let at = start.map(|v| (v / TILE) as i32);
        let drawn = |at| draw(&lines, 0, at, 1., black());
        assert!(drawn([at[0] + 1, at[1]]).is_none());
        let image = drawn(at).unwrap();
        let x = (start[0] - at[0] as f32 * TILE) as u32 + BORDER;
        for y in [0, 128, SIDE - 1] {
            assert!(opacity(&image, x, y) > 200);
            assert_eq!(opacity(&image, x + 10, y), 0);
        }
    }

    #[test]
    fn images_meet_without_a_seam() {
        let walk = stretch(&[[0, 0], [700, 900]]);
        let lines = Lines::all(&MAPS[0], &[&walk]);
        let start = MAPS[0].place([350., 0., 450.]);
        let at = start.map(|v| (v / TILE) as i32);
        let drawn = |x, y| draw(&lines, 0, [x, y], 1., black());
        let mut compared = 0;
        for y in at[1] - 1..=at[1] + 1 {
            for x in at[0] - 1..=at[0] + 1 {
                if let (Some(left), Some(right)) = (drawn(x, y), drawn(x + 1, y)) {
                    compared += 1;
                    for row in 0..SIDE {
                        let (a, b) = (opacity(&left, SIDE - 1, row), opacity(&right, 1, row));
                        assert!(a.abs_diff(b) <= 2);
                    }
                }
            }
        }
        assert!(compared > 0);
    }
}
