//! The game's images: each is downloaded the first time it is shown, then kept on
//! this computer. `data/images.json` says where they are.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, LazyLock, Mutex, MutexGuard, PoisonError, RwLock};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context, Result};
use image::imageops::FilterType;
pub use image::{Frame, RgbaImage};
use image::{ImageFormat, ImageReader, Limits};
use serde::Deserialize;

use crate::map::{self, MAPS};

/// Enough to go fast without weighing on the site.
const WORKERS: usize = 3;
/// Largest file accepted: the heaviest is about 3 MB.
const MAX_BYTES: u64 = 20 * 1024 * 1024;
const MAX_SIDE: u32 = 8192;
/// Before asking again for an image that the site does not have.
const ASK_AGAIN: Duration = Duration::from_secs(7 * 24 * 3600);
/// After a failure, doubled each time.
const RETRY: (Duration, Duration) = (Duration::from_secs(5), Duration::from_secs(300));
/// Unreadable answers for the same image before giving it up until the next launch.
const TRIES: usize = 3;
const LOOK_EVERY: Duration = Duration::from_millis(200);

#[derive(Deserialize)]
struct Catalog {
    site: String,
    folders: HashMap<String, Folder>,
}

#[derive(Deserialize)]
struct Folder {
    /// Larger images are shrunk to this width.
    width: u32,
    /// Name here -> path on the site.
    files: HashMap<String, String>,
}

static CATALOG: LazyLock<Catalog> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../../data/images.json")).expect("data/images.json")
});

/// Folder of the talents' images, named as on the site: `data/images.json` does not
/// list them, `wiki` gives their names.
pub const TALENTS: &str = "talents";
const TALENT_WIDTH: u32 = 72;

/// Folders of the upcoming characters' images: where they are, their width, and how
/// their names begin. They stay in memory: nothing about these characters is kept.
const UPCOMING: [(&str, &str, u32, &str); 3] = [
    (UPCOMING_AVATARS, "avataricon", 92, "UI_AvatarIcon_"),
    (UPCOMING_SPLASH, "gachaimg", 1400, "UI_Gacha_AvatarImg_"),
    (UPCOMING_TALENTS, "skills", 72, ""),
];
const UPCOMING_SITE: &str = "https://api.lunaris.moe/data/assets";
pub const UPCOMING_AVATARS: &str = "upcoming-avatars";
pub const UPCOMING_SPLASH: &str = "upcoming-splash";
pub const UPCOMING_TALENTS: &str = "upcoming-talents";

/// Folder of the images of the chests, and where they are.
pub const CHESTS: &str = "chests";
const CHESTS_SITE: &str = "https://act-webstatic.hoyoverse.com/map_manage";
const CHEST_WIDTH: u32 = 72;
const CHEST_FILES: [(&str, &str); 6] = [
    (
        "common",
        "20240726/35cf41aad7620ce6d5dc516defb967f7_7806440070871726330",
    ),
    (
        "exquisite",
        "20240726/8cd1c9d66f0adf4b34a7dfcf7715c99f_1064467135939485371",
    ),
    (
        "precious",
        "20240726/1556afa613e0cb0e8c8f93222ad504da_4646723101390558864",
    ),
    (
        "luxurious",
        "20240726/3c110f9d0de63330f592ba922952d776_784803524970068534",
    ),
    (
        "remarkable",
        "20240726/a883a243fe84f9f7be605b713ece1273_7582172183824672745",
    ),
    (
        "mora",
        "20250424/176228ac2c228aa5f920d26c730d9e5d_8043728017195891852",
    ),
];

/// Folder of the icons that the official map gives to its points.
pub const LABELS: &str = "labels";
/// Where they are: the first letter of a name here says which site.
const LABEL_SITES: [(&str, &str); 4] = [
    ("w", "https://act-webstatic.hoyoverse.com/map_manage/"),
    ("a", "https://act.hoyoverse.com/map_manage/"),
    ("u", "https://upload-static.hoyoverse.com/map_manage/"),
    ("f", "https://act-upload.hoyoverse.com/map_manage/"),
];

/// Folder of the plans of the floors, named like the icons.
pub const PLANS: &str = "floors";

/// Name here of an icon given by the official map, such as "labels/w-20240726-5de5e4_36".
pub fn label_name(url: &str) -> Option<String> {
    name_in(LABELS, url)
}

pub(crate) fn floor_name(url: &str) -> Option<String> {
    name_in(PLANS, url)
}

fn name_in(folder: &str, url: &str) -> Option<String> {
    let mut sites = LABEL_SITES.iter();
    let (site, path) = sites.find_map(|(site, start)| Some((site, url.strip_prefix(start)?)))?;
    let (day, file) = path.strip_suffix(".png")?.split_once('/')?;
    let name = format!("{folder}/{site}-{day}-{file}");
    find(&name).is_some().then_some(name)
}

fn label_url(name: &str) -> Option<String> {
    let mut parts = name.split('-');
    let (site, day, file) = (parts.next()?, parts.next()?, parts.next()?);
    let known = parts.next().is_none()
        && day.len() == 8
        && day.bytes().all(|b| b.is_ascii_digit())
        && !file.is_empty()
        && is_plain(file);
    let (_, start) = LABEL_SITES.iter().find(|(known, _)| *known == site)?;
    known.then(|| format!("{start}{day}/{file}.png"))
}

fn upcoming(folder: &str) -> Option<&'static (&'static str, &'static str, u32, &'static str)> {
    UPCOMING.iter().find(|(name, ..)| *name == folder)
}

fn in_memory(name: &str) -> bool {
    let folder = name.split_once('/').map(|(folder, _)| folder);
    folder.and_then(upcoming).is_some()
}

/// Whether this is the name of a talent's image, and nothing that leads elsewhere.
pub fn is_talent(name: &str) -> bool {
    let known = name.starts_with("Skill_") || name.starts_with("UI_Talent_");
    known && is_plain(name)
}

fn is_plain(name: &str) -> bool {
    name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Address and width of an image, such as "avatars/10000087".
fn find(name: &str) -> Option<(String, u32)> {
    let (folder, file) = name.split_once('/')?;
    if folder == TALENTS {
        let url = format!("{}/{file}.png", CATALOG.site);
        return is_talent(file).then_some((url, TALENT_WIDTH));
    }
    if let Some(map) = MAPS.iter().find(|map| map.folder == folder) {
        return Some((map.tile(file)?, map::TILE as u32));
    }
    if folder == LABELS {
        return Some((label_url(file)?, CHEST_WIDTH));
    }
    if folder == PLANS {
        return Some((label_url(file)?, MAX_SIDE));
    }
    if folder == CHESTS {
        let (_, path) = CHEST_FILES.iter().find(|(name, _)| *name == file)?;
        return Some((format!("{CHESTS_SITE}/{path}.png"), CHEST_WIDTH));
    }
    if let Some((_, place, width, start)) = upcoming(folder) {
        let known =
            is_plain(file) && file.starts_with(start) && (!start.is_empty() || is_talent(file));
        let url = format!("{UPCOMING_SITE}/{place}/{file}.webp");
        return known.then_some((url, *width));
    }
    let folder = CATALOG.folders.get(folder)?;
    let path = folder.files.get(file)?;
    Some((format!("{}/{path}.png", CATALOG.site), folder.width))
}

/// What the site answered.
pub enum Answer {
    Image(Vec<u8>),
    /// It does not have this one.
    Missing,
    /// No network, or the site is unavailable: try again later.
    Failed,
}

pub struct Store {
    folder: PathBuf,
    ready: RwLock<HashSet<String>>,
    /// The images that are not written to disk.
    memory: RwLock<HashMap<String, Vec<u8>>>,
    wanted: Mutex<Wanted>,
    news: Condvar,
}

#[derive(Default)]
struct Wanted {
    /// The last one asked for is served first: it is on display.
    queue: Vec<String>,
    /// Everything asked for so far, or that the site does not have.
    known: HashSet<String>,
    /// In the queue, or being downloaded.
    coming: HashSet<String>,
    /// Someone is downloading: the setting may be off.
    served: bool,
    /// Unreadable answers.
    failures: HashMap<String, usize>,
    /// The site did not answer: nobody asks before this moment.
    resume: Option<Instant>,
    wait: Duration,
}

impl Store {
    /// The images already there. An unreadable folder is an empty one.
    pub fn open(folder: &Path) -> Self {
        let mut ready = HashSet::new();
        let mut wanted = Wanted::default();
        for name in CATALOG
            .folders
            .keys()
            .map(String::as_str)
            .chain([TALENTS, CHESTS, LABELS, PLANS])
            .chain(MAPS.iter().map(|map| map.folder))
        {
            let files = fs::read_dir(folder.join(name)).into_iter().flatten();
            for file in files.flatten() {
                let name = format!("{name}/{}", file.file_name().to_string_lossy());
                let Ok(file) = file.metadata() else {
                    continue;
                };
                if find(&name).is_none() {
                    continue;
                }
                if file.len() > 0 {
                    ready.insert(name);
                } else if is_recent(&file) {
                    wanted.known.insert(name);
                }
            }
        }
        Self {
            folder: folder.to_owned(),
            ready: RwLock::new(ready),
            memory: RwLock::default(),
            wanted: Mutex::new(wanted),
            news: Condvar::new(),
        }
    }

    /// Whether this image is there. Otherwise, it will be downloaded.
    pub fn has(&self, name: &str) -> bool {
        if self.is_ready(name) {
            return true;
        }
        let mut wanted = self.wanted();
        if !wanted.known.contains(name) && find(name).is_some() {
            wanted.known.insert(name.to_owned());
            wanted.coming.insert(name.to_owned());
            wanted.queue.push(name.to_owned());
            self.news.notify_one();
        }
        false
    }

    /// The image, downloaded now if it is not there, without waiting for the others.
    pub fn get(&self, name: &str, ask: impl Fn(&str) -> Answer) -> Option<Vec<u8>> {
        if !self.is_ready(name) {
            self.fetch(name, ask);
        }
        self.load(name)
    }

    /// Whether this image, asked for by `has`, will soon be there. Not when the site does
    /// not answer: nobody knows how long that lasts.
    pub fn is_coming(&self, name: &str) -> bool {
        let wanted = self.wanted();
        wanted.served && wanted.wait.is_zero() && wanted.coming.contains(name)
    }

    pub fn load(&self, name: &str) -> Option<Vec<u8>> {
        if in_memory(name) {
            let memory = self.memory.read().unwrap_or_else(PoisonError::into_inner);
            return memory.get(name).cloned();
        }
        // Only known names: never another file of the computer.
        self.is_ready(name)
            .then(|| fs::read(self.folder.join(name)).ok())?
    }

    fn is_ready(&self, name: &str) -> bool {
        let ready = self.ready.read().unwrap_or_else(PoisonError::into_inner);
        ready.contains(name)
    }

    fn wanted(&self) -> MutexGuard<'_, Wanted> {
        self.wanted.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Downloads what is wanted until `stop` becomes true. `arrived` is called
    /// after each new image.
    pub fn serve(
        &self,
        stop: &AtomicBool,
        ask: impl Fn(&str) -> Answer + Sync,
        arrived: impl Fn() + Sync,
    ) {
        self.wanted().served = true;
        thread::scope(|scope| {
            for _ in 0..WORKERS {
                scope.spawn(|| {
                    while !stop.load(Ordering::Relaxed) {
                        let Some(name) = self.next() else {
                            continue;
                        };
                        if self.fetch(&name, &ask) {
                            arrived();
                        }
                    }
                });
            }
        });
        self.wanted().served = false;
    }

    /// Waits a little for something to do.
    fn next(&self) -> Option<String> {
        let mut wanted = self.wanted();
        let resting = wanted.resume.is_some_and(|at| Instant::now() < at);
        if resting || wanted.queue.is_empty() {
            let waited = self.news.wait_timeout(wanted, LOOK_EVERY);
            wanted = waited.unwrap_or_else(PoisonError::into_inner).0;
            if resting {
                return None;
            }
        }
        wanted.queue.pop()
    }

    /// True if the image is now there.
    fn fetch(&self, name: &str, ask: impl Fn(&str) -> Answer) -> bool {
        let Some((url, width)) = find(name) else {
            return false;
        };
        let answer = ask(&url);
        if matches!(answer, Answer::Failed) {
            let mut wanted = self.wanted();
            // Last: it may be the only one to fail.
            wanted.queue.insert(0, name.to_owned());
            // The other workers fail at the same time: that counts as one.
            if wanted.resume.is_none_or(|at| Instant::now() >= at) {
                wanted.wait = (wanted.wait * 2).clamp(RETRY.0, RETRY.1);
                wanted.resume = Some(Instant::now() + wanted.wait);
            }
            return false;
        }
        self.wanted().wait = Duration::ZERO;
        let Answer::Image(bytes) = answer else {
            // An empty file remembers it.
            let _ = self.write(name, &[]);
            self.wanted().coming.remove(name);
            return false;
        };
        if shrink(&bytes, width)
            .and_then(|image| self.write(name, &image))
            .is_ok()
        {
            let mut ready = self.ready.write().unwrap_or_else(PoisonError::into_inner);
            let new = ready.insert(name.to_owned());
            drop(ready);
            self.wanted().coming.remove(name);
            return new;
        }
        let mut wanted = self.wanted();
        let failures = wanted.failures.entry(name.to_owned()).or_default();
        *failures += 1;
        if *failures < TRIES {
            wanted.queue.insert(0, name.to_owned());
        } else {
            wanted.coming.remove(name);
        }
        false
    }

    /// Never leaves half a file under the final name.
    fn write(&self, name: &str, bytes: &[u8]) -> Result<()> {
        if in_memory(name) {
            let mut memory = self.memory.write().unwrap_or_else(PoisonError::into_inner);
            memory.insert(name.to_owned(), bytes.to_vec());
            return Ok(());
        }
        let path = self.folder.join(name);
        let folder = path.parent().context("an image is always in a folder")?;
        fs::create_dir_all(folder)?;
        let part = path.with_extension("part");
        fs::write(&part, bytes)?;
        fs::rename(&part, &path)?;
        Ok(())
    }
}

fn is_recent(file: &fs::Metadata) -> bool {
    let age = file
        .modified()
        .map(|at| SystemTime::now().duration_since(at));
    // A date in the future also counts as recent.
    age.is_ok_and(|age| age.map_or(true, |age| age < ASK_AGAIN))
}

/// Always decoded and written again, even when small enough: what is kept is an
/// image, whatever the site sent.
fn shrink(bytes: &[u8], width: u32) -> Result<Vec<u8>> {
    // One site has PNG images, the other one WebP.
    let format = match bytes {
        [b'R', b'I', b'F', b'F', ..] => ImageFormat::WebP,
        _ => ImageFormat::Png,
    };
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    reader.limits(limits);
    let mut image = reader.decode()?;
    if image.width() > width {
        image = image.resize(width, u32::MAX, FilterType::Lanczos3);
    }
    let mut out = Cursor::new(Vec::new());
    image.to_rgba8().write_to(&mut out, ImageFormat::WebP)?;
    Ok(out.into_inner())
}

/// An image kept here, ready to be drawn: its colours are in the order that the
/// graphics card expects, blue first. `edge`: with a border of one pixel that repeats
/// its sides, to put images side by side without a line between them.
pub fn decode(bytes: &[u8], edge: bool) -> Option<Frame> {
    let image = image::load_from_memory_with_format(bytes, ImageFormat::WebP).ok()?;
    let mut image = image.into_rgba8();
    if edge {
        let (width, height) = image.dimensions();
        image = RgbaImage::from_fn(width + 2, height + 2, |x, y| {
            let inside = |at: u32, size: u32| at.saturating_sub(1).min(size - 1);
            *image.get_pixel(inside(x, width), inside(y, height))
        });
    }
    for pixel in image.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Some(Frame::new(image))
}

/// A square image made here: four bytes for each pixel, blue first, then how opaque it is.
pub fn drawn(side: u32, pixels: Vec<u8>) -> Option<Frame> {
    RgbaImage::from_raw(side, side, pixels).map(Frame::new)
}

/// Asks the site: the address of the image, and nothing else about the player.
pub fn online() -> impl Fn(&str) -> Answer + Sync {
    let agent = crate::online::web::agent(Duration::from_secs(60));
    move |url| match crate::online::web::get(&agent, url).call() {
        Ok(mut answer) => {
            let body = answer.body_mut().with_config().limit(MAX_BYTES);
            body.read_to_vec().map_or(Answer::Failed, Answer::Image)
        }
        Err(ureq::Error::StatusCode(404)) => Answer::Missing,
        Err(_) => Answer::Failed,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicUsize;

    use super::*;

    const SLIME: &str = "monsters/UI_MonsterIcon_Slime_Water_02";

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("aaru-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        folder
    }

    fn png(width: u32) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        let image = RgbaImage::new(width, width);
        image.write_to(&mut out, ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn the_list_only_leads_to_its_folders_and_its_site() {
        assert!(CATALOG.site.starts_with("https://"));
        for (folder, files) in &CATALOG.folders {
            assert!(files.width > 0 && !files.files.is_empty(), "{folder}");
            for (file, path) in &files.files {
                for text in [folder, file] {
                    assert!(!text.contains(['/', '\\', '.', ':']), "{text}");
                }
                assert!(!path.contains("..") && !path.contains(':'), "{path}");
            }
        }
    }

    #[test]
    fn talents_are_named_by_the_site_and_lead_nowhere_else() {
        let url = |name| find(name).map(|(url, _)| url);
        assert_eq!(
            url("talents/UI_Talent_S_Xilonen_05").unwrap(),
            "https://gi.yatta.moe/assets/UI/UI_Talent_S_Xilonen_05.png"
        );
        assert!(url("talents/Skill_A_01").is_some());
        for name in [
            "",
            "UI_Icon",
            "UI_Talent_../a",
            "Skill_a/b",
            "Skill_a.b",
            "Skill_é",
        ] {
            assert!(find(&format!("talents/{name}")).is_none(), "{name}");
        }
    }

    #[test]
    fn the_map_is_asked_by_level_column_and_row() {
        let teyvat = MAPS[0].folder;
        let url = |name: &str| find(&format!("{teyvat}/{name}")).map(|(url, _)| url);
        assert!(url("0-67-66").unwrap().ends_with("/67_66_P0.webp"));
        assert!(url("4-8-7").unwrap().ends_with("/8_7_N4.webp"));
        for name in [
            "", "4-9-0", "4-0-8", "5-0-0", "0-1", "0-1-1-1", "0-../a-1", "0--1-1",
        ] {
            assert!(url(name).is_none(), "{name}");
        }
        // The other worlds are smaller.
        let temple = map::of(103).unwrap().folder;
        assert!(find(&format!("{temple}/2-2-2")).is_some());
        assert!(find(&format!("{temple}/2-3-0")).is_none());
        assert!(find("chests/mora").is_some() && find("chests/../a").is_none());
    }

    #[test]
    fn icons_only_come_from_the_official_map() {
        let url = "https://act.hoyoverse.com/map_manage/20221124/80fb45_4924.png";
        let name = label_name(url).unwrap();
        assert_eq!(name, "labels/a-20221124-80fb45_4924");
        assert_eq!(find(&name).unwrap().0, url);
        for other in [
            "https://example.com/map_manage/20221124/80fb45_4924.png",
            "https://act.hoyoverse.com/map_manage/20221124/../a.png",
            "https://act.hoyoverse.com/map_manage/20221124/a.jpg",
        ] {
            assert!(label_name(other).is_none(), "{other}");
        }
        assert!(find("labels/a-20221124-a/b").is_none());
    }

    #[test]
    fn an_edge_repeats_the_sides() {
        let mut image = RgbaImage::new(2, 1);
        image.put_pixel(0, 0, image::Rgba([1, 2, 3, 255]));
        let mut bytes = Cursor::new(Vec::new());
        image.write_to(&mut bytes, ImageFormat::WebP).unwrap();
        let bytes = bytes.into_inner();
        let plain = decode(&bytes, false).unwrap();
        assert_eq!(plain.buffer().get_pixel(0, 0).0, [3, 2, 1, 255]);
        let edged = decode(&bytes, true).unwrap();
        assert_eq!(edged.buffer().dimensions(), (4, 3));
        assert_eq!(edged.buffer().get_pixel(0, 2).0, [3, 2, 1, 255]);
        assert!(decode(b"nothing", false).is_none());
    }

    #[test]
    fn upcoming_images_stay_in_memory() {
        let folder = folder("memory");
        let store = Store::open(&folder);
        let name = "upcoming-avatars/UI_AvatarIcon_New";
        assert!(!store.has(name));
        let wanted = store.next().unwrap();
        let mut webp = Cursor::new(Vec::new());
        let new = RgbaImage::new(200, 200);
        new.write_to(&mut webp, ImageFormat::WebP).unwrap();
        assert!(store.fetch(&wanted, |url| {
            let site = "https://api.lunaris.moe/data/assets";
            assert_eq!(url, format!("{site}/avataricon/UI_AvatarIcon_New.webp"));
            Answer::Image(webp.get_ref().clone())
        }));
        assert!(store.has(name) && !folder.exists());
        let shown = image::load_from_memory(&store.load(name).unwrap()).unwrap();
        assert_eq!(shown.width(), 92);
        for name in [
            "upcoming-avatars/../a",
            "upcoming-talents/x",
            "upcoming-splash/UI_AvatarIcon_X",
        ] {
            assert!(find(name).is_none(), "{name}");
        }
    }

    #[test]
    fn downloads_what_is_shown_once_then_reads_the_disk() {
        let folder = folder("images");
        let store = Store::open(&folder);
        for name in [SLIME, SLIME, "avatars/10000087", "avatars/1", "../settings"] {
            assert!(!store.has(name));
        }
        let (stop, asked) = (AtomicBool::new(false), Mutex::new(Vec::new()));
        let ask = |url: &str| {
            asked.lock().unwrap().push(url.to_owned());
            if url.contains("/monster/") {
                Answer::Image(png(200))
            } else {
                Answer::Missing
            }
        };
        thread::scope(|scope| {
            scope.spawn(|| store.serve(&stop, ask, || ()));
            let start = Instant::now();
            while !store.has(SLIME) || asked.lock().unwrap().len() < 2 {
                assert!(start.elapsed() < Duration::from_secs(20));
                thread::sleep(Duration::from_millis(5));
            }
            stop.store(true, Ordering::Relaxed);
        });
        // Only what was shown, and each once.
        assert_eq!(asked.lock().unwrap().len(), 2);

        let again = Store::open(&folder);
        assert!(again.has(SLIME) && !again.has("avatars/10000087"));
        assert!(again.wanted().queue.is_empty());
        let shown = image::load_from_memory(&again.load(SLIME).unwrap()).unwrap();
        assert_eq!(shown.width(), 48);
        assert!(again.load("../settings.toml").is_none());
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_failure_is_tried_again_and_something_unreadable_given_up() {
        let folder = folder("offline");
        let store = Store::open(&folder);
        store.has(SLIME);
        // Nobody is downloading.
        assert!(!store.is_coming(SLIME));
        store.wanted().served = true;
        assert!(store.is_coming(SLIME) && !store.is_coming("avatars/10000087"));
        let name = store.next().unwrap();
        assert!(store.is_coming(SLIME));
        assert!(!store.fetch(&name, |_| Answer::Failed));
        assert!(!store.is_coming(SLIME));
        // Still wanted, but not at once.
        assert_eq!(store.wanted().queue, [SLIME]);
        assert!(store.next().is_none());
        store.wanted().resume = None;
        let count = AtomicUsize::new(0);
        while let Some(name) = store.next() {
            count.fetch_add(1, Ordering::Relaxed);
            store.fetch(&name, |_| Answer::Image(b"<html>".to_vec()));
        }
        assert_eq!(count.into_inner(), TRIES);
        assert!(!store.has(SLIME) && !folder.exists());
    }
}
