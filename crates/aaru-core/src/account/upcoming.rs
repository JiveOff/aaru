//! Characters of the next game version, asked to api.lunaris.moe only when the setting
//! is on. Nothing about them is in Aaru, nor kept on this computer.

use std::collections::{BTreeMap, HashMap};
use std::fmt;

use anyhow::{Context, Result};
use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer};

use crate::account::gear::{self, RESISTS};
use crate::account::materials::Kind;
use crate::account::planner::Price;
use crate::account::wiki::{self, Sheet, Talent};
use crate::combat::Element;
use crate::lang::Lang;
use crate::online::web;

const SITE: &str = "https://api.lunaris.moe/data";

/// What the site has for the next version.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Next {
    /// Of the site's data, such as "7.3.51".
    data: String,
    /// Such as "7.4".
    pub version: Option<String>,
    pub characters: Vec<Upcoming>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Upcoming {
    pub avatar: u64,
    pub name: String,
    pub stars: u64,
    pub element: Option<Element>,
    /// Names of the images, for `images`.
    pub icon: String,
    pub splash: String,
}

#[derive(Debug)]
pub struct Page {
    pub sheet: Sheet,
    /// `None` when it does not look like the price of the other characters.
    pub price: Option<Price>,
}

/// The characters that this version of Aaru does not know.
pub fn ask(lang: Lang) -> Result<Next> {
    let version = web::download(&format!("{SITE}/version.json"))?;
    let version: Version = serde_json::from_slice(&version)?;
    let list = web::download(&format!("{SITE}/{}/charlist.json", version.folder()?))?;
    version.characters(&list, lang)
}

/// What one of them does and costs. `lumine`: how the texts call the Traveler.
pub fn ask_character(next: &Next, avatar: u64, lang: Lang, lumine: bool) -> Result<Page> {
    in_either(lang, |lang| {
        let url = format!("{SITE}/{}/{}/char/{avatar}.json", next.data, lang.code());
        read(&web::download(&url)?, lang, lumine)
    })
}

/// A page may come out in English first.
fn in_either<T>(lang: Lang, ask: impl Fn(Lang) -> Result<T>) -> Result<T> {
    match ask(lang) {
        Err(_) if lang != Lang::English => ask(Lang::English),
        answer => answer,
    }
}

#[derive(Deserialize)]
struct Version {
    version: String,
    #[serde(default)]
    upcoming: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Listed {
    en_name: String,
    #[serde(default)]
    fr_name: Option<String>,
    quality_type: String,
    element: String,
    #[serde(rename = "CardImg")]
    card: String,
    #[serde(rename = "GachaImg")]
    splash: String,
}

impl Version {
    /// It goes into an address: nothing but digits and dots.
    fn folder(&self) -> Result<&str> {
        let plain = |c: char| c.is_ascii_digit() || c == '.';
        let version = Some(self.version.as_str());
        version
            .filter(|v| v.starts_with(|c: char| c.is_ascii_digit()) && v.chars().all(plain))
            .context("unexpected version")
    }

    fn characters(self, list: &[u8], lang: Lang) -> Result<Next> {
        let list: BTreeMap<String, Listed> = serde_json::from_slice(list)?;
        // The Traveler has one entry per element, such as "10000005_PYRO".
        let list = list.into_iter().filter_map(|(id, c)| {
            let avatar = id.parse().ok()?;
            gear::avatar_stars(avatar).is_none().then(|| Upcoming {
                avatar,
                name: match lang {
                    Lang::English => c.en_name,
                    Lang::French => c.fr_name.unwrap_or(c.en_name),
                },
                stars: if c.quality_type == "QUALITY_PURPLE" {
                    4
                } else {
                    5
                },
                element: element(&c.element),
                icon: c.card.replace("_Gacha_", "_"),
                splash: c.splash,
            })
        });
        Ok(Next {
            characters: list.collect(),
            data: self.version,
            version: self.upcoming,
        })
    }
}

fn element(name: &str) -> Option<Element> {
    let name = name.to_lowercase();
    RESISTS.into_iter().find(|e| e.key() == Some(&name))
}

#[derive(Deserialize)]
struct Answer {
    /// By kind, then by item.
    ascension: HashMap<String, serde_json::Value>,
    skills: Skills,
    passives: BTreeMap<String, Option<Entry>>,
    constellations: BTreeMap<String, Option<Entry>>,
}

#[derive(Deserialize)]
struct Skills {
    normalattack: Option<Entry>,
    elementalskill: Option<Entry>,
    elementalburst: Option<Entry>,
    #[serde(default)]
    leveling: HashMap<String, BTreeMap<u64, u64>>,
}

#[derive(Deserialize)]
struct Entry {
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    icon: String,
    #[serde(default)]
    multipliers: Lines,
}

/// Each figure and its value at every level, in the order of the site.
#[derive(Default)]
struct Lines(Vec<(String, Vec<String>)>);

impl<'de> Deserialize<'de> for Lines {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct InOrder;
        impl<'de> Visitor<'de> for InOrder {
            type Value = Lines;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("values by name")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Lines, A::Error> {
                let mut lines = Vec::new();
                while let Some(line) = map.next_entry()? {
                    lines.push(line);
                }
                Ok(Lines(lines))
            }
        }
        deserializer.deserialize_map(InOrder)
    }
}

fn read(answer: &[u8], lang: Lang, lumine: bool) -> Result<Page> {
    let answer: Answer = serde_json::from_slice(answer).context("unexpected answer")?;
    let price = price(&answer.ascension, &answer.skills.leveling);
    let talent = |entry: Entry, slot| entry.talent(slot, lang, lumine);
    let skills = [
        answer.skills.normalattack,
        answer.skills.elementalskill,
        answer.skills.elementalburst,
    ];
    let skills = skills.into_iter().enumerate();
    let others = |entries: BTreeMap<String, Option<Entry>>| -> Vec<Talent> {
        let entries = entries.into_values().flatten();
        entries.map(|entry| talent(entry, None)).collect()
    };
    Ok(Page {
        sheet: Sheet {
            skills: skills
                .filter_map(|(slot, entry)| Some(talent(entry?, Some(slot))))
                .collect(),
            passives: others(answer.passives),
            constellations: others(answer.constellations),
        },
        price,
    })
}

impl Entry {
    fn talent(self, slot: Option<usize>, lang: Lang, lumine: bool) -> Talent {
        let lines = self.multipliers.0;
        let count = lines.iter().map(|(_, values)| values.len()).max();
        let level = |i: usize| -> Vec<(String, String)> {
            let lines = lines.iter();
            let lines = lines.filter_map(|(name, values)| {
                let name = wiki::plain(name, lumine);
                Some((name, value(values.get(i)?, lang)))
            });
            lines.collect()
        };
        Talent {
            name: wiki::plain(&self.name, lumine),
            text: wiki::spans(&self.description, lumine),
            icon: self.icon,
            slot,
            levels: (0..count.unwrap_or(0)).map(level).collect(),
        }
    }
}

/// The site writes "42.64%" in every language.
fn value(text: &str, lang: Lang) -> String {
    match lang {
        Lang::English => text.to_owned(),
        Lang::French => text.replace('.', ",").replace('%', "\u{a0}%"),
    }
}

fn price(
    ascension: &HashMap<String, serde_json::Value>,
    leveling: &HashMap<String, BTreeMap<u64, u64>>,
) -> Option<Price> {
    let raising = |name: &str| -> Option<BTreeMap<u64, u64>> {
        serde_json::from_value(ascension.get(name)?.clone()).ok()
    };
    let talents = |name: &str| leveling.get(name).cloned();
    Price::new(
        &[
            (Kind::Gems, raising("elemental")?),
            (Kind::Specialties, raising("speciality")?),
            (Kind::Bosses, raising("elitemonster")?),
            (Kind::Enemies, raising("worldmonster")?),
        ],
        &[
            (Kind::Talents, talents("books")?),
            (Kind::Enemies, talents("worldmonster")?),
            (Kind::WeeklyBosses, talents("weekly")?),
            (Kind::Precious, talents("crown")?),
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Made up, in the shape of the site's answers.
    const PAGE: &str = r#"{
        "ascension": {"202": 7049900, "exp": {"104003": 418}, "speciality": {"900001": 168},
            "elemental": {"104121": 1, "104122": 9, "104123": 9, "104124": 6},
            "worldmonster": {"112011": 18, "112012": 30, "112013": 36}, "elitemonster": {"900002": 46}},
        "skills": {
            "normalattack": {"name": "Strike", "icon": "Skill_A_03", "description": "Hits.",
                "multipliers": {"Second": ["1.5%", "2.5%"], "First": ["25", "26"]}},
            "elementalskill": {"name": "Leap", "icon": "Skill_S_X", "description": "a\\nb", "multipliers": {}},
            "elementalburst": null,
            "leveling": {"books": {"104313": 9, "104314": 63, "104315": 114}, "crown": {"104319": 3},
                "worldmonster": {"112011": 18, "112012": 66, "112013": 93}, "weekly": {"900003": 18}}},
        "passives": {"p1": {"name": "Early", "description": "Helps.", "icon": "UI_Talent_S_X_05"}, "p2": null},
        "constellations": {"const1": {"name": "First", "description": "More.", "icon": "UI_Talent_S_X_01"}}}"#;

    #[test]
    fn lists_only_unknown_characters() {
        let version = |text: &str| Version {
            version: text.into(),
            upcoming: Some("9.1".into()),
        };
        let listed = |name: &str| {
            format!(
                r#"{{"enName": "{name}", "qualityType": "QUALITY_PURPLE", "element": "Hydro",
                "CardImg": "UI_Gacha_AvatarIcon_{name}", "GachaImg": "UI_Gacha_AvatarImg_{name}"}}"#
            )
        };
        let list = format!(
            r#"{{"10000002": {}, "10000005_PYRO": {}, "19999999": {}}}"#,
            listed("Known"),
            listed("Traveler"),
            listed("New")
        );
        let next = version("9.0.51").characters(list.as_bytes(), Lang::French);
        let next = next.unwrap();
        assert_eq!(next.version.as_deref(), Some("9.1"));
        assert_eq!(
            next.characters,
            [Upcoming {
                avatar: 19999999,
                name: "New".into(),
                stars: 4,
                element: Some(Element::Hydro),
                icon: "UI_AvatarIcon_New".into(),
                splash: "UI_Gacha_AvatarImg_New".into(),
            }]
        );
        assert!(version("9.0.51").folder().is_ok());
        for bad in ["", "../x", "9/0", "9?a", ".."] {
            assert!(version(bad).folder().is_err(), "{bad}");
        }
    }

    #[test]
    fn reads_a_character() {
        let page = read(PAGE.as_bytes(), Lang::French, false).unwrap();
        let strike = &page.sheet.skills[0];
        let line = |name: &str, value: &str| (name.to_owned(), value.to_owned());
        assert_eq!(
            strike.figures(2),
            [line("Second", "2,5\u{a0}%"), line("First", "26")]
        );
        assert_eq!(page.sheet.skills.len(), 2);
        assert_eq!(page.sheet.skills[1].slot, Some(1));
        assert_eq!(page.sheet.skills[1].text[0].text, "a\nb");
        assert_eq!(page.sheet.passives.len(), 1);
        assert_eq!(page.sheet.constellations[0].name, "First");
        assert!(page.price.is_some());
        // Another price than usual: no plan rather than a wrong one.
        let other = PAGE.replace("\"900001\": 168", "\"900001\": 100");
        let page = read(other.as_bytes(), Lang::French, false).unwrap();
        assert!(page.price.is_none());
    }

    #[test]
    fn falls_back_to_english() {
        let only = |known| {
            move |lang| {
                anyhow::ensure!(lang == known);
                Ok(lang)
            }
        };
        let found = |lang, known| in_either(lang, only(known)).ok();
        assert_eq!(found(Lang::French, Lang::French), Some(Lang::French));
        assert_eq!(found(Lang::French, Lang::English), Some(Lang::English));
        assert_eq!(found(Lang::English, Lang::French), None);
    }
}
