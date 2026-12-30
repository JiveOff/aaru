//! Which images exist, and their addresses.

use std::collections::HashMap;
use std::sync::LazyLock;

use serde::Deserialize;

use super::{MAX_SIDE, UPCOMING_AVATARS};
use crate::map;
use crate::map::MAPS;

pub(super) static CATALOG: LazyLock<Catalog> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../../../data/images.json")).expect("data/images.json")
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

#[derive(Deserialize)]
pub(super) struct Catalog {
    pub(super) site: String,
    pub(super) folders: HashMap<String, Folder>,
}

#[derive(Deserialize)]
pub(super) struct Folder {
    /// Larger images are shrunk to this width.
    pub(super) width: u32,
    /// Name here -> path on the site.
    pub(super) files: HashMap<String, String>,
}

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

pub(super) fn in_memory(name: &str) -> bool {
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
pub(super) fn find(name: &str) -> Option<(String, u32)> {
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
