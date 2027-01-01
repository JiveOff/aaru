//! Logo and icons embedded in the executable, and the game's images kept on this computer.

use std::borrow::Cow;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::thread;

use aaru_core::online::images::{self, Store};
use anyhow::Result;
use gpui_kit::assets::AllAssets;
use gpui_kit::{AssetSource, SharedString};
use rust_embed::RustEmbed;

use crate::engine::{Model, lock};
use crate::setup;

/// Aaru's logo, and the game behind the question about the chests. The .ico is made from aaru.svg.
#[derive(RustEmbed)]
#[folder = "assets"]
#[include = "logo/*.svg"]
#[include = "logo/tray*.png"]
#[include = "onboarding/*.webp"]
#[include = "emotes/*.webp"]
struct Logo;

pub const LOGO: &str = "logo/aaru.svg";
/// Small ones, as in the notification area. The vector one is drawn large, then shrunk:
/// at this size its edges would be jagged.
pub const TRAY: &str = "logo/tray.png";
pub const TRAY_FIGHT: &str = "logo/tray-fight.png";
/// A screenshot beside Starfell Lake, cut to what the question about
/// the chests shows: no identifier on it. The only image of the game in the program.
pub const GAME: &str = "onboarding/game.webp";
/// Outlined, for large sizes. Takes the colour of the text.
pub const LOGO_LINE: &str = "logo/aaru-line.svg";
/// Outlined and simplified, drawn on the same grid as the other icons.
pub const LOGO_ICON: &str = "logo/aaru-icon.svg";

/// Folder of the emotes, and the only one: "GAMBA", from 7TV. In the program: no
/// request to 7TV. Not under Aaru's license: see `NOTICE.md`.
pub const EMOTES: &str = "emotes";
pub const GAMBA: &str = "gamba";
/// It is one image, with its frames from top to bottom, all square. They rock
/// and hop already, as GPUI cannot turn an image.
pub const GAMBA_FRAMES: u32 = 30;

/// Never an image: an image that is not there yet must not be asked for by its
/// name, since GPUI remembers failures.
const NOTHING: &str = "images/none";

static STORE: LazyLock<Option<Store>> =
    LazyLock::new(|| setup::images().map(|folder| Store::open(&folder)));

/// Drawn like the game's images, without ever being asked for.
fn emote(name: &str) -> Option<Vec<u8>> {
    let known = name.split_once('/') == Some((EMOTES, GAMBA));
    let file = known.then(|| Logo::get("emotes/gamba.webp"))??;
    Some(file.data.into_owned())
}

/// The cover of the Miliastra's stage where the player is, never written to disk.
static COVER: Mutex<Option<(String, Vec<u8>)>> = Mutex::new(None);

/// Folder of the covers.
pub const STAGES: &str = "stages";

pub fn set_cover(stage: u64, bytes: Vec<u8>) {
    *COVER.lock().unwrap_or_else(PoisonError::into_inner) =
        Some((format!("{STAGES}/{stage}"), bytes));
}

fn cover(name: &str) -> Option<Vec<u8>> {
    let cover = COVER.lock().unwrap_or_else(PoisonError::into_inner);
    let (of, bytes) = cover.as_ref()?;
    (of == name).then(|| bytes.clone())
}

fn has_cover(name: &str) -> bool {
    let cover = COVER.lock().unwrap_or_else(PoisonError::into_inner);
    cover.as_ref().is_some_and(|(of, _)| of == name)
}

/// Whether this image is there, such as "avatars/10000087". Otherwise, it is
/// downloaded and will be soon.
pub fn has_image(name: &str) -> bool {
    emote(name).is_some() || has_cover(name) || STORE.as_ref().is_some_and(|store| store.has(name))
}

/// Whether an image that is not there yet is being downloaded.
pub fn is_coming(name: &str) -> bool {
    STORE.as_ref().is_some_and(|store| store.is_coming(name))
}

/// How many times this image was found damaged on the disk, or the site's answer for it was
/// unreadable. To count before asking whether it is there: a failure to read it is only worth
/// remembering while this stays the same.
pub fn damages(name: &str) -> usize {
    STORE.as_ref().map_or(0, |store| store.damages(name))
}

/// What to give to `img`. Draws nothing until the image is there.
pub fn image(name: &str) -> String {
    if has_image(name) {
        format!("images/{name}")
    } else {
        NOTHING.into()
    }
}

pub fn read_image(name: &str) -> Option<Vec<u8>> {
    load(name)
}

/// The same, downloaded now if it is not there: never from the window's thread.
pub fn get_image() -> impl Fn(&str) -> Option<Vec<u8>> + Sync {
    let ask = images::online();
    move |name| emote(name).or_else(|| STORE.as_ref()?.get(name, &ask))
}

/// Downloads what is shown, in the background, until `stop` becomes true.
pub fn download(model: &Arc<Mutex<Model>>, stop: &Arc<AtomicBool>) {
    let (model, stop) = (model.clone(), stop.clone());
    thread::spawn(move || {
        if let Some(store) = STORE.as_ref() {
            store.serve(&stop, images::online(), || lock(&model).touch());
        }
    });
}

/// One of the game's images, if it is there.
pub fn load(name: &str) -> Option<Vec<u8>> {
    emote(name)
        .or_else(|| cover(name))
        .or_else(|| STORE.as_ref()?.load(name))
}

pub struct Files;

impl AssetSource for Files {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match path.strip_prefix("images/") {
            Some(name) => Ok(load(name).map(Cow::Owned)),
            None => match Logo::get(path) {
                Some(file) => Ok(Some(file.data)),
                None => AllAssets.load(path),
            },
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        AllAssets.list(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_logo_is_inside_the_program() {
        for path in [LOGO, LOGO_LINE, LOGO_ICON] {
            let file = Files.load(path).unwrap();
            assert!(file.is_some_and(|data| data.starts_with(b"<svg")), "{path}");
        }
        let game = Files.load(GAME).unwrap().unwrap();
        assert!(images::decode(&game, false).is_some());
        let film = load("emotes/gamba").unwrap();
        let film = images::decode(&film, false).unwrap();
        let size = film.buffer().dimensions();
        assert_eq!(size.0 * GAMBA_FRAMES, size.1);
        assert!(has_image("emotes/gamba") && load("emotes/other").is_none());
        for path in [TRAY, TRAY_FIGHT] {
            let file = Files.load(path).unwrap();
            assert!(
                file.is_some_and(|data| data.starts_with(b"\x89PNG")),
                "{path}"
            );
        }
    }
}
