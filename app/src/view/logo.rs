//! The logo drawn as shapes, for what an image cannot do: positions between two
//! pixels, and lines that stay thin at any size.

use super::*;

/// Its drawing goes from 0 to this, both ways.
const GRID: f32 = 256.;
type Shape = &'static [[f32; 2]];
/// The two sides of the arch, in the colours of the logo.
const ARCH: [(Shape, u32, f32); 2] = [
    (
        &[
            [128., 20.],
            [128., 70.],
            [62., 180.],
            [78., 180.],
            [54., 222.],
            [8., 222.],
        ],
        0xf2e2ba,
        0.42,
    ),
    (
        &[
            [128., 20.],
            [128., 70.],
            [194., 180.],
            [178., 180.],
            [202., 222.],
            [248., 222.],
        ],
        0xb48a47,
        0.5,
    ),
];
/// The two faces of the crystal, and their colours from top to bottom.
const CRYSTAL: [(Shape, [u32; 2]); 2] = [
    (
        &[[128., 122.], [128., 218.], [86., 194.]],
        [0xc4fbff, 0x2ca9f5],
    ),
    (
        &[[128., 122.], [128., 218.], [170., 194.]],
        [0x4fc6fb, 0x2356e2],
    ),
];
/// Where the crystal starts and ends in the drawing.
const CRYSTAL_HEIGHT: (f32, f32) = (122., 218.);
/// The same lines as `aaru-line.svg`, and whether they come back to their start.
const LINES: [(Shape, bool); 4] = [
    (
        &[
            [128., 20.],
            [248., 222.],
            [202., 222.],
            [178., 180.],
            [194., 180.],
            [128., 70.],
            [62., 180.],
            [78., 180.],
            [54., 222.],
            [8., 222.],
        ],
        true,
    ),
    (&[[128., 20.], [128., 70.]], false),
    (
        &[[128., 122.], [170., 194.], [128., 218.], [86., 194.]],
        true,
    ),
    (&[[128., 122.], [128., 218.]], false),
];

/// Where a logo is: its centre, from the middle of what contains it, and its size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Place {
    pub x: f32,
    pub y: f32,
    pub size: f32,
}

impl Place {
    /// Somewhere between this place and another, from 0 to 1.
    pub(super) fn towards(self, to: Self, share: f32) -> Self {
        let between = |from: f32, to: f32| from + (to - from) * share;
        Self {
            x: between(self.x, to.x),
            y: between(self.y, to.y),
            size: between(self.size, to.size),
        }
    }

    /// For an element placed on its own in a container.
    pub(super) fn apply(self, element: Div) -> Div {
        let half = self.size / 2.;
        element
            .absolute()
            .left(relative(0.5))
            .top(relative(0.5))
            .ml(px(self.x - half))
            .mt(px(self.y - half))
            .size(px(self.size))
    }

    /// A point of the drawing, in the window.
    fn at(self, [x, y]: [f32; 2], bounds: Bounds<Pixels>) -> Point<Pixels> {
        let scale = self.size / GRID;
        bounds.center()
            + point(
                px(self.x + (x - GRID / 2.) * scale),
                px(self.y + (y - GRID / 2.) * scale),
            )
    }

    fn draw(
        self,
        shape: Shape,
        closed: bool,
        mut path: PathBuilder,
        bounds: Bounds<Pixels>,
    ) -> Option<Path> {
        let (first, others) = shape.split_first()?;
        path.move_to(self.at(*first, bounds));
        for to in others {
            path.line_to(self.at(*to, bounds));
        }
        if closed {
            path.close();
        }
        path.build().ok()
    }
}

/// Fills its container, and draws there.
fn layer(paint: impl 'static + FnOnce(Bounds<Pixels>, &mut Window)) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| paint(bounds, window),
    )
    .absolute()
    .size_full()
}

/// The outlined logo.
pub(super) fn outline(place: Place, light: f32) -> impl IntoElement {
    layer(move |bounds, window| {
        for (shape, closed) in LINES {
            let line = PathBuilder::stroke(px(place.size / GRID));
            if let Some(path) = place.draw(shape, closed, line, bounds) {
                window.paint_path(path, theme::text().opacity(light));
            }
        }
    })
}

/// The logo in colour, whose crystal is filled from the bottom up to `share`, from 0 to 1.
pub(super) fn filling(place: Place, share: f32, light: f32) -> impl IntoElement {
    layer(move |bounds, window| {
        for (shape, color, _) in ARCH {
            if let Some(path) = place.draw(shape, true, PathBuilder::fill(), bounds) {
                window.paint_path(path, Hsla::from(rgb(color)).opacity(light));
            }
        }
        let empty: Hsla = rgb(0x0d1a24).into();
        let edge: Hsla = rgb(0x2ca9f5).into();
        for (shape, _) in CRYSTAL {
            if let Some(path) = place.draw(shape, true, PathBuilder::fill(), bounds) {
                window.paint_path(path, empty.opacity(light));
            }
            if let Some(path) = place.draw(shape, true, PathBuilder::stroke(px(1.)), bounds) {
                window.paint_path(path, edge.opacity(0.4 * light));
            }
        }
        let (top, bottom) = CRYSTAL_HEIGHT;
        let level = place.at([0., bottom - (bottom - top) * share], bounds).y;
        let full = Bounds::from_corners(point(bounds.left(), level), bounds.bottom_right());
        window.with_content_mask(Some(ContentMask { bounds: full }), |window| {
            for (shape, [top, bottom]) in CRYSTAL {
                let color = |color: u32| Hsla::from(rgb(color)).opacity(light);
                let colors = linear_gradient(
                    180.,
                    linear_color_stop(color(top), 0.),
                    linear_color_stop(color(bottom), 1.),
                );
                if let Some(path) = place.draw(shape, true, PathBuilder::fill(), bounds) {
                    window.paint_path(path, colors);
                }
            }
        });
    })
}

/// Doors in the shape of the logo's arch, each with its light, from 0 to 1.
pub(super) fn doors(doors: Vec<(Place, f32)>) -> impl IntoElement {
    layer(move |bounds, window| {
        for (place, light) in doors {
            for (shape, color, edge) in ARCH {
                let color: Hsla = rgb(color).into();
                let inside = place.draw(shape, true, PathBuilder::fill(), bounds);
                let around = place.draw(shape, true, PathBuilder::stroke(px(1.)), bounds);
                for (path, share) in [(inside, 0.075), (around, edge)] {
                    if let Some(path) = path {
                        window.paint_path(path, color.opacity(share * light));
                    }
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::Place;

    #[test]
    fn a_place_goes_all_the_way() {
        let from = Place {
            x: 0.,
            y: -100.,
            size: 200.,
        };
        let to = Place {
            x: 500.,
            y: 90.,
            size: 720.,
        };
        assert_eq!(from.towards(to, 0.), from);
        assert_eq!(from.towards(to, 1.), to);
        assert_eq!(from.towards(to, 0.5).size, 460.);
    }
}
