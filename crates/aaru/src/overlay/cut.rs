//! Where something is drawn in the overlay's window. Without a compositor, X11 shows nothing
//! through a window: it is cut to what it draws, and the rest of a panel is on black.

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::{
    AbsoluteLength, App, Bounds, Edges, IntoElement, Pixels, Point, StyleRefinement, Styled as _,
    Window, canvas, px,
};

const REM: Pixels = px(16.);
/// Less opaque than this, nothing is worth a hole in the game.
const CLEAR: f32 = 0.05;

/// Left, top, width and height, in pixels of the screen.
pub type Strip = [i32; 4];

#[derive(Clone, Debug)]
enum Piece {
    /// Left, top, right and bottom, then the radius of the corners.
    Box([f32; 4], f32),
    Polygon(Vec<[f32; 2]>),
}

/// What was drawn, in the order of the drawing.
#[derive(Clone, Default)]
pub struct Cuts(Rc<RefCell<Vec<Piece>>>);

impl Cuts {
    pub fn clear(&self) {
        self.0.borrow_mut().clear();
    }

    pub fn polygon(&self, corners: &[Point<Pixels>]) {
        let corners = corners.iter().map(|c| [c.x.into(), c.y.into()]);
        self.add(Piece::Polygon(corners.collect()));
    }

    /// `density`: pixels of the screen for one of the window.
    pub fn strips(&self, density: f32) -> Vec<Strip> {
        let pieces = self.0.borrow();
        pieces.iter().flat_map(|p| p.strips(density)).collect()
    }

    /// To put in a box with this style, before what it holds. It takes no room there.
    pub fn mark(&self, style: &StyleRefinement) -> impl IntoElement + use<> {
        let length = |length: Option<AbsoluteLength>| length.map_or(px(0.), |l| l.to_pixels(REM));
        let widths = &style.border_widths;
        let border = Edges {
            top: length(widths.top),
            right: length(widths.right),
            bottom: length(widths.bottom),
            left: length(widths.left),
        };
        let radius = length(style.corner_radii.top_left);
        let cuts = self.clone();
        let paint = move |inside: Bounds<Pixels>, (), window: &mut Window, _: &mut App| {
            let whole = inside.extend(border);
            let seen = whole.intersect(&window.content_mask().bounds);
            if seen.is_empty() {
                return;
            }
            let (from, to) = (seen.origin, seen.bottom_right());
            let radius = if seen == whole { radius } else { px(0.) };
            let radius = radius.min(seen.size.width / 2.).min(seen.size.height / 2.);
            let area = [from.x, from.y, to.x, to.y].map(f32::from);
            cuts.add(Piece::Box(area, radius.into()));
        };
        canvas(|_, _, _| (), paint).absolute().inset_0()
    }

    fn add(&self, piece: Piece) {
        let mut pieces = self.0.borrow_mut();
        // Most are in a panel, already there.
        if !pieces.iter().any(|known| known.holds(&piece)) {
            pieces.push(piece);
        }
    }
}

/// Whether what a box with this style holds cannot be seen.
pub fn is_clear(style: &StyleRefinement) -> bool {
    style.opacity.is_some_and(|opacity| opacity < CLEAR)
}

impl Piece {
    fn holds(&self, other: &Self) -> bool {
        let Self::Box([left, top, right, bottom], radius) = *self else {
            return false;
        };
        let holds = |&[x, y]: &[f32; 2]| {
            let out_x = (left + radius - x).max(x - right + radius).max(0.);
            let out_y = (top + radius - y).max(y - bottom + radius).max(0.);
            out_x.hypot(out_y) <= radius + 0.01
        };
        match other {
            Self::Box([l, t, r, b], _) => {
                [[*l, *t], [*r, *t], [*l, *b], [*r, *b]].iter().all(holds)
            }
            Self::Polygon(corners) => corners.iter().all(holds),
        }
    }

    fn strips(&self, density: f32) -> Vec<Strip> {
        match self {
            Self::Box(area, radius) => rounded(area.map(|l| l * density), radius * density),
            Self::Polygon(corners) => {
                let corners = corners.iter().map(|c| c.map(|l| l * density));
                polygon(&corners.collect::<Vec<_>>())
            }
        }
    }
}

fn rounded([left, top, right, bottom]: [f32; 4], radius: f32) -> Vec<Strip> {
    let [first, last] = [top, bottom].map(|y| y.round() as i32);
    let curved = (radius.ceil() as i32).min((last - first) / 2);
    let strip = |from: i32, to: i32, cut: f32| {
        let [left, right] = [left + cut, right - cut].map(|x| x.round() as i32);
        [left, from, right - left, to - from]
    };
    let mut strips = vec![strip(first + curved, last - curved, 0.)];
    for row in 0..curved {
        let high = (radius - row as f32 - 0.5).max(0.);
        let cut = radius - (radius * radius - high * high).max(0.).sqrt();
        strips.push(strip(first + row, first + row + 1, cut));
        strips.push(strip(last - row - 1, last - row, cut));
    }
    strips.retain(|[_, _, width, height]| *width > 0 && *height > 0);
    strips
}

fn polygon(corners: &[[f32; 2]]) -> Vec<Strip> {
    let rows = corners.iter().map(|[_, y]| *y);
    let first = rows.clone().fold(f32::INFINITY, f32::min).floor() as i32;
    let last = rows.fold(f32::NEG_INFINITY, f32::max).ceil() as i32;
    let sides = corners.iter().zip(corners.iter().cycle().skip(1));
    let mut strips = Vec::new();
    for row in first..last {
        let middle = row as f32 + 0.5;
        let crossed = sides.clone();
        let crossed = crossed.filter(|([_, y], [_, to_y])| (*y <= middle) != (*to_y <= middle));
        let crossed =
            crossed.map(|([x, y], [to_x, to_y])| x + (middle - y) / (to_y - y) * (to_x - x));
        let mut crossed: Vec<_> = crossed.collect();
        crossed.sort_by(f32::total_cmp);
        for side in crossed.as_chunks::<2>().0 {
            let [left, right] = side.map(|x| x.round() as i32);
            if right > left {
                strips.push([left, row, right - left, 1]);
            }
        }
    }
    strips
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(strips: &[Strip]) -> i32 {
        strips.iter().map(|[_, _, w, h]| w * h).sum()
    }

    #[test]
    fn cuts_round_corners() {
        let square = Piece::Box([10., 20., 110., 70.], 0.);
        assert_eq!(square.strips(1.), [[10, 20, 100, 50]]);
        assert_eq!(square.strips(1.5), [[15, 30, 150, 75]]);

        let disc = Piece::Box([0., 0., 100., 100.], 50.).strips(1.);
        assert!((area(&disc) - 7854).abs() < 60, "{}", area(&disc));
        assert!(disc.iter().all(|[x, _, w, _]| *x + *w / 2 == 50));
    }

    #[test]
    fn cuts_polygons() {
        // An arrow, whose base is hollow.
        let arrow = [[10., 0.], [20., 20.], [10., 12.], [0., 20.]];
        let strips = polygon(&arrow);
        assert!((area(&strips) - 120).abs() < 8, "{}", area(&strips));
        assert_eq!(strips.iter().filter(|[_, y, ..]| *y == 18).count(), 2);
    }

    #[test]
    fn leaves_out_what_is_in_a_panel() {
        let cuts = Cuts::default();
        let add = |area, radius| cuts.add(Piece::Box(area, radius));
        add([0., 0., 100., 100.], 20.);
        add([10., 10., 90., 90.], 0.);
        assert_eq!(cuts.0.borrow().len(), 1);
        // Over the corner, then out of the panel.
        add([0., 0., 10., 10.], 0.);
        add([90., 40., 110., 60.], 10.);
        assert_eq!(cuts.0.borrow().len(), 3);
        cuts.clear();
        assert!(cuts.strips(1.).is_empty());
    }
}
