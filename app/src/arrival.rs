//! How an image comes in: a grey shape holds its place while it is awaited, then gives
//! way to it. An image that is ready when its place is first drawn is simply there.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use gpui_kit::*;

use crate::theme;

/// No shape before this: reading an image from the disk is shorter, and a shape that only
/// flashes is worse than none.
const PATIENCE: f32 = 0.15;
/// The shape comes in, then the image takes its place, each in that many seconds.
const FADE: f32 = 0.22;
/// One breath of the shape, and how much of its light it loses.
const BREATH: f32 = 2.;
const DEPTH: f32 = 0.5;
/// Between two drawings of a shape that breathes. The game is running at the same time, and
/// this is too slow for more to be seen.
pub const TICK: Duration = Duration::from_millis(33);
/// Light of the shape, over any background.
const LIGHT: f32 = 0.09;
/// Corners of a small shape, when the image says nothing of its own.
const CORNER: Pixels = px(6.);
const SMALL: Pixels = px(100.);

/// The same for all shapes: they breathe together.
static CLOCK: LazyLock<Instant> = LazyLock::new(Instant::now);

/// What is known of an image when it is drawn.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum State {
    Ready,
    /// Being downloaded or decoded.
    Coming,
    /// Nobody knows when: no network, downloads turned off, or an image that does not exist.
    Absent,
}

/// The images that were not ready when their place was drawn, by name.
#[derive(Default)]
struct Arrivals {
    known: HashMap<SharedString, Arrival>,
    /// Views about to be drawn again.
    ticking: HashSet<EntityId>,
}

impl Global for Arrivals {}

struct Arrival {
    awaited: Instant,
    /// When it was there, if it is.
    here: Option<Instant>,
    /// Opacity of the shape when it was last drawn: it leaves from there.
    shape: f32,
}

/// Opacities, from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    image: f32,
    shape: f32,
}

const THERE: Look = Look {
    image: 1.,
    shape: 0.,
};

impl Arrivals {
    fn look(&mut self, name: &SharedString, state: State, now: Instant, moves: bool) -> Look {
        if state == State::Ready && !self.known.contains_key(name) {
            return THERE;
        }
        let arrival = self.known.entry(name.clone()).or_insert(Arrival {
            awaited: now,
            here: None,
            shape: 0.,
        });
        if state == State::Ready {
            let here = *arrival.here.get_or_insert(now);
            let image = now.duration_since(here).as_secs_f32() / FADE;
            if image >= 1. || !moves {
                self.known.remove(name);
                return THERE;
            }
            let shape = arrival.shape * (1. - image);
            return Look { image, shape };
        }
        // Forgotten while it was coming in.
        if arrival.here.take().is_some() {
            arrival.awaited = now;
        }
        arrival.shape = if state == State::Coming {
            shape(now.duration_since(arrival.awaited).as_secs_f32(), moves)
        } else {
            0.
        };
        Look {
            image: 0.,
            shape: arrival.shape,
        }
    }
}

/// Opacity of the shape of an image awaited for that long. Still, it does not come in
/// gradually either.
fn shape(awaited: f32, moves: bool) -> f32 {
    if !moves {
        return if awaited < PATIENCE { 0. } else { 1. };
    }
    let turn = CLOCK.elapsed().as_secs_f32() / BREATH * std::f32::consts::TAU;
    let breath = 1. - DEPTH * (0.5 - 0.5 * turn.cos());
    ((awaited - PATIENCE) / FADE).clamp(0., 1.) * breath
}

/// Draws the view again later, once for all its shapes.
pub fn draw_again(after: Duration, window: &Window, cx: &mut App) {
    let view = window.current_view();
    if !cx.default_global::<Arrivals>().ticking.insert(view) {
        return;
    }
    cx.spawn(async move |cx| {
        cx.background_executor().timer(after).await;
        cx.update(|cx| {
            cx.default_global::<Arrivals>().ticking.remove(&view);
            cx.notify(view);
        });
    })
    .detach();
}

/// One of the game's images, with its arrival. Styled as an `Img`.
pub struct Arriving {
    name: SharedString,
    image: Img,
    state: Box<dyn Fn(&mut App) -> State>,
    shaped: bool,
}

impl Arriving {
    pub fn new(name: String, image: Img, state: impl Fn(&mut App) -> State + 'static) -> Self {
        Self {
            name: name.into(),
            image,
            state: Box::new(state),
            shaped: true,
        }
    }

    /// Without a shape while it is awaited: for what is drawn over the game, or when
    /// something else is already in its place.
    pub fn without_shape(mut self) -> Self {
        self.shaped = false;
        self
    }

    fn paint_shape(&mut self, opacity: f32, bounds: Bounds<Pixels>, window: &mut Window) {
        let own = if bounds.size.height < SMALL {
            CORNER
        } else {
            px(0.)
        };
        let rem = window.rem_size();
        let corners = &self.image.style().corner_radii;
        let corner = |set: Option<AbsoluteLength>| set.map_or(own, |set| set.to_pixels(rem));
        let corners = Corners {
            top_left: corner(corners.top_left),
            top_right: corner(corners.top_right),
            bottom_right: corner(corners.bottom_right),
            bottom_left: corner(corners.bottom_left),
        };
        let color = theme::text().opacity(LIGHT * opacity);
        let corners = corners.clamp_radii_for_quad_size(bounds.size);
        window.paint_quad(fill(bounds, color).corner_radii(corners));
    }
}

impl Styled for Arriving {
    fn style(&mut self) -> &mut StyleRefinement {
        self.image.style()
    }
}

impl StyledImage for Arriving {
    fn image_style(&mut self) -> &mut ImageStyle {
        self.image.image_style()
    }
}

impl Element for Arriving {
    type RequestLayoutState = <Img as Element>::RequestLayoutState;
    type PrepaintState = (<Img as Element>::PrepaintState, Look);

    fn id(&self) -> Option<ElementId> {
        Element::id(&self.image)
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        self.image.source_location()
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        self.image.request_layout(id, inspector, window, cx)
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        // Out of sight, nothing is awaited, and no frame is asked for.
        let look = if window.content_mask().bounds.intersects(&bounds) {
            let (state, moves) = ((self.state)(cx), !cx.reduce_motion());
            let arrivals = cx.default_global::<Arrivals>();
            let look = arrivals.look(&self.name, state, Instant::now(), moves);
            if state == State::Ready && look != THERE {
                window.request_animation_frame();
            } else if state == State::Coming && self.shaped {
                if moves {
                    draw_again(TICK, window, cx);
                } else if look.shape == 0. {
                    draw_again(Duration::from_secs_f32(PATIENCE), window, cx);
                }
            }
            look
        } else {
            THERE
        };
        let hitbox = self
            .image
            .prepaint(id, inspector, bounds, layout, window, cx);
        (hitbox, look)
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        layout: &mut Self::RequestLayoutState,
        (hitbox, look): &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let own = self.image.style().opacity.unwrap_or(1.);
        if self.shaped && look.shape > 0. {
            self.paint_shape(own * look.shape, bounds, window);
        }
        if look.image < 1. {
            self.image.style().opacity = Some(own * look.image);
        }
        self.image
            .paint(id, inspector, bounds, layout, hitbox, window, cx);
    }
}

#[cfg(test)]
mod tests {
    // Not everything: `gpui_kit::test` would replace the usual `#[test]`.
    use super::{Arrivals, Duration, FADE, Instant, PATIENCE, State, THERE};

    #[test]
    fn an_image_already_there_does_not_arrive() {
        let mut arrivals = Arrivals::default();
        let look = arrivals.look(&"a".into(), State::Ready, Instant::now(), true);
        assert!(look == THERE && arrivals.known.is_empty());
    }

    #[test]
    fn a_shape_waits_then_gives_way_to_the_image() {
        let mut arrivals = Arrivals::default();
        let start = Instant::now();
        let mut at = |seconds: f32, state| {
            let now = start + Duration::from_secs_f32(seconds);
            arrivals.look(&"a".into(), state, now, true)
        };
        assert_eq!(at(0., State::Coming).shape, 0.);
        assert_eq!(at(PATIENCE * 0.9, State::Coming).shape, 0.);
        let shape = at(1., State::Coming).shape;
        assert!(shape > 0.);
        // No jump: the shape leaves from where it was.
        let first = at(2., State::Ready);
        assert_eq!((first.image, first.shape), (0., shape));
        let halfway = at(2. + FADE / 2., State::Ready);
        assert!(halfway.image > 0.4 && halfway.shape < shape);
        assert_eq!(at(2.1 + FADE, State::Ready), THERE);
        assert!(arrivals.known.is_empty());
    }

    #[test]
    fn nothing_holds_the_place_of_an_image_nobody_will_bring() {
        let mut arrivals = Arrivals::default();
        let (start, later) = (Instant::now(), Duration::from_secs(9));
        arrivals.look(&"a".into(), State::Absent, start, true);
        let look = arrivals.look(&"a".into(), State::Absent, start + later, true);
        assert_eq!((look.image, look.shape), (0., 0.));
    }

    #[test]
    fn without_animations_nothing_fades() {
        let mut arrivals = Arrivals::default();
        let (start, later) = (Instant::now(), Duration::from_secs(1));
        arrivals.look(&"a".into(), State::Coming, start, false);
        let look = arrivals.look(&"a".into(), State::Coming, start + later, false);
        assert_eq!((look.image, look.shape), (0., 1.));
        let look = arrivals.look(&"a".into(), State::Ready, start + later, false);
        assert_eq!(look, THERE);
    }
}
