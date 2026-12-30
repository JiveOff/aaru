//! Wish histories exchanged with other tools: UIGF (https://uigf.org, StarDB and
//! most trackers), paimon.moe's own export, and CSV for spreadsheets.

#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::sync::LazyLock;

use anyhow::{Context, Result, bail};
use chrono::NaiveDateTime;
use serde_json::{Value, json};

use crate::account::gear;
use crate::lang::Lang;
use crate::names::Names;
use crate::wishes;
use crate::wishes::{Banner, History, Pull, Wish};

const TIME: &str = "%Y-%m-%d %H:%M:%S";

static ENGLISH: LazyLock<Names> =
    LazyLock::new(|| Names::load(Lang::English).expect("data/en/names.toml"));

/// Item IDs by simplified name, in every language.
static ITEMS: LazyLock<HashMap<String, u64>> = LazyLock::new(|| {
    let mut items = HashMap::new();
    for lang in Lang::ALL {
        let names = Names::load(lang).expect("names.toml");
        for (id, name) in names.items() {
            // Test copies and quest weapons share a name: the first ID is the
            // one that can be drawn.
            let kept = items.entry(simplify(name)).or_insert(id);
            *kept = id.min(*kept);
        }
    }
    items
});

/// "Wolf's Gravestone" and "wolfs_gravestone" -> "wolfsgravestone"
fn simplify(name: &str) -> String {
    let letters = name.chars().filter(|c| c.is_alphanumeric());
    letters.flat_map(char::to_lowercase).collect()
}

pub fn item(name: &str) -> Option<u64> {
    ITEMS.get(&simplify(name)).copied()
}

pub fn stars(item: u64) -> Option<u8> {
    let stars = if wishes::is_character(item) {
        gear::avatar_stars(item)
    } else {
        gear::weapon(item).map(|w| w.stars)
    };
    stars.and_then(|s| u8::try_from(s).ok())
}

/// Finds again, by name, the items that were unknown when they were saved.
pub fn identify(history: &mut History) {
    for wish in history.wishes.iter_mut().filter(|w| w.item == 0) {
        if let Some(id) = item(&wish.name) {
            wish.item = id;
            wish.name.clear();
        }
    }
}

/// One record of the game's API or of a UIGF file.
pub fn record(entry: &Value) -> Result<Wish> {
    let text = |key: &str| match &entry[key] {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        _ => String::new(),
    };
    let name = text("name");
    // The game leaves the ID empty.
    let given = text("item_id").parse().ok().filter(|id| *id != 0);
    let item = given.or_else(|| item(&name)).unwrap_or_default();
    let gacha = [text("gacha_type"), text("uigf_gacha_type")];
    let gacha = gacha.iter().find_map(|code| code.parse().ok());
    let gacha = gacha
        .filter(|code| Banner::of(*code).is_some())
        .context("unknown banner")?;
    let rank = text("rank_type").parse().ok().or_else(|| stars(item));
    Ok(Wish {
        id: text("id").parse().unwrap_or_default(),
        gacha,
        time: NaiveDateTime::parse_from_str(&text("time"), TIME)?,
        stars: rank.context("unknown rarity")?,
        item,
        name: if item == 0 { name } else { String::new() },
        pity: None,
        live: false,
    })
}

/// An account found in a file.
#[derive(Debug, PartialEq)]
pub struct Account {
    pub uid: u64,
    pub timezone: i32,
    pub wishes: Vec<Wish>,
}

/// Reads any supported file. All or nothing: one unreadable wish would shift
/// every pity after it.
pub fn read(text: &str) -> Result<Vec<Account>> {
    let file: Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))?;
    let mut accounts = if let Some(accounts) = file["hk4e"].as_array() {
        let read = |a: &Value| account(&a["uid"], &a["timezone"], &a["list"]);
        accounts.iter().map(read).collect::<Result<Vec<_>>>()?
    } else if file["list"].is_array() {
        // Before version 4: a single account.
        let info = &file["info"];
        vec![account(
            &info["uid"],
            &info["region_time_zone"],
            &file["list"],
        )?]
    } else {
        paimon(&file)?
    };
    accounts.retain(|a| !a.wishes.is_empty());
    if accounts.is_empty() {
        bail!("no Genshin Impact wishes in this file");
    }
    for account in &mut accounts {
        wishes::number(&mut account.wishes);
    }
    Ok(accounts)
}

fn uid(value: &Value) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_str()?.parse().ok())
        .filter(|uid| *uid != 0)
}

fn account(id: &Value, timezone: &Value, list: &Value) -> Result<Account> {
    let uid = uid(id).context("no UID")?;
    let timezone = timezone.as_i64().and_then(|t| i32::try_from(t).ok());
    let list = list.as_array().context("no list")?;
    Ok(Account {
        uid,
        timezone: timezone.unwrap_or_else(|| wishes::timezone(uid)),
        wishes: list.iter().map(record).collect::<Result<_>>()?,
    })
}

/// The site keeps several accounts side by side, with a prefix for all but the
/// first.
fn paimon(file: &Value) -> Result<Vec<Account>> {
    const COUNTERS: [(&str, Banner); 5] = [
        ("character-event", Banner::Character),
        ("weapon-event", Banner::Weapon),
        ("chronicled", Banner::Chronicled),
        ("standard", Banner::Standard),
        ("beginners", Banner::Beginner),
    ];
    let keys = file.as_object().context("not a wish history")?.keys();
    let mut accounts = Vec::new();
    for prefix in keys.filter_map(|key| key.strip_suffix("wish-uid")) {
        let Some(uid) = uid(&file[format!("{prefix}wish-uid")]) else {
            continue;
        };
        let mut wishes = Vec::new();
        for (counter, banner) in COUNTERS {
            let pulls = &file[format!("{prefix}wish-counter-{counter}")]["pulls"];
            wishes.extend(paimon_pulls(pulls, banner)?);
        }
        accounts.push(Account {
            uid,
            timezone: wishes::timezone(uid),
            wishes,
        });
    }
    Ok(accounts)
}

fn paimon_pulls(pulls: &Value, banner: Banner) -> Result<Vec<Wish>> {
    let mut wishes = Vec::new();
    // Wishes since the last 4-star and 5-star.
    let mut since = [0; 2];
    for pull in pulls.as_array().into_iter().flatten() {
        let name = pull["id"].as_str().context("no item")?;
        // Typed in by hand, without saying what it was.
        let (item, stars) = match name {
            "unknown_3_star" => (0, 3),
            "unknown_4_star" => (0, 4),
            _ => {
                let item = item(name).with_context(|| format!("unknown item {name}"))?;
                (item, stars(item).context("unknown rarity")?)
            }
        };
        let mut pity = None;
        since = since.map(|count| count + 1);
        if let Some(count) = usize::from(stars)
            .checked_sub(4)
            .and_then(|i| since.get_mut(i))
        {
            let told = pull["pity"].as_u64().and_then(|p| u32::try_from(p).ok());
            pity = told.filter(|told| *told > *count);
            *count = 0;
        }
        let code = &pull["code"];
        let code = code.as_u64().or_else(|| code.as_str()?.parse().ok());
        let time = pull["time"].as_str().context("no time")?;
        wishes.push(Wish {
            id: 0,
            gacha: code
                .and_then(|code| u16::try_from(code).ok())
                .filter(|code| Banner::of(*code) == Some(banner))
                .unwrap_or(banner.code()),
            time: NaiveDateTime::parse_from_str(time, TIME)?,
            stars,
            item,
            name: String::new(),
            pity,
            live: false,
        });
    }
    Ok(wishes)
}

/// A wish seen live has no ID from the game yet: another tool would then count
/// it twice. Nor can a tool do anything with an unknown item.
pub fn is_ready(wish: &Wish) -> bool {
    wish.item != 0 && !wish.live
}

fn kind(item: u64) -> &'static str {
    if wishes::is_character(item) {
        "Character"
    } else {
        "Weapon"
    }
}

/// UIGF 4.2, read by StarDB and most trackers, and how many wishes had to be
/// left out.
pub fn uigf(uid: u64, history: &History, now: i64) -> (String, usize) {
    let mut left_out = 0;
    let mut list = Vec::new();
    for wish in &history.wishes {
        let (Some(banner), true) = (wish.banner(), is_ready(wish)) else {
            left_out += 1;
            continue;
        };
        list.push(json!({
            "uigf_gacha_type": banner.code().to_string(),
            "gacha_type": wish.gacha.to_string(),
            "item_id": wish.item.to_string(),
            "count": "1",
            "time": wish.time.format(TIME).to_string(),
            "name": ENGLISH.item(wish.item),
            "item_type": kind(wish.item),
            "rank_type": wish.stars.to_string(),
            "id": wish.id.to_string(),
        }));
    }
    let file = json!({
        "info": {
            "export_timestamp": now,
            "export_app": "Aaru",
            "export_app_version": env!("CARGO_PKG_VERSION"),
            "version": "v4.2",
        },
        "hk4e": [{
            "uid": uid.to_string(),
            "timezone": history.timezone,
            "lang": "en-us",
            "list": list,
        }],
    });
    (file.to_string(), left_out)
}

/// For spreadsheets, and how many wishes had to be left out, the same as for
/// UIGF. The first six columns are those of Genshin Wishes, in its words and
/// with its semicolons: paimon.moe reads them, by position. It knows no
/// chronicled wishes, and refuses a file that has some.
pub fn csv(history: &History) -> (String, usize) {
    // The mark tells Excel that this is UTF-8.
    let mut text = String::from("\u{feff}Banner;Number;Name;Type;Stars;Time;Pity\r\n");
    let mut left_out = 0;
    let mut numbers = HashMap::new();
    for Pull { wish, pity, .. } in history.all_pulls().all {
        let (Some(banner), true) = (wish.banner(), is_ready(wish)) else {
            left_out += 1;
            continue;
        };
        let number = numbers.entry(banner.code()).or_insert(0);
        *number += 1;
        let banner = match banner {
            Banner::Character => "Character Event",
            Banner::Weapon => "Weapon Event",
            Banner::Chronicled => "Chronicled",
            Banner::Standard => "Permanent",
            Banner::Beginner => "Novice",
        };
        let (name, kind) = (ENGLISH.item(wish.item), kind(wish.item));
        let (stars, time) = (wish.stars, wish.time.format(TIME));
        // As on the page: a 3-star has no pity.
        let pity = if stars > 3 {
            pity.to_string()
        } else {
            String::new()
        };
        text += &format!("{banner};{number};{name};{kind};{stars};{time};{pity}\r\n");
    }
    (text, left_out)
}
