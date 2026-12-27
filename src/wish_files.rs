//! Wish histories exchanged with other tools: UIGF (StarDB and most trackers)
//! and paimon.moe's own export.

use std::collections::HashMap;
use std::sync::LazyLock;

use anyhow::{Context, Result, bail};
use chrono::NaiveDateTime;
use serde_json::{Value, json};

use crate::gear;
use crate::lang::Lang;
use crate::names::Names;
use crate::wishes::{self, Archive, Banner, Wish};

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

fn stars(item: u64) -> Option<u8> {
    let stars = if wishes::is_character(item) {
        gear::avatar_stars(item)
    } else {
        gear::weapon(item).map(|w| w.stars)
    };
    stars.and_then(|s| u8::try_from(s).ok())
}

/// Finds again, by name, the items that were unknown when they were saved.
pub fn identify(archive: &mut Archive) {
    let wishes = archive.accounts.values_mut().flat_map(|h| &mut h.wishes);
    for wish in wishes.filter(|w| w.item == 0) {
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
        let read = |a: &Value| uigf(&a["uid"], &a["timezone"], &a["list"]);
        accounts.iter().map(read).collect::<Result<Vec<_>>>()?
    } else if file["list"].is_array() {
        // Before version 4: a single account.
        let info = &file["info"];
        vec![uigf(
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

fn uigf(id: &Value, timezone: &Value, list: &Value) -> Result<Account> {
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
        });
    }
    Ok(wishes)
}

/// UIGF 4.1, read by StarDB and most trackers, and how many wishes had to be
/// left out because the format wants an item ID.
pub fn write(archive: &Archive, now: i64) -> (String, usize) {
    let mut left_out = 0;
    let mut accounts = Vec::new();
    for (uid, history) in &archive.accounts {
        let mut list = Vec::new();
        for wish in &history.wishes {
            let (Some(banner), true) = (wish.banner(), wish.item != 0) else {
                left_out += 1;
                continue;
            };
            let kind = if wishes::is_character(wish.item) {
                "Character"
            } else {
                "Weapon"
            };
            list.push(json!({
                "uigf_gacha_type": banner.code().to_string(),
                "gacha_type": wish.gacha.to_string(),
                "item_id": wish.item.to_string(),
                "count": "1",
                "time": wish.time.format(TIME).to_string(),
                "name": ENGLISH.item(wish.item),
                "item_type": kind,
                "rank_type": wish.stars.to_string(),
                "id": wish.id.to_string(),
            }));
        }
        accounts.push(json!({
            "uid": uid.to_string(),
            "timezone": history.timezone,
            "lang": "en-us",
            "list": list,
        }));
    }
    let file = json!({
        "info": {
            "export_timestamp": now,
            "export_app": "Aaru",
            "export_app_version": env!("CARGO_PKG_VERSION"),
            "version": "v4.1",
        },
        "hk4e": accounts,
    });
    (file.to_string(), left_out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uigf(list: Value) -> String {
        json!({
            "info": { "version": "v4.0" },
            "hk4e": [{ "uid": 700_000_001, "timezone": 1, "list": list }],
        })
        .to_string()
    }

    #[test]
    fn finds_items_by_any_spelling() {
        assert_eq!(item("Kamisato Ayaka"), Some(10000002));
        assert_eq!(item("kamisato_ayaka"), Some(10000002));
        assert_eq!(item("primordial_jade_winged-spear"), Some(13505));
        // Two other weapons carry the same name in the game data.
        assert_eq!(item("Primordial Jade Cutter"), Some(11505));
        assert_eq!(item("nobody"), None);
    }

    #[test]
    fn what_is_exported_can_be_imported() {
        let list = json!([
            { "uigf_gacha_type": "301", "gacha_type": "400", "item_id": "10000002",
              "time": "2024-01-02 03:04:05", "rank_type": "5", "id": "1704164640000000002" },
            // Without the optional fields.
            { "uigf_gacha_type": "302", "gacha_type": "302", "item_id": "11301",
              "time": "2024-01-02 03:04:06", "id": "1704164640000000003" },
        ]);
        let accounts = read(&uigf(list)).unwrap();
        let mut archive = Archive::default();
        assert!(read(&uigf(json!([]))).is_err());
        for a in accounts {
            archive.merge(a.uid, a.timezone, a.wishes);
        }
        let (text, left_out) = write(&archive, 0);
        assert_eq!(left_out, 0);
        let again = read(&text).unwrap();
        assert_eq!(again.len(), 1);
        assert_eq!(again[0].wishes, archive.accounts[&700_000_001].wishes);
        assert_eq!((again[0].uid, again[0].timezone), (700_000_001, 1));
        let file: Value = serde_json::from_str(&text).unwrap();
        let first = &file["hk4e"][0]["list"][0];
        assert_eq!(first["uigf_gacha_type"], "301");
        assert_eq!(first["gacha_type"], "400");
        assert_eq!(first["item_type"], "Character");
        assert_eq!(first["name"], "Kamisato Ayaka");
        assert_eq!(file["hk4e"][0]["list"][1]["rank_type"], "3");
    }

    #[test]
    fn reads_the_older_format() {
        let file = json!({
            "info": { "uid": "600000001", "uigf_version": "v2.3" },
            "list": [{ "gacha_type": "200", "name": "Le Catalyseur", "item_id": "", "id": "",
                       "rank_type": "3", "time": "2021-01-01 00:00:00" }],
        });
        let accounts = read(&file.to_string()).unwrap();
        assert_eq!((accounts[0].uid, accounts[0].timezone), (600_000_001, -5));
        let wish = &accounts[0].wishes[0];
        assert_eq!((wish.item, wish.name.as_str()), (0, "Le Catalyseur"));
        assert!(wish.id > 0 && !wish.is_real());
    }

    #[test]
    fn reads_every_paimon_account() {
        let pull = |id: &str, pity: u32| json!({ "type": "weapon", "id": id, "time": "2021-01-01 00:00:00", "pity": pity });
        let mut second = pull("diluc", 1);
        second["code"] = json!("400");
        let file = json!({
            "wish-uid": "700000001",
            "wish-counter-standard": { "total": 3, "pulls": [
                pull("cool_steel", 1), pull("unknown_4_star", 9), pull("jean", 60),
            ]},
            "account2-wish-uid": 800_000_001,
            "account2-wish-counter-character-event": { "pulls": [second] },
            "locale": "en",
        });
        let accounts = read(&file.to_string()).unwrap();
        let first = accounts.iter().find(|a| a.uid == 700_000_001).unwrap();
        let stars: Vec<u8> = first.wishes.iter().map(|w| w.stars).collect();
        assert_eq!(stars, [3, 4, 5]);
        // Only where the list alone would give less.
        let pity: Vec<_> = first.wishes.iter().map(|w| w.pity).collect();
        assert_eq!(pity, [None, Some(9), Some(60)]);
        let other = accounts.iter().find(|a| a.uid == 800_000_001).unwrap();
        assert_eq!((other.wishes[0].gacha, other.timezone), (400, 8));
    }

    #[test]
    fn refuses_what_it_cannot_fully_read() {
        for text in ["", "{}", "[]", r#"{"format":"GOOD"}"#] {
            assert!(read(text).is_err(), "{text}");
        }
        let unknown = json!([{ "gacha_type": "999", "time": "2024-01-02 03:04:05" }]);
        assert!(read(&uigf(unknown)).is_err());
    }

    #[test]
    fn an_item_unknown_at_first_is_found_later() {
        let mut archive = Archive::default();
        let entry = json!({ "gacha_type": "301", "name": "Someone New", "rank_type": "5",
                            "time": "2024-01-02 03:04:05", "id": "1704164640000000002" });
        let mut wish = record(&entry).unwrap();
        assert_eq!((wish.item, wish.name.as_str()), (0, "Someone New"));
        wish.name = "Diluc".into();
        archive.merge(700_000_001, 1, vec![wish]);
        assert_eq!(write(&archive, 0).1, 1);
        identify(&mut archive);
        assert_eq!(archive.accounts[&700_000_001].wishes[0].item, 10000016);
        assert_eq!(write(&archive, 0).1, 0);
    }
}
