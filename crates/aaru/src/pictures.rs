//! The game's images once decoded. GPUI would keep every one of them until Aaru closes:
//! a character's artwork alone takes 3 to 4 MB of memory.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use aaru_core::combat::buffs::{Buff, Origin};
use aaru_core::online::images::TALENTS;
use gpui_kit::*;

use crate::arrival::{Arriving, State};
use crate::assets::{damages, has_image, image, is_coming};

/// Decoded images kept once they are no longer shown: the overview takes about 20 MB.
const KEPT_BYTES: usize = 32 * 1024 * 1024;
/// Images drawn this long before the last one, or less, may be on display with it. The time
/// since then says nothing: a page that does not change is not drawn again.
const SAME_PAGE: Duration = Duration::from_millis(500);

type Loaded = Option<Result<Arc<RenderImage>, ImageCacheError>>;

/// Its path, and how many times its file was found damaged: once downloaded again, it is
/// another image, and the failure of the first one is not its own.
type Key = (SharedString, usize);

#[derive(Default)]
struct Pictures(HashMap<Key, Decoded>);

impl Global for Pictures {}

struct Decoded {
    item: ImageCacheItem,
    used: Instant,
    /// 0 until it is decoded.
    bytes: usize,
}

fn key(name: &str) -> Key {
    let damaged = damages(name);
    (image(name).into(), damaged)
}

/// One of the game's images. Until it is there, a grey shape holds its place.
pub fn picture(folder: &str, name: impl std::fmt::Display) -> Arriving {
    let name = format!("{folder}/{name}");
    let ready = has_image(&name);
    let key = key(&name);
    let shown = img({
        let key = key.clone();
        move |window: &mut Window, cx: &mut App| {
            entry(&key, cx, |decoded| decoded.item.use_image(window))
        }
    });
    let asked = name.clone();
    Arriving::new(name, shown, move |cx| {
        if !ready {
            return if is_coming(&asked) {
                State::Coming
            } else {
                State::Absent
            };
        }
        match entry(&key, cx, |decoded| decoded.item.get()) {
            Some(Ok(_)) => State::Ready,
            Some(Err(_)) => State::Absent,
            None => State::Coming,
        }
    })
}

/// Folder and name of the image of what a buff comes from: weapon, set or talent.
pub fn of_buff(buff: &Buff) -> Option<(&'static str, String)> {
    match buff.origin() {
        Some(Origin::Weapon(id)) => Some(("weapons", id.to_string())),
        // Some sets have no flower.
        Some(Origin::Set(id)) => {
            let mut slots = (0..5).map(|slot| format!("{id}_{slot}"));
            let name = slots.find(|name| has_image(&format!("artifacts/{name}")));
            name.map(|name| ("artifacts", name))
        }
        _ => buff.talent_image().map(|name| (TALENTS, name.to_owned())),
    }
}

pub fn prepare(folder: &str, name: impl std::fmt::Display, cx: &mut App) {
    let key = key(&format!("{folder}/{name}"));
    entry(&key, cx, |picture| picture.item.get());
}

fn entry(key: &Key, cx: &mut App, get: impl FnOnce(&Decoded) -> Loaded) -> Loaded {
    if !cx.default_global::<Pictures>().0.contains_key(key) {
        let item = ImageCacheItem::new(&Resource::Embedded(key.0.clone()), cx);
        let picture = Decoded {
            item,
            used: Instant::now(),
            bytes: 0,
        };
        let pictures = cx.default_global::<Pictures>();
        pictures.0.insert(key.clone(), picture);
    }
    let picture = cx.default_global::<Pictures>().0.get_mut(key)?;
    picture.used = Instant::now();
    let loaded = get(picture);
    if picture.bytes == 0
        && let Some(Ok(image)) = &loaded
    {
        picture.bytes = image.as_bytes(0).map_or(0, <[u8]>::len);
        // Once everything on the page has been asked for.
        cx.defer(forget_old_ones);
    }
    loaded
}

fn forget_old_ones(cx: &mut App) {
    let pictures = cx.default_global::<Pictures>();
    let known = pictures.0.iter();
    let known = known.map(|(key, p)| (key.clone(), p.used, p.bytes));
    for key in too_many(known.collect()) {
        let gone = cx.default_global::<Pictures>().0.remove(&key);
        if let Some(Ok(image)) = gone.and_then(|picture| picture.item.get()) {
            cx.drop_image(image, None);
        }
    }
}

/// Which images to forget, the ones not shown for the longest time first.
pub fn too_many<T>(mut known: Vec<(T, Instant, usize)>) -> Vec<T> {
    let mut total: usize = known.iter().map(|(.., bytes)| bytes).sum();
    known.sort_by_key(|(_, used, _)| *used);
    let Some((_, last, _)) = known.last() else {
        return Vec::new();
    };
    let last = *last;
    let mut gone = Vec::new();
    for (name, used, bytes) in known {
        if total <= KEPT_BYTES || last.duration_since(used) < SAME_PAGE {
            break;
        }
        // Still being decoded: nothing to gain.
        if bytes > 0 {
            total -= bytes;
            gone.push(name);
        }
    }
    gone
}

#[cfg(test)]
mod tests {
    // Not all of `super`: GPUI has a `test` of its own.
    use super::{Duration, Instant, KEPT_BYTES, too_many};

    const LARGE: usize = KEPT_BYTES / 4;

    #[test]
    fn the_oldest_images_are_forgotten_first() {
        let start = Instant::now();
        let at = |s| start + Duration::from_secs(s);
        let known = vec![
            ("recent", at(9), LARGE),
            ("old", at(1), LARGE),
            ("loading", at(0), 0),
            ("oldest", at(0), LARGE),
            ("middle", at(5), LARGE),
            ("newest", at(20), LARGE),
        ];
        assert_eq!(too_many(known), ["oldest"]);
        let few = vec![("a", at(0), LARGE), ("b", at(1), LARGE)];
        assert!(too_many(few).is_empty());
    }

    #[test]
    fn what_is_on_display_stays_whatever_its_size() {
        let now = Instant::now();
        let shown = (0..9).map(|i| (i, now, LARGE)).collect();
        assert!(too_many(shown).is_empty());
    }
}
