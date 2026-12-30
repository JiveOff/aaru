//! What the player earned and spent, from the records that the game shows in Feedback.
//!
//! The game gives the last six months, and Aaru keeps what it has read.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io;
use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result};
use chrono::{Datelike, Days, NaiveDate, NaiveDateTime, TimeDelta};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::lang::Lang;
use crate::wishes;
use crate::wishes::web_key::WebKey;
use crate::wishes::wish_log::{PAUSE, Problem, Service};

/// Also the most the service gives.
const PAGE: usize = 20;
/// Far more than six months of play.
const MAX_PAGES: usize = 1000;
/// Read again each time, in case a record came late.
const OVERLAP: TimeDelta = TimeDelta::days(1);
pub(crate) const TIME: &str = "%Y-%m-%d %H:%M:%S";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Coin {
    Primogem,
    Crystal,
    Resin,
}

impl Coin {
    pub const ALL: [Self; 3] = [Self::Primogem, Self::Crystal, Self::Resin];

    /// The page of the service, and the number that goes with it.
    fn page(self) -> (&'static str, u8) {
        match self {
            Self::Primogem => ("GetPrimogemLog", 1),
            Self::Crystal => ("GetCrystalLog", 1),
            Self::Resin => ("GetResinLog", 4),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Line {
    pub id: u64,
    /// As the game gives it, assumed to be on the server's clock like that of the wishes.
    pub time: NaiveDateTime,
    /// Negative when spent.
    pub amount: i64,
    /// In the language it was asked in.
    pub reason: String,
    /// From a file, until the game's service gives it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub imported: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ledger {
    pub timezone: i32,
    /// Unix milliseconds of the last complete reading.
    pub read_at: Option<i64>,
    /// Language of the reasons.
    lang: Option<Lang>,
    /// Oldest to newest.
    lines: BTreeMap<Coin, Vec<Line>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    pub gained: i64,
    /// Positive.
    pub spent: i64,
    /// What was gained by reason, the largest first.
    pub sources: Vec<(String, i64)>,
    /// The same for what was spent.
    pub uses: Vec<(String, i64)>,
}

/// A week, from its Monday.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Week {
    pub monday: NaiveDate,
    pub gained: i64,
    pub spent: i64,
}

impl Ledger {
    pub fn is_empty(&self) -> bool {
        self.lines.values().all(Vec::is_empty)
    }

    /// The lines are not in this language: the next reading asks for them again.
    pub fn translatable(&self, lang: Lang) -> bool {
        self.lang.is_some_and(|known| known != lang)
    }

    pub fn lines(&self, coin: Coin) -> &[Line] {
        self.lines.get(&coin).map_or(&[], Vec::as_slice)
    }

    /// From this time on.
    pub fn since(&self, coin: Coin, from: Option<NaiveDateTime>) -> &[Line] {
        let lines = self.lines(coin);
        &lines[lines.partition_point(|line| Some(line.time) < from)..]
    }

    /// Every week from the first line to the last, empty ones included.
    pub fn weeks(&self, coin: Coin) -> Vec<Week> {
        let mut weeks: Vec<Week> = Vec::new();
        for line in self.lines(coin) {
            let monday = monday(line.time.date());
            while weeks.last().is_none_or(|last| last.monday < monday) {
                let next = weeks
                    .last()
                    .map_or(monday, |last| last.monday + Days::new(7));
                weeks.push(Week {
                    monday: next,
                    gained: 0,
                    spent: 0,
                });
            }
            if let Some(week) = weeks.last_mut() {
                week.gained += line.amount.max(0);
                week.spent += (-line.amount).max(0);
            }
        }
        weeks
    }

    /// The last record too old to be read again. A file may have gaps, so its lines do not
    /// count.
    fn known(&self, coin: Coin) -> u64 {
        let read = || self.lines(coin).iter().filter(|line| !line.imported);
        let Some(last) = read().next_back() else {
            return 0;
        };
        let old = read().take_while(|line| line.time < last.time - OVERLAP);
        old.map(|line| line.id).max().unwrap_or(0)
    }

    /// The new lines take the place of those that have the same ID.
    fn merge(&mut self, coin: Coin, new: Vec<Line>) {
        let old = self.lines.remove(&coin).unwrap_or_default();
        self.lines.insert(coin, join(old, new));
    }

    /// Adds the lines of a file, and tells how many are new. Those already there stay as they
    /// are.
    pub fn import(&mut self, file: BTreeMap<Coin, Vec<Line>>) -> usize {
        let mut added = 0;
        for (coin, lines) in file {
            let known = self.lines.remove(&coin).unwrap_or_default();
            let before = known.len();
            let all = join(lines, known);
            added += all.len() - before;
            self.lines.insert(coin, all);
        }
        added
    }

    /// Empty if there is no file yet. The game forgets old records, so a damaged file is set
    /// aside rather than overwritten. After an error, nothing must be saved there.
    pub fn load(path: &Path) -> io::Result<Self> {
        let json = match fs::read(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            json => json?,
        };
        if let Ok(saved) = serde_json::from_slice(&json) {
            return Ok(saved);
        }
        fs::rename(path, path.with_extension("damaged.json"))?;
        Ok(Self::default())
    }

    /// Never leaves a half-written file behind.
    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        let part = path.with_extension("part");
        fs::write(&part, serde_json::to_vec(self)?)
            .and_then(|()| fs::rename(&part, path))
            .with_context(|| path.display().to_string())
    }
}

/// `better` wins for the same ID. The other lines then take its words, when the lines in both
/// tell which reason is which: they may be in another language.
fn join(lines: Vec<Line>, better: Vec<Line>) -> Vec<Line> {
    let mut by_id: BTreeMap<u64, Line> = lines.into_iter().map(|line| (line.id, line)).collect();
    // `None` if it stands for several reasons.
    let mut words: HashMap<String, Option<String>> = HashMap::new();
    for line in &better {
        if let Some(other) = by_id.remove(&line.id) {
            let word = words
                .entry(other.reason)
                .or_insert_with(|| Some(line.reason.clone()));
            if word.as_ref() != Some(&line.reason) {
                *word = None;
            }
        }
    }
    for line in by_id.values_mut() {
        if let Some(Some(word)) = words.get(&line.reason) {
            line.reason.clone_from(word);
        }
    }
    by_id.extend(better.into_iter().map(|line| (line.id, line)));
    let mut lines: Vec<Line> = by_id.into_values().collect();
    lines.sort_by_key(|line| (line.time, line.id));
    lines
}

fn monday(day: NaiveDate) -> NaiveDate {
    day - Days::new(day.weekday().num_days_from_monday().into())
}

pub fn totals(lines: &[Line]) -> Totals {
    let gained = lines.iter().map(|line| (line, line.amount));
    let spent = lines.iter().map(|line| (line, -line.amount));
    let (gained, sources) = by_reason(gained);
    let (spent, uses) = by_reason(spent);
    Totals {
        gained,
        spent,
        sources,
        uses,
    }
}

/// Only counts what is above zero.
fn by_reason<'a>(lines: impl Iterator<Item = (&'a Line, i64)>) -> (i64, Vec<(String, i64)>) {
    let mut reasons: HashMap<&str, i64> = HashMap::new();
    for (line, amount) in lines.filter(|(_, amount)| *amount > 0) {
        *reasons.entry(&line.reason).or_default() += amount;
    }
    let reasons = reasons.into_iter().map(|(name, n)| (name.to_owned(), n));
    let mut reasons: Vec<_> = reasons.collect();
    reasons.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    (reasons.iter().map(|(_, n)| n).sum(), reasons)
}

/// What a reading gave.
#[derive(Debug)]
pub struct Reading {
    pub uid: u64,
    pub ledger: Ledger,
    /// Why some currencies are left as they were.
    pub problem: Option<Problem>,
}

/// Reads what is new. `saved` gives what is known of an account, `now` is in Unix
/// milliseconds, and `progress` gets the number of lines read so far.
pub fn read<A, P>(
    service: &mut Service<A, P>,
    key: &WebKey,
    lang: Lang,
    now: i64,
    saved: impl Fn(u64) -> io::Result<Ledger>,
    mut progress: impl FnMut(usize),
) -> Result<Reading, Problem>
where
    A: FnMut(&str) -> Result<Value, Problem>,
    P: FnMut(Duration),
{
    let player = service.call(&address(key, "GetUserInfo", lang))?;
    let uid = number(&player["uid"]).and_then(|uid| u64::try_from(uid).ok());
    let uid = uid.filter(|uid| *uid != 0).ok_or(Problem::Refused(None))?;
    let mut ledger = saved(uid).map_err(|_| Problem::Saved)?;
    ledger.timezone = wishes::timezone(uid);
    // The reasons of before are in another language.
    let again = ledger.lang != Some(lang);
    let mut problem = None;
    let mut count = 0;
    for coin in Coin::ALL {
        let known = if again { 0 } else { ledger.known(coin) };
        (service.pause)(PAUSE);
        let lines = read_coin(service, key, lang, coin, known, |new| {
            count += new;
            progress(count);
        });
        match lines {
            Ok(lines) => ledger.merge(coin, lines),
            // A gap in the middle would never be filled later: all of a currency, or nothing.
            Err(e) => {
                problem = Some(e);
                break;
            }
        }
    }
    if problem.is_none() {
        ledger.lang = Some(lang);
        ledger.read_at = Some(now);
    }
    Ok(Reading {
        uid,
        ledger,
        problem,
    })
}

fn read_coin<A, P>(
    service: &mut Service<A, P>,
    key: &WebKey,
    lang: Lang,
    coin: Coin,
    known: u64,
    mut progress: impl FnMut(usize),
) -> Result<Vec<Line>, Problem>
where
    A: FnMut(&str) -> Result<Value, Problem>,
    P: FnMut(Duration),
{
    let (page, kind) = coin.page();
    let start = address(key, page, lang) + &format!("&size={PAGE}&selfquery_type={kind}");
    let mut lines: Vec<Line> = Vec::new();
    for _ in 0..MAX_PAGES {
        let after = lines.last().map_or(0, |line| line.id);
        let data = service.call(&format!("{start}&end_id={after}"))?;
        let list = match &data["list"] {
            Value::Array(list) => list.as_slice(),
            Value::Null => &[],
            _ => return Err(Problem::Refused(None)),
        };
        for entry in list {
            let line = line(entry).ok_or(Problem::Refused(None))?;
            if line.id <= known {
                return Ok(lines);
            }
            // The same page again would loop forever.
            if lines.last().is_some_and(|last| line.id >= last.id) {
                return Err(Problem::Refused(None));
            }
            lines.push(line);
        }
        progress(list.len());
        if list.len() < PAGE {
            return Ok(lines);
        }
        (service.pause)(PAUSE);
    }
    Err(Problem::Refused(None))
}

fn address(key: &WebKey, page: &str, lang: Lang) -> String {
    let lang = match lang {
        Lang::English => "en",
        Lang::French => "fr",
    };
    key.address(&format!("/common/hk4e_self_help_query/User/{page}")) + "&lang=" + lang
}

/// The service writes some numbers as text.
fn number(value: &Value) -> Option<i64> {
    value.as_i64().or_else(|| value.as_str()?.parse().ok())
}

fn line(entry: &Value) -> Option<Line> {
    let time = entry["datetime"]
        .as_str()
        .or_else(|| entry["time"].as_str());
    Some(Line {
        id: u64::try_from(number(&entry["id"])?).ok()?,
        time: NaiveDateTime::parse_from_str(time?, TIME).ok()?,
        amount: number(&entry["add_num"])?,
        reason: entry["reason"].as_str()?.trim().to_owned(),
        imported: false,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const UID: u64 = 700_000_001;

    fn at(hours: u64) -> NaiveDateTime {
        let start = NaiveDateTime::parse_from_str("2026-12-01 00:00:00", TIME).unwrap();
        start + TimeDelta::hours(hours as i64)
    }

    /// `count` primogem records, one an hour, and nothing else.
    fn fake(count: u64) -> impl FnMut(&str) -> Result<Value, Problem> {
        move |url| {
            let value = |name: &str| {
                let (_, rest) = url.split_once(&format!("&{name}="))?;
                rest.split('&').next()
            };
            let data = if url.contains("/GetUserInfo?") {
                json!({ "uid": UID.to_string(), "region": "os_euro" })
            } else if url.contains("/GetPrimogemLog?") {
                let end = match value("end_id").unwrap().parse().unwrap() {
                    0 => count + 1,
                    id => id,
                };
                let lang = value("lang").unwrap();
                let list = (1..end).rev().take(PAGE).map(|id| {
                    let amount = if id % 10 == 0 { -160 } else { 20 };
                    json!({ "id": id.to_string(), "add_num": amount.to_string(),
                            "reason": format!("{lang} {}", id % 2),
                            "datetime": at(id).format(TIME).to_string() })
                });
                json!({ "list": list.collect::<Vec<_>>() })
            } else {
                json!({ "list": [] })
            };
            Ok(json!({ "retcode": 0, "data": data }))
        }
    }

    fn read_with(
        ask: impl FnMut(&str) -> Result<Value, Problem>,
        lang: Lang,
        saved: &Ledger,
    ) -> (Reading, usize) {
        let mut asked = 0;
        let mut ask = ask;
        let mut service = Service {
            ask: |url: &str| {
                asked += 1;
                ask(url)
            },
            pause: |_| {},
        };
        let key = WebKey::test("key");
        let reading = read(&mut service, &key, lang, 5, |_| Ok(saved.clone()), |_| {});
        (reading.unwrap(), asked)
    }

    #[test]
    fn reads_everything_then_only_what_is_new() {
        let (first, asked) = read_with(fake(200), Lang::English, &Ledger::default());
        assert_eq!((first.uid, first.problem), (UID, None));
        assert_eq!(first.ledger.lines(Coin::Primogem).len(), 200);
        assert_eq!(first.ledger.read_at, Some(5));
        // The player, 11 pages of primogems, one for each other currency.
        assert_eq!(asked, 14);

        let (second, asked) = read_with(fake(203), Lang::English, &first.ledger);
        let ids: Vec<u64> = second
            .ledger
            .lines(Coin::Primogem)
            .iter()
            .map(|l| l.id)
            .collect();
        assert_eq!(ids, (1..=203).collect::<Vec<_>>());
        assert_eq!(asked, 5);
    }

    #[test]
    fn another_language_reads_the_reasons_again() {
        let (english, _) = read_with(fake(50), Lang::English, &Ledger::default());
        let (french, _) = read_with(fake(50), Lang::French, &english.ledger);
        let lines = french.ledger.lines(Coin::Primogem);
        assert_eq!(lines.len(), 50);
        assert!(lines.iter().all(|line| line.reason.starts_with("fr ")));
        assert!(english.ledger.translatable(Lang::French));
        assert!(!french.ledger.translatable(Lang::French));
    }

    #[test]
    fn what_the_service_forgot_stays() {
        let (before, _) = read_with(fake(200), Lang::English, &Ledger::default());
        for lang in [Lang::English, Lang::French] {
            let mut whole = fake(300);
            // Only the newest ones are left.
            let forgetful = |url: &str| {
                let mut answer = whole(url)?;
                if let Some(list) = answer["data"]["list"].as_array_mut() {
                    list.retain(|line| number(&line["id"]) > Some(250));
                }
                Ok(answer)
            };
            let (after, _) = read_with(forgetful, lang, &before.ledger);
            assert_eq!(after.problem, None);
            let lines = after.ledger.lines(Coin::Primogem);
            let ids: Vec<u64> = lines.iter().map(|line| line.id).collect();
            assert_eq!(ids, (1..=200).chain(251..=300).collect::<Vec<_>>());
            assert!(lines[..200].iter().all(|l| l.reason.starts_with("en ")));
            assert!(lines[200..].iter().all(|l| !l.reason.is_empty()));
        }
    }

    fn from_file(ids: std::ops::RangeInclusive<u64>, reason: &str) -> BTreeMap<Coin, Vec<Line>> {
        let lines = ids.map(|id| Line {
            id,
            time: at(id),
            amount: 1,
            reason: format!("{reason} {}", id % 2),
            imported: true,
        });
        BTreeMap::from([(Coin::Primogem, lines.collect())])
    }

    #[test]
    fn a_file_never_replaces_what_was_read() {
        let (read, _) = read_with(fake(200), Lang::English, &Ledger::default());
        let mut ledger = read.ledger.clone();
        assert_eq!(ledger.import(from_file(190..=210, "id")), 10);
        let lines = ledger.lines(Coin::Primogem);
        assert_eq!(lines[..200], *read.ledger.lines(Coin::Primogem));
        // Said as the others are, from the lines in both.
        assert_eq!(lines[200].reason, "en 1");
        assert_eq!(ledger.import(from_file(190..=210, "id")), 0);
    }

    #[test]
    fn a_file_hides_nothing_from_the_next_reading() {
        let mut ledger = Ledger::default();
        ledger.import(from_file(150..=180, "id"));
        ledger.import(from_file(201..=300, "id"));
        let (reading, _) = read_with(fake(200), Lang::English, &ledger);
        let lines = reading.ledger.lines(Coin::Primogem);
        let ids: Vec<u64> = lines.iter().map(|line| line.id).collect();
        assert_eq!(ids, (1..=300).collect::<Vec<_>>());
        // The service's lines took the place of the file's, and lent their words to the rest.
        assert!(lines[..200].iter().all(|line| !line.imported));
        assert!(lines.iter().all(|line| line.reason.starts_with("en ")));
    }

    #[test]
    fn a_reading_cut_short_leaves_no_gap() {
        let (known, _) = read_with(fake(50), Lang::English, &Ledger::default());
        let mut pages = 0;
        let mut whole = fake(200);
        let cut = |url: &str| {
            pages += 1;
            if pages > 3 {
                return Err(Problem::Offline);
            }
            whole(url)
        };
        let (reading, _) = read_with(cut, Lang::English, &known.ledger);
        assert_eq!(reading.problem, Some(Problem::Offline));
        assert_eq!(reading.ledger, known.ledger);
    }

    #[test]
    fn stops_when_what_was_saved_cannot_be_read() {
        let mut service = Service {
            ask: fake(50),
            pause: |_| {},
        };
        let key = WebKey::test("key");
        let locked = |_| Err(io::ErrorKind::PermissionDenied.into());
        let reading = read(&mut service, &key, Lang::English, 5, locked, |_| {});
        assert_eq!(reading.unwrap_err(), Problem::Saved);
    }

    #[test]
    fn only_a_missing_or_damaged_file_starts_again() {
        let folder = std::env::temp_dir().join(format!("ledger-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("ledger.json");
        assert!(Ledger::load(&path).unwrap().is_empty());
        fs::write(&path, "{").unwrap();
        assert!(Ledger::load(&path).unwrap().is_empty());
        assert!(folder.join("ledger.damaged.json").exists());
        // A folder cannot be read as a file, whoever runs the test.
        fs::create_dir(&path).unwrap();
        assert!(Ledger::load(&path).is_err());
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn adds_up_by_reason_and_by_week() {
        let (reading, _) = read_with(fake(200), Lang::English, &Ledger::default());
        let ledger = reading.ledger;
        let all = totals(ledger.since(Coin::Primogem, None));
        assert_eq!((all.gained, all.spent), (180 * 20, 20 * 160));
        let sources = [("en 1".to_owned(), 2000), ("en 0".to_owned(), 1600)];
        assert_eq!(all.sources, sources);
        assert_eq!(ledger.since(Coin::Primogem, Some(at(199))).len(), 2);

        let weeks = ledger.weeks(Coin::Primogem);
        assert_eq!(weeks.len(), 2);
        assert_eq!(weeks[0].monday.to_string(), "2026-11-30");
        assert_eq!(weeks.iter().map(|w| w.gained).sum::<i64>(), all.gained);
        assert_eq!(weeks.iter().map(|w| w.spent).sum::<i64>(), all.spent);
    }

    #[test]
    fn keeps_what_it_saved() {
        let (reading, _) = read_with(fake(30), Lang::French, &Ledger::default());
        let json = serde_json::to_string(&reading.ledger).unwrap();
        assert!(!json.contains("key"));
        assert_eq!(
            serde_json::from_str::<Ledger>(&json).unwrap(),
            reading.ledger
        );
    }
}
