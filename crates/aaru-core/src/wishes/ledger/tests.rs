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
