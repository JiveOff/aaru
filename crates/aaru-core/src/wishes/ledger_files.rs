//! The history of the currencies as a CSV file: for spreadsheets, and to bring back lines that
//! the game has forgotten.
//!
//! `id;currency;amount;reason;time`, with one line for each of the game's. The IDs have 19
//! digits: a spreadsheet that takes them for numbers only keeps the first 15.

use std::collections::BTreeMap;

use chrono::{Datelike, NaiveDateTime};

use crate::wishes::ledger::{Coin, Ledger, Line, TIME};

const COLUMNS: [&str; 5] = ["id", "currency", "amount", "reason", "time"];
/// The game's IDs start with a time in seconds, then nine digits.
const FIRST_ID: u64 = 1_000_000_000_000_000_000;
/// Far more than the game gives or takes at once.
const LARGEST: i64 = 10_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unreadable {
    /// Not a text file, or one of the columns is missing.
    Columns,
    /// The number of the line in the file, from 1.
    Line(u64),
    /// A spreadsheet rounded the IDs.
    Rounded,
    /// No line at all.
    Empty,
}

fn name(coin: Coin) -> &'static str {
    match coin {
        Coin::Primogem => "primogem",
        Coin::Crystal => "crystal",
        Coin::Resin => "resin",
    }
}

/// Newest first, one currency after the other.
pub fn csv(ledger: &Ledger) -> String {
    let mut file = csv::WriterBuilder::new()
        .delimiter(b';')
        .terminator(csv::Terminator::CRLF)
        .from_writer(Vec::new());
    // Nothing can fail in memory, with as many fields each time.
    let _ = file.write_record(COLUMNS);
    for coin in Coin::ALL {
        for line in ledger.lines(coin).iter().rev() {
            let (id, amount) = (line.id.to_string(), line.amount.to_string());
            let time = line.time.format(TIME).to_string();
            let _ = file.write_record([&id, name(coin), &amount, &line.reason, &time]);
        }
    }
    let text = file.into_inner().unwrap_or_default();
    // The mark tells Excel that this is UTF-8.
    format!("\u{feff}{}", String::from_utf8_lossy(&text))
}

/// Everything or nothing. The columns can be in any order, among others, and separated by
/// semicolons, commas or tabs.
pub fn read(text: &str) -> Result<BTreeMap<Coin, Vec<Line>>, Unreadable> {
    let text = text.trim_start_matches('\u{feff}');
    let first = text.lines().next().unwrap_or_default();
    let count = |separator: &u8| first.bytes().filter(|byte| byte == separator).count();
    let separator = b";,\t".iter().copied().max_by_key(count);
    let mut file = csv::ReaderBuilder::new()
        .delimiter(separator.unwrap_or(b';'))
        .trim(csv::Trim::All)
        .from_reader(text.as_bytes());
    let head = file.headers().map_err(|_| Unreadable::Columns)?.clone();
    let place = |column: &str| {
        head.iter()
            .position(|name| name.eq_ignore_ascii_case(column))
    };
    let places = COLUMNS.map(place);
    if places.contains(&None) {
        return Err(Unreadable::Columns);
    }
    let places = places.map(Option::unwrap_or_default);

    let mut lines: BTreeMap<(Coin, u64), Line> = BTreeMap::new();
    let (mut count, mut rounded) = (0, 0);
    // What is wrong first, unless the IDs were rounded: that explains the rest.
    let mut wrong = None;
    for record in file.records() {
        let record =
            record.map_err(|e| Unreadable::Line(e.position().map_or(0, csv::Position::line)))?;
        let [id, currency, amount, reason, time] =
            places.map(|place| record.get(place).unwrap_or_default());
        if is_rounded(id) {
            rounded += 1;
        }
        count += 1;
        let at = record.position().map_or(0, csv::Position::line);
        let line = line(id, amount, reason, time);
        let coin = Coin::ALL
            .into_iter()
            .find(|coin| name(*coin).eq_ignore_ascii_case(currency));
        let (Some(coin), Some(line)) = (coin, line) else {
            wrong = wrong.or(Some(at));
            continue;
        };
        let known = lines.entry((coin, line.id)).or_insert_with(|| line.clone());
        if *known != line {
            wrong = wrong.or(Some(at));
        }
    }
    if rounded * 2 > count {
        return Err(Unreadable::Rounded);
    }
    if let Some(at) = wrong {
        return Err(Unreadable::Line(at));
    }
    if lines.is_empty() {
        return Err(Unreadable::Empty);
    }
    let mut coins: BTreeMap<Coin, Vec<Line>> = BTreeMap::new();
    for ((coin, _), line) in lines {
        coins.entry(coin).or_default().push(line);
    }
    Ok(coins)
}

/// "1.79812E+18", four zeros at the end, or a number with 53 bits: one real ID out of 250 looks
/// like that, so only many of them mean something.
fn is_rounded(id: &str) -> bool {
    match id.parse::<u64>() {
        Ok(id) => id >= FIRST_ID && (id % 10_000 == 0 || id % 256 == 0),
        Err(_) => id.contains(['e', 'E']) && id.replace(',', ".").parse::<f64>().is_ok(),
    }
}

fn line(id: &str, amount: &str, reason: &str, time: &str) -> Option<Line> {
    let id = id.parse().ok().filter(|id| *id >= FIRST_ID)?;
    let amount = amount.parse::<i64>().ok()?;
    let time = NaiveDateTime::parse_from_str(time, TIME).ok()?;
    let likely = (-LARGEST..=LARGEST).contains(&amount) && (2020..2100).contains(&time.year());
    likely.then(|| Line {
        id,
        time,
        amount,
        reason: reason.to_owned(),
        imported: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = "ID,Currency,Amount,Reason,Time\n";

    fn row(end: u32) -> String {
        format!(
            "17981208000000{end:05},primogem,20,Gift,2026-12-24 22:38:{:02}\n",
            end % 60
        )
    }

    #[test]
    fn reads_what_it_writes() {
        let mut lines = read(&format!("{HEAD}{}{}", row(21_582), row(21_581))).unwrap();
        let spent = &mut lines.get_mut(&Coin::Primogem).unwrap()[0];
        spent.amount = -160;
        spent.reason = "A \"wish\"; or two,\nreally".to_owned();
        lines.insert(Coin::Resin, lines[&Coin::Primogem].clone());
        let mut ledger = Ledger::default();
        assert_eq!(ledger.import(lines.clone()), 4);
        let text = csv(&ledger);
        assert!(text.starts_with("\u{feff}id;currency;amount;reason;time\r\n1798120800000021582;"));
        assert_eq!(read(&text).unwrap(), lines);
    }

    #[test]
    fn takes_columns_in_any_order() {
        let text = "time\tnote\treason\tid\tcurrency\tamount\n\
                    2026-12-24 22:38:13\tx\tGift\t1798120800000021582\tResin\t-40\n";
        let lines = read(text).unwrap();
        assert_eq!(lines[&Coin::Resin][0].amount, -40);
    }

    #[test]
    fn refuses_the_whole_file_for_one_bad_line() {
        let bad = |line: &str| read(&format!("{HEAD}{}{line}\n", row(1))).unwrap_err();
        for line in [
            "1798120800000000002,mora,20,Gift,2026-12-24 22:38:13",
            "1798120800000000002,primogem,many,Gift,2026-12-24 22:38:13",
            "1798120800000000002,primogem,20,Gift,24/12/2026 22:38",
            "1798120800000000002,primogem,20,Gift,0001-12-24 22:38:13",
            "2,primogem,20,Gift,2026-12-24 22:38:13",
            "1798120800000000002,primogem,20",
            // The same ID for something else.
            "1798120800000000001,primogem,60,Gift,2026-12-24 22:38:13",
        ] {
            assert_eq!(bad(line), Unreadable::Line(3), "{line}");
        }
        assert_eq!(read(""), Err(Unreadable::Columns));
        assert_eq!(read("id,amount\n1,2\n"), Err(Unreadable::Columns));
        assert_eq!(read(HEAD), Err(Unreadable::Empty));
    }

    #[test]
    fn tells_ids_that_a_spreadsheet_rounded() {
        let file = |ids: [&str; 3]| {
            let line = |id| format!("{id},primogem,20,Gift,2026-12-24 22:38:13\n");
            read(&(HEAD.to_owned() + &ids.map(line).concat()))
        };
        let excel = [
            "1798120800000020000",
            "1798120800000020000",
            "1798120800000030000",
        ];
        assert_eq!(file(excel), Err(Unreadable::Rounded));
        assert_eq!(file(["1.79812E+18"; 3]), Err(Unreadable::Rounded));
        let floats = [21_582, 21_999, 22_500]
            .map(|end: u64| ((1_798_120_800_000_000_000 + end) as f64 as u64).to_string());
        assert_eq!(
            file([&floats[0], &floats[1], &floats[2]]),
            Err(Unreadable::Rounded)
        );
    }
}
