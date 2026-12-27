//! What a character's talents and constellations do, asked to gi.yatta.moe when their
//! page is opened. Nothing is kept on this computer.

use std::collections::BTreeMap;

use anyhow::{Context, Result};
use serde::Deserialize;

use crate::combat::Element;
use crate::lang::Lang;

const SITE: &str = "https://gi.yatta.moe/api/v2";
/// The heaviest answers are about 100 KB.
#[cfg(windows)]
const MAX_BYTES: u64 = 4 * 1024 * 1024;
pub const AETHER: u64 = 10000005;
pub const LUMINE: u64 = 10000007;

#[derive(Debug, PartialEq)]
pub struct Sheet {
    /// Attack, skill, burst, and for some a special sprint.
    pub skills: Vec<Talent>,
    pub passives: Vec<Talent>,
    pub constellations: Vec<Talent>,
}

#[derive(Debug, PartialEq)]
pub struct Talent {
    pub name: String,
    pub text: Vec<Span>,
    /// Name of its image, which `images::is_talent` accepts or not.
    pub icon: String,
    /// Its place among attack, skill and burst: those that can be raised.
    pub slot: Option<usize>,
    /// Names and values, from level 1.
    levels: Vec<Vec<(String, String)>>,
}

impl Talent {
    /// Its damage, duration, cost... at this level, or at the closest one known.
    pub fn figures(&self, level: u32) -> &[(String, String)] {
        let last = self.levels.len().saturating_sub(1);
        let place = (level.max(1) as usize - 1).min(last);
        self.levels.get(place).map_or(&[], Vec::as_slice)
    }
}

/// A piece of text of a single style. Holds the line breaks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    /// 0xRRGGBB.
    pub color: Option<u32>,
    pub italic: bool,
}

/// Where a character is described. The Traveler has one page for each element.
pub fn address(avatar: u64, element: Option<Element>, lang: Lang) -> Option<String> {
    let folder = format!("{SITE}/{}/avatar/{avatar}", lang.code());
    if !matches!(avatar, AETHER | LUMINE) {
        return Some(folder);
    }
    Some(format!("{folder}-{}", element?.key()?))
}

/// Asks the site. `lumine`: how the texts call the Traveler.
pub fn ask(address: &str, lang: Lang, lumine: bool) -> Result<Sheet> {
    read(&download(address)?, lang, lumine)
}

/// The request holds the address, and nothing else about the player.
#[cfg(windows)]
fn download(address: &str) -> Result<Vec<u8>> {
    let agent = crate::web::agent(std::time::Duration::from_secs(20));
    let mut answer = agent.get(address).call()?;
    let body = answer.body_mut().with_config().limit(MAX_BYTES);
    Ok(body.read_to_vec()?)
}

/// Aaru only runs on Windows: elsewhere, it is only checked.
#[cfg(not(windows))]
fn download(_: &str) -> Result<Vec<u8>> {
    anyhow::bail!("only on Windows")
}

#[derive(Deserialize)]
struct Answer {
    data: Page,
}

#[derive(Deserialize)]
struct Page {
    talent: BTreeMap<u32, Entry>,
    #[serde(default)]
    constellation: Option<BTreeMap<u32, Entry>>,
}

#[derive(Deserialize)]
struct Entry {
    name: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    icon: Option<String>,
    /// 0: attack, skill or sprint; 1: burst; 2: passive.
    #[serde(default, rename = "type")]
    kind: Option<u32>,
    #[serde(default)]
    promote: Option<BTreeMap<u32, Level>>,
}

#[derive(Deserialize)]
struct Level {
    /// Such as "Skill DMG|{param1:F1P} ATK", the unused ones empty.
    description: Vec<String>,
    params: Vec<f64>,
}

fn read(answer: &[u8], lang: Lang, lumine: bool) -> Result<Sheet> {
    let page: Answer = serde_json::from_slice(answer).context("unexpected answer")?;
    let mut sheet = Sheet {
        skills: Vec::new(),
        passives: Vec::new(),
        constellations: Vec::new(),
    };
    for (place, entry) in page.data.talent {
        let passive = entry.kind == Some(2);
        let slot = match (entry.kind, place) {
            (Some(1), _) => Some(2),
            (Some(0), 0 | 1) => Some(place as usize),
            _ => None,
        };
        let list = if passive {
            &mut sheet.passives
        } else {
            &mut sheet.skills
        };
        list.push(entry.talent(slot, lang, lumine));
    }
    for entry in page.data.constellation.unwrap_or_default().into_values() {
        sheet.constellations.push(entry.talent(None, lang, lumine));
    }
    Ok(sheet)
}

impl Entry {
    fn talent(self, slot: Option<usize>, lang: Lang, lumine: bool) -> Talent {
        let levels = self.promote.unwrap_or_default().into_values();
        let plain = |text: &str| -> String {
            let spans = spans(text, lumine).into_iter();
            spans.map(|span| span.text).collect()
        };
        Talent {
            name: plain(&self.name),
            text: spans(&self.description.unwrap_or_default(), lumine),
            icon: self.icon.unwrap_or_default(),
            slot,
            levels: levels
                .map(|level| {
                    let lines = level.description.iter();
                    let lines = lines.filter_map(|line| line.split_once('|'));
                    lines
                        .map(|(name, value)| (plain(name), fill(value, &level.params, lang)))
                        .collect()
                })
                .collect(),
        }
    }
}

/// "{param1:F1P} ATK" -> "46.6% ATK"
fn fill(text: &str, params: &[f64], lang: Lang) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once("{param") {
        out.push_str(before);
        let Some((mark, after)) = after.split_once('}') else {
            return out;
        };
        let (number, format) = mark.split_once(':').unwrap_or((mark, "I"));
        let place = number.parse::<usize>().ok().and_then(|n| n.checked_sub(1));
        if let Some(value) = place.and_then(|place| params.get(place)) {
            out.push_str(&figure(*value, format, lang));
        }
        rest = after;
    }
    out + rest
}

/// `format`: "I" for a whole number, "F1" for one decimal, and "P" for a percentage.
fn figure(value: f64, format: &str, lang: Lang) -> String {
    let (format, percent) = match format.strip_suffix('P') {
        Some(format) => (format, true),
        None => (format, false),
    };
    let decimals = format.strip_prefix('F').and_then(|n| n.parse().ok());
    let value = if percent { value * 100. } else { value };
    let mut text = format!("{value:.*}", decimals.unwrap_or(0));
    // "12.0" says no more than "12".
    if text.contains('.') {
        text.truncate(text.trim_end_matches('0').trim_end_matches('.').len());
    }
    match lang {
        Lang::English if percent => text + "%",
        Lang::English => text,
        Lang::French if percent => text.replace('.', ",") + "\u{a0}%",
        Lang::French => text.replace('.', ","),
    }
}

/// Reads the game's markup: colours, italics, links, and words that depend on the
/// Traveler. What is unknown is left out.
fn spans(text: &str, lumine: bool) -> Vec<Span> {
    // A leading "#" announces words to choose.
    let text = text.strip_prefix('#').unwrap_or(text).replace("\\n", "\n");
    let mut out: Vec<Span> = Vec::new();
    let mut colors = Vec::new();
    let mut italic = false;
    let mut push = |words: &str, color: Option<u32>, italic: bool| {
        if words.is_empty() {
            return;
        }
        match out.last_mut() {
            Some(last) if (last.color, last.italic) == (color, italic) => last.text += words,
            _ => out.push(Span {
                text: words.into(),
                color,
                italic,
            }),
        }
    };
    let mut rest = text.as_str();
    while let Some(at) = rest.find(['<', '{']) {
        push(&rest[..at], colors.last().copied().flatten(), italic);
        let close = if rest[at..].starts_with('<') {
            '>'
        } else {
            '}'
        };
        let Some(end) = rest[at..].find(close) else {
            rest = &rest[at..];
            break;
        };
        let tag = &rest[at + 1..at + end];
        rest = &rest[at + end + 1..];
        let color = colors.last().copied().flatten();
        match tag {
            "i" => italic = true,
            "/i" => italic = false,
            "/color" => _ = colors.pop(),
            "NON_BREAK_SPACE" => push("\u{a0}", color, italic),
            _ => {
                if let Some(code) = tag.strip_prefix("color=#") {
                    let code = code.get(..6).and_then(|c| u32::from_str_radix(c, 16).ok());
                    colors.push(code);
                } else if let Some(words) = tag.strip_prefix(if lumine { "F#" } else { "M#" }) {
                    push(words, color, italic);
                }
            }
        }
    }
    push(rest, colors.last().copied().flatten(), italic);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Made up, in the shape of the site's answers.
    const ANSWER: &str = r##"{"response": 200, "data": {"id": 1, "talent": {
        "0": {"type": 0, "name": "Strike", "description": "Hits.", "icon": "Skill_A_01",
            "promote": {"1": {"level": 1, "description": ["1-Hit DMG|{param1:F1P}", ""], "params": [0.5, 0]}}},
        "1": {"type": 0, "name": "Leap", "description": null, "icon": "Skill_S_X", "promote": {
            "1": {"description": ["Leap DMG|{param1:F1P}+{param2:I} ATK", "CD|{param3:F1}s", ""], "params": [1.792, 500.7, 7.5]},
            "2": {"description": ["Leap DMG|{param1:F1P}+{param2:I} ATK", "CD|{param3:F1}s", ""], "params": [2, 600, 7]},
            "10": {"description": ["Leap DMG|{param1:F1P}+{param2:I} ATK", "CD|{param3:F1}s", ""], "params": [3, 900, 6]}}},
        "2": {"type": 0, "name": "Sprint", "description": "Runs.", "icon": "Skill_S_Y"},
        "3": {"type": 1, "name": "Storm", "description": "Blows.", "icon": "Skill_E_X"},
        "10": {"type": 2, "name": "Late", "description": "Helps.", "icon": "UI_Talent_S_X_06"},
        "4": {"type": 2, "name": "Early", "description": "Helps.", "icon": "UI_Talent_S_X_05"}
        }, "constellation": {"0": {"id": 0, "name": "First", "description": "More.", "icon": "UI_Talent_S_X_01"}}}}"##;

    #[test]
    fn reads_the_talents_in_order() {
        let sheet = read(ANSWER.as_bytes(), Lang::English, false).unwrap();
        let list = |talents: &[Talent]| -> Vec<(String, Option<usize>)> {
            talents.iter().map(|t| (t.name.clone(), t.slot)).collect()
        };
        assert_eq!(
            list(&sheet.skills),
            [
                ("Strike".into(), Some(0)),
                ("Leap".into(), Some(1)),
                ("Sprint".into(), None),
                ("Storm".into(), Some(2)),
            ]
        );
        assert_eq!(
            list(&sheet.passives),
            [("Early".into(), None), ("Late".into(), None)]
        );
        assert_eq!(sheet.constellations[0].icon, "UI_Talent_S_X_01");

        let leap = &sheet.skills[1];
        let line = |name: &str, value: &str| (name.to_owned(), value.to_owned());
        assert_eq!(
            leap.figures(1),
            [line("Leap DMG", "179.2%+501 ATK"), line("CD", "7.5s")]
        );
        // The levels follow their number, and the last one known is the limit.
        assert_eq!(leap.figures(3)[1], line("CD", "6s"));
        assert_eq!(leap.figures(15)[1], line("CD", "6s"));
        assert!(sheet.passives[0].figures(1).is_empty());

        let french = read(ANSWER.as_bytes(), Lang::French, false).unwrap();
        assert_eq!(
            french.skills[1].figures(1),
            [line("Leap DMG", "179,2\u{a0}%+501 ATK"), line("CD", "7,5s")]
        );
        assert!(read(b"<html>", Lang::English, false).is_err());
    }

    #[test]
    fn reads_the_markup_of_the_game() {
        let text = "#Deals <color=#99FFFFFF>Cryo {LINK#N1}DMG{/LINK}</color>.\\n{M#He}{F#She}{NON_BREAK_SPACE}<i>waits</i>";
        let span = |text: &str, color, italic| Span {
            text: text.into(),
            color,
            italic,
        };
        assert_eq!(
            spans(text, true),
            [
                span("Deals ", None, false),
                span("Cryo DMG", Some(0x99ffff), false),
                span(".\nShe\u{a0}", None, false),
                span("waits", None, true),
            ]
        );
        assert_eq!(spans(text, false)[2].text, ".\nHe\u{a0}");
        // Never closed: shown as it is.
        assert_eq!(spans("a < b", false), [span("a < b", None, false)]);
    }

    #[test]
    fn the_traveler_has_a_page_for_each_element() {
        let page = |avatar, element| address(avatar, element, Lang::French);
        assert_eq!(
            page(10000103, Some(Element::Geo)).unwrap(),
            "https://gi.yatta.moe/api/v2/fr/avatar/10000103"
        );
        assert_eq!(
            page(LUMINE, Some(Element::Pyro)).unwrap(),
            "https://gi.yatta.moe/api/v2/fr/avatar/10000007-pyro"
        );
        assert_eq!(page(AETHER, None), None);
    }
}
