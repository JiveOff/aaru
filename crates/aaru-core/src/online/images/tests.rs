use std::io::Cursor;
use std::sync::atomic::AtomicUsize;

use image::{ImageFormat, RgbaImage};

use super::*;
use crate::map;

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
