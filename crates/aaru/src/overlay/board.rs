//! What is on display, from one frame to the next.

use std::time::{Duration, Instant};

use aaru_core::map::world::Player;
use gpui_kit::*;

use super::content::Display;
use super::drawing::{Drawing, Ui};
use super::layout::{Element as Part, Layout};
use super::motion::{Crossing, Motion};
use super::nearby::Shape;
use super::node::{Node, div};
#[cfg(windows)]
use super::system;
#[cfg(target_os = "linux")]
use super::x11;
use super::{Keys, REFRESH_IDLE};
use crate::glide::Glide;
use crate::settings::Settings;
use crate::text::Text;
use crate::theme;

/// Pace of the radar's zoom: most of it takes about half a second.
pub(super) const ZOOM: f32 = 5.;

/// The mouse's pointer over the game counts after this long.
pub(super) const POINTER: Duration = Duration::from_millis(700);

/// What is on display, and how it moves. Each place that shows it has its own.
pub(super) struct Board {
    pub(super) display: Display,
    pub(super) keys: Keys,
    pub(super) text: &'static Text,
    pub(super) layout: Layout,
    animated: bool,
    pub(super) motion: Motion,
    /// The player, between two of their positions.
    pub(super) walk: Option<Glide>,
    /// How far the radar shows, and when it last moved.
    pub(super) zoom: Option<(f32, Instant)>,
    /// See [`Ui`].
    pub(super) density: f32,
}

impl Default for Board {
    fn default() -> Self {
        Self {
            display: Display::default(),
            keys: Keys::default(),
            text: Text::of(Settings::default().language),
            layout: Layout::default(),
            animated: true,
            motion: Motion::default(),
            walk: None,
            zoom: None,
            density: 1.,
        }
    }
}

impl Board {
    /// What the game and the settings want on display. `None`: out of sight, where
    /// things are gone at once. True if it changes.
    pub(super) fn update(
        &mut self,
        display: Option<Display>,
        keys: Keys,
        settings: &Settings,
        animated: bool,
    ) -> bool {
        let text = Text::of(settings.language);
        let layout = settings.overlay_layout;
        self.animated = animated;
        let shown = display.is_some();
        let mut display = display.unwrap_or_default();
        if let (Some(buffs), Some(before)) = (&mut display.buffs, &self.display.buffs) {
            buffs.follow(before);
        }
        // What leaves fades where it was.
        if shown && !display.has_radar() {
            display.in_fight = self.display.in_fight;
        }
        if !shown || !self.animated {
            self.motion = Motion::default();
        } else if display != self.display {
            let crosses = display.in_fight != self.display.in_fight
                && display.has_radar()
                && self.display.has_radar()
                && layout.place(Part::FightRadar) != layout.radar;
            if crosses {
                self.motion.crossing = Some(Crossing {
                    from: self.motion.crossed(self.display.in_fight),
                    at: Instant::now(),
                });
            }
            self.motion.change(&self.display, &display);
        }
        self.follow(display.player(), shown);
        let changed = display != self.display
            || keys != self.keys
            || layout != self.layout
            || !std::ptr::eq(text, self.text);
        if changed {
            (self.display, self.keys, self.text) = (display, keys, text);
            self.layout = layout;
        }
        changed
    }

    /// Slides to where the player is now.
    pub(super) fn follow(&mut self, player: Option<Player>, shown: bool) {
        if !shown {
            self.walk = None;
        }
        // In place at once when it appears.
        if !shown || self.display.nearby.is_none() {
            self.zoom = None;
        }
        if let Some(player) = player
            && self.walk.is_none_or(|walk| walk.to != player)
        {
            let before = self.walk.filter(|_| self.animated);
            self.walk = Some(Glide::new(before.as_ref(), player));
        }
    }

    /// The player is between two positions, or the radar zooms. Drawn at `REFRESH`, not at
    /// every frame: it lasts as long as the walk, and the game needs the graphics card.
    pub(super) fn walking(&self) -> bool {
        let zooms = self.display.nearby.as_ref().is_some_and(|nearby| {
            let target = nearby.span(self.player().unwrap_or(nearby.player));
            self.zoom.is_some_and(|(span, _)| span != target)
        });
        let walks = self
            .walk
            .is_some_and(|walk| walk.progress() < 1. || walk.turns());
        zooms || walks && self.display.player().is_some()
    }

    /// Where to draw the player now.
    pub(super) fn player(&self) -> Option<Player> {
        self.walk.map(|walk| Player {
            at: walk.at(),
            facing: walk.facing(),
            ..walk.to
        })
    }

    /// Another target can be the nearest at once: the radar takes its time.
    pub(super) fn zoom(&mut self) {
        let Some(nearby) = &self.display.nearby else {
            return;
        };
        let target = nearby.span(self.player().unwrap_or(nearby.player));
        let from = self.zoom.filter(|_| self.animated);
        let span = from.map_or(target, |(span, at)| {
            let share = 1. - (-at.elapsed().as_secs_f32().min(0.1) * ZOOM).exp();
            let span = span * (target / span).powf(share);
            // Less than half a pixel.
            if (span / target - 1.).abs() < 0.003 {
                target
            } else {
                span
            }
        });
        self.zoom = Some((span, Instant::now()));
    }

    /// Call before drawing. True as long as something moves.
    pub(super) fn advance(&mut self) -> bool {
        self.zoom();
        if let Some(damage) = &self.display.damage {
            self.motion.bars.update(&damage.team, self.animated);
        } else {
            self.motion.bars.moved = None;
        }
        let settling = self.motion.settle();
        settling || self.circles()
    }

    /// The circle around the character is wide: it turns at every frame.
    fn circles(&self) -> bool {
        let shape = self.display.nearby.as_ref().map(|nearby| nearby.shape);
        shape.is_some_and(Shape::has_circle) && self.walk.is_some_and(|walk| walk.turns())
    }

    /// `game`: size of the game's picture.
    pub(super) fn draw(&self, game: Size<Pixels>) -> Node {
        let ui = Ui {
            density: self.density,
            ..Ui::new(game)
        };
        let drawing = Drawing {
            text: self.text,
            keys: self.keys,
            motion: &self.motion,
            layout: self.display.arranged(self.layout),
            radar: [self.layout.radar, self.layout.place(Part::FightRadar)],
            crossed: self.motion.crossed(self.display.in_fight),
            ui,
            screen: [game.width, game.height].map(|l| l / ui.px(1.)),
        };
        div()
            .absolute()
            .w(game.width)
            .h(game.height)
            .text_color(theme::text())
            .text_size(ui.px(13.))
            .children(drawing.elements(
                &self.display,
                self.player(),
                self.zoom.map(|(span, _)| span),
            ))
    }
}

/// The mouse's pointer over the game: the player is in a dialogue or a menu.
#[derive(Default)]
pub(super) struct Pointer {
    pub(super) since: Option<Instant>,
    /// It was seen hidden: showing means something.
    hides: bool,
    pub(super) looked: Option<Instant>,
    stays: bool,
    #[cfg(target_os = "linux")]
    follower: x11::Follower,
}

impl Pointer {
    /// Whether it has been there long enough: Alt shows it too, often for a moment.
    /// `visible`: `None` when the game is not in front, or when the system does not tell.
    pub(super) fn stays(&mut self, visible: Option<bool>, now: Instant) -> bool {
        self.hides |= visible == Some(false);
        let shows = self.hides && visible == Some(true);
        self.since = shows.then(|| self.since.unwrap_or(now));
        self.since.is_some_and(|since| now - since >= POINTER)
    }

    pub(super) fn look(&mut self) -> bool {
        if self.looked.is_none_or(|at| at.elapsed() >= REFRESH_IDLE) {
            self.looked = Some(Instant::now());
            #[cfg(windows)]
            let visible = system::pointer();
            #[cfg(target_os = "linux")]
            let visible = self.follower.place().and_then(|_| self.follower.pointer());
            #[cfg(not(any(windows, target_os = "linux")))]
            let visible = None;
            self.stays = self.stays(visible, Instant::now());
        }
        self.stays
    }
}
