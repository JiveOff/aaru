//! What is drawn over the game: DPS, damage and team, the last actions played, and the
//! next action of a rotation.
//! The player chooses where, see `layout`.

mod board;
pub mod buffs;
mod content;
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod cut;
mod drawing;
mod guide;
mod land;
pub mod layout;
#[cfg(target_os = "linux")]
pub mod linux;
mod motion;
pub mod nearby;
mod node;
mod pity;
mod preview;
#[cfg(windows)]
mod system;
#[cfg(test)]
mod tests;
pub mod web;
#[cfg(target_os = "linux")]
mod x11;

use std::sync::Arc;
use std::time::Duration;

use aaru_core::map::world::Player;
use aaru_core::names::Names;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;
#[cfg(target_os = "linux")]
pub use linux::application;
#[cfg(target_os = "linux")]
pub use linux::open;
use node::{Child, Node, div, h_flex, v_flex};

use self::board::{Board, Pointer};
use self::content::{Display, color, fighting, on_display};
use self::cut::Cuts;
use self::drawing::{Drawing, Ui, faint, panel};
use self::motion::progress;
pub use self::preview::{DEMO, Preview, Recorded};
use crate::engine::{Engine, Model};
use crate::settings::Settings;
use crate::text::Text;
use crate::theme;
use crate::view::Stats;

/// Elsewhere, it is drawn in checking builds, over nothing.
pub const AVAILABLE: bool = cfg!(any(windows, target_os = "linux", feature = "driver"));

const REFRESH: Duration = Duration::from_millis(33);

/// While there is nothing to draw.
const REFRESH_IDLE: Duration = Duration::from_millis(200);

/// The game needs the graphics card more than the overlay does: no more than
/// about 60 to 80 frames per second, whatever the screen's rate. This is for any
/// window without the focus, as the overlay always is. GPUI's own limit there is
/// 30 frames per second, which shows.
pub const SHORTEST_FRAME: Duration = Duration::from_millis(12);

const NEW_STEP: f32 = 0.18;

/// Window size for which the game draws its interface at full size.
pub const FULL_SIZE: (f32, f32) = (1920., 1080.);

/// All of the overlay's window, for `Overlay::area`.
const WHOLE: [f32; 4] = [0., 0., 1., 1.];

/// Height of a character's row.
const ROW: f32 = 32.;

/// Lines of text above the rows, and the space under them.
const TITLE: [f32; 3] = [34., 20., 8.];

const DAMAGE_PADDING: f32 = 14.;

const DAMAGE_WIDTH: f32 = 330.;

const ACTION: [f32; 2] = [236., 92.];

const SHOWN_BEFORE: usize = 3;

const SHOWN_AFTER: usize = 4;

/// Room for the last actions, which rarely fill it.
const LOG: [f32; 2] = [700., 62.];

const LOG_PADDING: f32 = 6.;

const LOG_FACE: f32 = 36.;

const TURN_PADDING: f32 = 13.;

const TURN_GAP: f32 = 9.;

const WORD_GAP: f32 = 7.;

/// What is printed on the keys of the player's keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Keys {
    skill: char,
    burst: char,
    slots: [char; 4],
}

impl Default for Keys {
    fn default() -> Self {
        Self {
            skill: 'E',
            burst: 'Q',
            slots: ['1', '2', '3', '4'],
        }
    }
}

#[cfg(windows)]
impl Keys {
    fn all_mut(&mut self) -> impl Iterator<Item = &mut char> {
        [&mut self.skill, &mut self.burst]
            .into_iter()
            .chain(&mut self.slots)
    }
}

pub struct Overlay {
    engine: Arc<Engine>,
    stats: WeakEntity<Stats>,
    board: Board,
    /// Where the game is in this window: left, top, width and height, in shares of it.
    area: [f32; 4],
    /// When the window has to be cut to what it draws.
    cuts: Option<Cuts>,
    /// Size of the game's picture, once told to `stats`.
    game: Option<[u32; 2]>,
}

/// On Linux, it depends on what the overlay needs.
#[cfg(not(target_os = "linux"))]
pub fn application(_: &Settings) -> Application {
    gpui_kit::application()
}

/// Opens the overlay's window. It stays open from then on, and shows nothing
/// while the setting is off or the game is not in front.
#[cfg(not(target_os = "linux"))]
pub fn open(engine: Arc<Engine>, stats: WeakEntity<Stats>, cx: &mut App) {
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            Point::default(),
            size(px(FULL_SIZE.0), px(FULL_SIZE.1)),
        ))),
        titlebar: None,
        focus: false,
        // Windows shows it over the game, in `Follower`.
        show: !cfg!(windows),
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        inactive_frame_interval: Some(SHORTEST_FRAME),
        window_background: WindowBackgroundAppearance::Transparent,
        ..WindowOptions::default()
    };
    let opened = cx.open_window(options, move |window, cx| {
        cx.new(|cx| {
            Overlay::follow(window, cx);
            Overlay::new(engine, stats)
        })
    });
    cx.spawn(async move |_| {
        if let Err(e) = opened.await {
            eprintln!("cannot open the overlay: {e:#}");
        }
    })
    .detach();
}

impl Overlay {
    #[cfg(not(target_os = "linux"))]
    #[cfg_attr(not(windows), expect(unused_variables))]
    fn follow(window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(windows)]
        let mut follower = system::Follower::new(window);
        cx.spawn(async move |this, cx| {
            let mut wanted = false;
            let mut pointer = Pointer::default();
            loop {
                // Between two updates, as `follow` requires.
                #[cfg(windows)]
                let (shown, keys) = follower.as_mut().map_or_else(Default::default, |f| {
                    let shown = f.follow(wanted);
                    (shown, if shown { f.keys() } else { Keys::default() })
                });
                #[cfg(not(windows))]
                let (shown, keys) = (wanted, Keys::default());
                let pointer = pointer.look();
                let refreshed = this.update(cx, |this, cx| this.refresh(shown, keys, pointer, cx));
                let Ok((on, moving)) = refreshed else {
                    break;
                };
                wanted = on;
                let wait = if shown && moving {
                    REFRESH
                } else {
                    REFRESH_IDLE
                };
                cx.background_executor().timer(wait).await;
            }
        })
        .detach();
    }

    fn new(engine: Arc<Engine>, stats: WeakEntity<Stats>) -> Self {
        Self {
            engine,
            stats,
            board: Board::default(),
            area: WHOLE,
            cuts: None,
            game: None,
        }
    }

    #[cfg(target_os = "linux")]
    fn set_area(&mut self, area: [f32; 4], cx: &mut Context<Self>) {
        if self.area != area {
            self.area = area;
            cx.notify();
        }
    }

    /// Where something is drawn, in pixels of the screen, when `wanted`.
    #[cfg(target_os = "linux")]
    fn strips(
        &mut self,
        wanted: bool,
        density: f32,
        cx: &mut Context<Self>,
    ) -> Option<Vec<cut::Strip>> {
        if self.cuts.is_some() != wanted {
            self.cuts = wanted.then(Cuts::default);
            cx.notify();
        }
        self.cuts.as_ref().map(|cuts| cuts.strips(density))
    }

    /// The preview of the settings has the shape of the game's picture.
    fn tell_size(&mut self, game: Size<Pixels>, density: f32, cx: &mut Context<Self>) {
        let size = [game.width, game.height].map(|side| (side / px(1.) * density).round() as u32);
        if self.game.replace(size) == Some(size) {
            return;
        }
        let stats = self.stats.clone();
        cx.defer(move |cx| {
            let _ = stats.update(cx, |stats, cx| stats.saw_game(size, cx));
        });
    }

    fn refresh(
        &mut self,
        shown: bool,
        keys: Keys,
        pointer: bool,
        cx: &mut Context<Self>,
    ) -> (bool, bool) {
        let Some(stats) = self.stats.upgrade() else {
            return (false, false);
        };
        let stats = stats.read(cx);
        let settings = stats.settings();
        let display = shown.then(|| on_display(&self.engine, stats, settings.overlay, pointer));
        let wanted = stats.wants_overlay();
        let changed = self.board.update(display, keys, settings, stats.animated());
        let walking = self.board.walking();
        if changed || walking {
            cx.notify();
        }
        (wanted, walking || self.board.display.moving())
    }
}

impl Render for Overlay {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = window.viewport_size();
        let [left, top, width, height] = self.area;
        let game = size(viewport.width * width, viewport.height * height);
        self.board.density = window.scale_factor();
        if self.board.display != Display::default() {
            self.tell_size(game, window.scale_factor(), cx);
        }
        if self.board.advance() {
            window.request_animation_frame();
        }
        let drawn = self.board.draw(game);
        if let Some(cuts) = &self.cuts {
            cuts.clear();
        }
        let drawn = drawn.left(viewport.width * left).top(viewport.height * top);
        let whole = div().relative().size_full().child(drawn);
        let font = cx.theme().font_family.clone();
        whole.element(self.cuts.as_ref()).font_family(font)
    }
}
