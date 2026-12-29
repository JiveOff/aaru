//! The overlay as a web page, for OBS: the same drawing as over the game, written in HTML.

use std::sync::Arc;

use aaru_core::page::{self, Page};
use gpui_kit::{Context, Task, px, size};
use serde::{Deserialize, Serialize};

use super::{Board, Keys, Pointer, Preview, REFRESH, REFRESH_IDLE, SHORTEST_FRAME, Scene, scene};
use crate::assets;
use crate::engine::Engine;
use crate::view::Stats;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Streaming {
    pub on: bool,
    pub port: u16,
}

impl Default for Streaming {
    fn default() -> Self {
        Self {
            on: false,
            port: 22781,
        }
    }
}

impl Streaming {
    pub fn address(&self) -> String {
        page::address(self.port)
    }
}

/// The page being served. Dropping it closes it.
#[derive(Default)]
pub struct Stream {
    task: Option<Task<()>>,
    /// Why it could not start.
    pub error: Option<String>,
    /// Shows a made-up fight while there is no real one. Never saved: it must not come
    /// back during a stream.
    pub example: bool,
}

impl Stream {
    pub fn new(wanted: &Streaming, engine: &Arc<Engine>, cx: &mut Context<Stats>) -> Self {
        if !wanted.on {
            return Self::default();
        }
        match Page::start(wanted.port, assets::load) {
            Ok(page) => Self {
                task: Some(draw(page, engine.clone(), cx)),
                ..Self::default()
            },
            Err(e) => Self {
                error: Some(format!("{e:#}")),
                ..Self::default()
            },
        }
    }

    pub fn is_open(&self) -> bool {
        self.task.is_some()
    }
}

/// Unlike the window over the game, it stays when the game is not in front: OBS keeps
/// showing the game too.
fn draw(page: Page, engine: Arc<Engine>, cx: &mut Context<Stats>) -> Task<()> {
    cx.spawn(async move |stats, cx| {
        let mut board = Board::default();
        let mut pointer = Pointer::default();
        loop {
            let screens = page.screens();
            let mut wait = REFRESH_IDLE;
            if screens.is_empty() {
                board = Board::default();
            } else {
                let pointer = pointer.look();
                let updated = stats.read_with(cx, |stats, _| {
                    let mut scene = scene(&engine, stats, true, pointer);
                    if scene == Scene::default() && stats.stream().example {
                        let model = engine.model();
                        scene = Preview::new(&model, stats.settings(), stats.names()).scene();
                    }
                    board.update(Some(scene), keys(), stats.settings(), stats.animated());
                });
                if updated.is_err() {
                    break;
                }
                let moves = board.advance();
                for screen in screens {
                    let [width, height] = screen.map(|side| px(side.into()));
                    page.show(screen, board.draw(size(width, height)).html(px(16.)));
                }
                if moves {
                    wait = SHORTEST_FRAME;
                } else if board.walking() || board.scene.moving() {
                    wait = REFRESH;
                }
            }
            cx.background_executor().timer(wait).await;
        }
    })
}

/// The game's window is not looked for here: Aaru's own keyboard is most likely the same.
fn keys() -> Keys {
    #[cfg(windows)]
    return super::system::keys(0);
    #[cfg(not(windows))]
    Keys::default()
}
