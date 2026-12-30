//! The light that goes along a line while the wishes or the history are read: nobody knows how
//! many lines are to come, so it tells no progress.

use std::sync::LazyLock;
use std::time::{Duration, Instant};

use gpui_kit::*;

use crate::arrival::{TICK, draw_again};
use crate::theme;

const HEIGHT: f32 = 2.;
/// From one end to the other, in seconds.
const LAP: f32 = 1.4;
/// Before the next one, in seconds.
const REST: f32 = 0.25;
/// Length of the light, for a line of 1.
const LIGHT: f32 = 0.3;

static START: LazyLock<Instant> = LazyLock::new(Instant::now);

/// Where the light starts, from `-LIGHT` to 1.
fn position(elapsed: Duration) -> f32 {
    let lap = (elapsed.as_secs_f32() % (LAP + REST) / LAP).min(1.);
    ease_in_out(lap) * (1. + LIGHT) - LIGHT
}

/// Along the bottom of its parent, which has to be `relative`.
pub(super) fn sweep() -> impl IntoElement {
    let paint = |line: Bounds<Pixels>, (), window: &mut Window, cx: &mut App| {
        let half = line.size.width * (LIGHT / 2.);
        let left = line.left() + line.size.width * position(START.elapsed());
        let light = theme::yellow();
        let ends = [light.opacity(0.), light, light.opacity(0.)];
        window.with_content_mask(Some(ContentMask { bounds: line }), |window| {
            for (i, colors) in ends.windows(2).enumerate() {
                let origin = point(left + half * i as f32, line.top());
                let gradient = linear_gradient(
                    90.,
                    linear_color_stop(colors[0], 0.),
                    linear_color_stop(colors[1], 1.),
                );
                window.paint_quad(fill(
                    Bounds::new(origin, size(half, line.size.height)),
                    gradient,
                ));
            }
        });
        draw_again(TICK, window, cx);
    };
    canvas(|_, _, _| (), paint)
        .absolute()
        .left_0()
        .right_0()
        .bottom_0()
        .h(px(HEIGHT))
}

/// On its own, where there is no line to follow.
pub(super) fn swept_line() -> impl IntoElement {
    div()
        .relative()
        .mt_2()
        .w(px(180.))
        .h(px(HEIGHT))
        .bg(theme::border())
        .child(sweep())
}

#[cfg(test)]
mod tests {
    use super::{Duration, LAP, LIGHT, REST, position};

    #[test]
    fn goes_from_one_end_to_the_other_then_again() {
        let at = |seconds| position(Duration::from_secs_f32(seconds));
        assert!((at(0.) + LIGHT).abs() < 1e-3);
        assert!(at(LAP / 2.) > 0. && at(LAP / 2.) < 1.);
        assert!((at(LAP + REST / 2.) - 1.).abs() < 1e-3);
        assert!(at(LAP + REST + 0.1) < 0.);
    }
}
