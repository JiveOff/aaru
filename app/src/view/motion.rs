//! Short animations when what is on display changes.
//!
//! GPUI places everything on whole pixels: a slow movement looks like a low
//! frame rate, whatever the real one is. So movements here are short and quick,
//! and anything slow only changes in light or opacity.

use super::*;

/// Length of a movement, in seconds.
const LENGTH: f32 = 0.24;
/// Between two blocks that appear one after the other.
const STAGGER: f32 = 0.035;
/// Blocks further down arrive with this one.
const LAST_STEP: usize = 10;
const DISTANCE: f32 = 14.;

/// Progress from 0 to 1 of a motion (start, duration), fast then gentle.
pub(crate) fn smooth(time: f32, (start, length): (f32, f32)) -> f32 {
    let t = ((time - start) / length).clamp(0., 1.);
    1. - (1. - t).powi(3)
}

/// Something that has just appeared. `None`: nothing moves any more.
#[derive(Clone, Copy)]
pub(super) struct Entrance(Option<Instant>);

impl Entrance {
    fn now() -> Self {
        Self(Some(Instant::now()))
    }

    /// Progress, from 0 to 1, of the block in this place.
    pub(super) fn step(self, place: usize) -> f32 {
        let delay = place.min(LAST_STEP) as f32 * STAGGER;
        self.0
            .map_or(1., |at| smooth(at.elapsed().as_secs_f32(), (delay, LENGTH)))
    }

    fn over(self) -> bool {
        self.step(LAST_STEP) >= 1.
    }
}

/// What is moving in the window, outside the loading screen.
pub(super) struct Motion {
    /// The page, and whether it comes from below.
    page: Entrance,
    from_below: bool,
    /// The blocks inside the page.
    blocks: Entrance,
    /// The menu's highlight comes from this page.
    before: Option<Page>,
}

impl Motion {
    pub(super) fn new() -> Self {
        Self {
            page: Entrance(None),
            from_below: true,
            blocks: Entrance(None),
            before: None,
        }
    }

    pub(super) fn change_page(&mut self, from: Page, to: Page) {
        self.page = Entrance::now();
        self.blocks = self.page;
        self.from_below = to.rank() >= from.rank();
        self.before = Some(from);
    }

    /// Only the inside of the page changes, or the application opens.
    pub(super) fn change_blocks(&mut self) {
        self.blocks = Entrance::now();
    }

    /// Forgets what is over: without this, frames would be drawn for nothing.
    fn settle(&mut self) {
        if self.page.over() {
            self.page = Entrance(None);
            self.before = None;
        }
        if self.blocks.over() {
            self.blocks = Entrance(None);
        }
    }

    fn moving(&self) -> bool {
        self.page.0.is_some() || self.blocks.0.is_some()
    }
}

impl Page {
    /// The pages with a fixed place at the top of the menu.
    const MENU: [Self; 8] = [
        Self::Overview,
        Self::Live,
        Self::Training,
        Self::Characters,
        Self::Artifacts,
        Self::Achievements,
        Self::Wishes,
        Self::Exploration,
    ];

    pub(super) fn place(self) -> Option<usize> {
        Self::MENU.iter().position(|page| *page == self)
    }

    /// Order from top to bottom of the menu: past fights, then the settings.
    fn rank(self) -> (usize, i64) {
        match self {
            // The latest one is at the top.
            Self::Past(at) => (Self::MENU.len(), -at),
            Self::Settings => (Self::MENU.len() + 1, 0),
            _ => (self.place().unwrap_or_default(), 0),
        }
    }
}

impl Stats {
    /// Asks for the next frame as long as something moves, and only then.
    pub(super) fn animate(&mut self, window: &Window) {
        self.motion.settle();
        if self.entering() || self.motion.moving() {
            window.request_animation_frame();
        }
    }

    /// The blocks of the page on display.
    pub(super) fn blocks(&self) -> Entrance {
        if self.settings.animations {
            self.motion.blocks
        } else {
            Entrance(None)
        }
    }

    /// The page slides in from the side of the menu it is on.
    pub(super) fn turn(&self, content: impl IntoElement) -> Div {
        let shown = if self.settings.animations {
            self.motion.page.step(0)
        } else {
            1.
        };
        let side = if self.motion.from_below { 1. } else { -1. };
        div()
            .size_full()
            .relative()
            .top(px((1. - shown) * side * DISTANCE))
            .opacity(shown)
            .child(content)
    }

    /// The highlight behind the menu's current page, `pitch` apart. It slides
    /// from the previous one.
    pub(super) fn menu_highlight(&self, pitch: f32) -> Option<Div> {
        let to = self.page.place()? as f32;
        let shown = if self.settings.animations {
            self.motion.page.step(0)
        } else {
            1.
        };
        let from = self.motion.before.and_then(Page::place);
        let place = from.map_or(to, |from| from as f32 + (to - from as f32) * shown);
        Some(
            div()
                .absolute()
                .top(px(8. + place * pitch))
                .left_2()
                .right_2()
                .h(px(MENU_ROW))
                .rounded(px(6.))
                .bg(theme::selected())
                .when(from.is_none(), |this| this.opacity(shown)),
        )
    }

    /// The inside of the page comes in again.
    pub(super) fn change_blocks(&mut self) {
        if self.settings.animations {
            self.motion.change_blocks();
        }
    }

    pub(super) fn set_animations(&mut self, on: bool, cx: &mut Context<Self>) {
        self.settings.animations = on;
        // The ready-made components follow this one.
        cx.set_reduce_motion(!on);
        self.save();
        cx.notify();
    }
}

/// A block that comes up into place.
pub(super) fn rise(shown: f32, child: impl IntoElement) -> Div {
    div()
        .flex_shrink_0()
        .relative()
        .top(px((1. - shown) * DISTANCE))
        .opacity(shown)
        .child(child)
}

#[cfg(test)]
mod tests {
    // Not everything: `gpui_kit::test` would replace the usual `#[test]`.
    use super::{Duration, Entrance, Instant, LAST_STEP, LENGTH, Motion, Page, STAGGER};

    #[test]
    fn everything_arrives_then_stops() {
        let mut motion = Motion::new();
        assert!(!motion.moving());
        motion.change_page(Page::Overview, Page::Characters);
        assert!(motion.moving() && motion.from_below);
        assert!(motion.blocks.step(3) <= motion.blocks.step(0));
        // Long lists wait no longer than the last step.
        assert!(LAST_STEP as f32 * STAGGER + LENGTH < 0.6);
        let long_ago = Instant::now().checked_sub(Duration::from_secs(1));
        motion.page = Entrance(long_ago);
        motion.blocks = Entrance(long_ago);
        assert_eq!(motion.blocks.step(1000), 1.);
        motion.settle();
        assert!(!motion.moving());
    }

    #[test]
    fn pages_follow_the_order_of_the_menu() {
        let mut motion = Motion::new();
        let mut below = |from, to| {
            motion.change_page(from, to);
            motion.from_below
        };
        assert!(below(Page::Overview, Page::Settings));
        assert!(!below(Page::Settings, Page::Past(5)));
        assert!(!below(Page::Past(5), Page::Past(9)));
        assert!(below(Page::Exploration, Page::Past(9)));
        assert!(!below(Page::Artifacts, Page::Characters));
    }
}
