//! Numbers, durations and dates, written as each language does.

use aaru_core::account::gear;
use aaru_core::lang::Lang;
use chrono::{Datelike, NaiveDate};

use super::Text;

const MONTHS: [&str; 12] = [
    "janvier",
    "février",
    "mars",
    "avril",
    "mai",
    "juin",
    "juillet",
    "août",
    "septembre",
    "octobre",
    "novembre",
    "décembre",
];

fn french_day(day: NaiveDate) -> String {
    let month = MONTHS[day.month0() as usize];
    match day.day() {
        1 => format!("1er {month}"),
        number => format!("{number} {month}"),
    }
}

impl Text {
    /// One decimal, only when it matters: "25.6%", "20%".
    pub(super) fn short_percent(&self, ratio: f64) -> String {
        let value = (ratio * 1000.0).round() / 10.0;
        match self.lang {
            Lang::English => format!("{value}%"),
            Lang::French => format!("{value} %").replace('.', ","),
        }
    }

    /// Short enough for under an icon: "7.1M", "350k".
    pub fn short(&self, value: u64) -> String {
        let (value, unit) = match value {
            1_000_000.. => (value as f64 / 1e6, "M"),
            10_000.. => (value as f64 / 1e3, "k"),
            _ => return self.number(value as f64),
        };
        let digits = usize::from(value < 10.);
        let short = format!("{value:.digits$}{unit}");
        match self.lang {
            Lang::English => short,
            Lang::French => short.replace('.', ","),
        }
    }

    /// A round value, as beside a chart: "250k", "1M", "2.5M".
    pub fn round(&self, value: f64) -> String {
        let (value, unit) = match value {
            1e6.. => (value / 1e6, "M"),
            1e3.. => (value / 1e3, "k"),
            _ => (value, ""),
        };
        match self.lang {
            Lang::English => format!("{value}{unit}"),
            Lang::French => format!("{value}{unit}").replace('.', ","),
        }
    }

    /// "4.7"
    pub fn one_decimal(&self, value: f32) -> String {
        let value = format!("{value:.1}");
        match self.lang {
            Lang::English => value,
            Lang::French => value.replace('.', ","),
        }
    }

    /// Three digits, to follow damage at a glance: "1.53M", "48.2k".
    pub fn brief(&self, value: f64) -> String {
        // From where rounding would give "1000k".
        let (value, unit) = match value {
            999_500.0.. => (value / 1e6, "M"),
            10_000.0.. => (value / 1e3, "k"),
            _ => return self.number(value),
        };
        let digits = match value {
            99.95.. => 0,
            9.995.. => 1,
            _ => 2,
        };
        let brief = format!("{value:.digits$}{unit}");
        match self.lang {
            Lang::English => brief,
            Lang::French => brief.replace('.', ","),
        }
    }

    /// From metres: 840 -> "840 m", 12430 -> "12.4 km" or "12,4 km"
    pub fn distance(&self, metres: f32) -> String {
        if metres < 1000. {
            return format!("{metres:.0} m");
        }
        let km = metres / 1000.;
        if km >= 100. {
            return format!("{} km", self.number(f64::from(km)));
        }
        let km = format!("{km:.1} km");
        match self.lang {
            Lang::English => km,
            Lang::French => km.replace('.', ","),
        }
    }

    /// 21942.1 -> "21,942" or "21 942"
    pub fn number(&self, value: f64) -> String {
        let separator = match self.lang {
            Lang::English => ',',
            Lang::French => '\u{202f}',
        };
        let digits = format!("{:.0}", value.max(0.0));
        let mut out = String::new();
        for (i, digit) in digits.chars().enumerate() {
            if i > 0 && (digits.len() - i) % 3 == 0 {
                out.push(separator);
            }
            out.push(digit);
        }
        out
    }

    /// Heading of the fights of one day.
    pub fn day(&self, day: NaiveDate, today: NaiveDate) -> String {
        let (now, before) = match self.lang {
            Lang::English => ("Today", "Yesterday"),
            Lang::French => ("Aujourd'hui", "Hier"),
        };
        match (today - day).num_days() {
            0 => now.into(),
            1 => before.into(),
            _ if day.year() == today.year() => day.format("%d/%m").to_string(),
            _ => day.format("%d/%m/%Y").to_string(),
        }
    }

    /// "Today", "Monday 28 December"
    pub fn long_day(&self, day: NaiveDate, today: NaiveDate) -> String {
        if (0..=1).contains(&(today - day).num_days()) {
            return self.day(day, today);
        }
        let year = if day.year() == today.year() {
            String::new()
        } else {
            format!(" {}", day.year())
        };
        if self.lang == Lang::English {
            return format!("{}{year}", day.format("%A %-d %B"));
        }
        const DAYS: [&str; 7] = [
            "Lundi", "Mardi", "Mercredi", "Jeudi", "Vendredi", "Samedi", "Dimanche",
        ];
        let name = DAYS[day.weekday().num_days_from_monday() as usize];
        format!("{name} {}{year}", french_day(day))
    }

    /// "From 3 July to 30 December 2026"
    pub fn span(&self, from: NaiveDate, to: NaiveDate) -> String {
        let named = |day: NaiveDate| match self.lang {
            Lang::English => day.format("%-d %B").to_string(),
            Lang::French => french_day(day),
        };
        let (start, end) = (named(from), named(to));
        let first = if from.year() == to.year() {
            String::new()
        } else {
            format!(" {}", from.year())
        };
        match self.lang {
            _ if from == to => format!("{end} {}", to.year()),
            Lang::English => format!("From {start}{first} to {end} {}", to.year()),
            Lang::French => format!("Du {start}{first} au {end} {}", to.year()),
        }
    }

    /// "1 fight", "3 fights"
    pub fn fight_count(&self, count: usize) -> String {
        let plural = if count > 1 { "s" } else { "" };
        match self.lang {
            Lang::English => format!("{count} fight{plural}"),
            Lang::French => format!("{count} combat{plural}"),
        }
    }

    /// With its year, wherever it is not among others.
    pub fn date(&self, day: NaiveDate) -> String {
        let format = match self.lang {
            Lang::English => "%b %-d, %Y",
            Lang::French => "%d/%m/%Y",
        };
        day.format(format).to_string()
    }

    /// How long fights are kept; 0: forever.
    pub fn days(&self, days: u32) -> String {
        match (self.lang, days) {
            (Lang::English, 0) => "Forever".into(),
            (Lang::French, 0) => "Toujours".into(),
            (Lang::English, _) => format!("{days} days"),
            (Lang::French, _) => format!("{days} jours"),
        }
    }

    pub fn percent(&self, ratio: f64) -> String {
        match self.lang {
            Lang::English => format!("{:.0}%", ratio * 100.0),
            Lang::French => format!("{:.0} %", ratio * 100.0),
        }
    }

    /// Progress of the exploration: 99.9% must not read as 100%.
    pub fn explored(&self, ratio: f64) -> String {
        // Without the thousandths first, 0.29 would give 28%.
        self.percent(((ratio * 1000.0).round() / 10.0).floor() / 100.0)
    }

    /// The same above 100%, with the highest known: "101.4 / 113.4%".
    pub fn explored_of(&self, ratio: f64, max: f64) -> String {
        let figure = |ratio: f64| format!("{:.1}", ratio * 100.0);
        match self.lang {
            Lang::English => format!("{} / {}%", figure(ratio), figure(max)),
            Lang::French => format!("{} / {} %", figure(ratio), figure(max)).replace('.', ","),
        }
    }

    /// The same, where nothing around says what the number is.
    pub fn area_explored(&self, ratio: f64) -> String {
        let percent = self.explored(ratio);
        match self.lang {
            Lang::English => format!("{percent} explored"),
            Lang::French => format!("{percent} d’exploration"),
        }
    }

    pub fn decimal(&self, value: f32) -> String {
        let value = gear::tenths(value.into());
        match self.lang {
            Lang::English => format!("{value:.1}"),
            Lang::French => format!("{value:.1}").replace('.', ","),
        }
    }

    pub fn precise(&self, ratio: f32) -> String {
        let percent = gear::tenths(f64::from(ratio) * 100.0);
        match self.lang {
            Lang::English => format!("{percent:.1}%"),
            Lang::French => format!("{percent:.1} %").replace('.', ","),
        }
    }

    /// "12 min", "1 h 24"
    pub fn long_duration(&self, seconds: i64) -> String {
        let minutes = seconds.max(0) / 60;
        match minutes / 60 {
            0 => format!("{minutes} min"),
            hours => format!("{hours} h {:02}", minutes % 60),
        }
    }

    /// A whole number of seconds: "45 s", "2 min", "1 min 05".
    pub fn length(&self, seconds: u32) -> String {
        match (seconds / 60, seconds % 60) {
            (0, seconds) => format!("{seconds} s"),
            (minutes, 0) => format!("{minutes} min"),
            (minutes, seconds) => format!("{minutes} min {seconds:02}"),
        }
    }

    /// "2 min+"
    pub fn at_least(&self, seconds: u32) -> String {
        let length = self.length(seconds);
        match self.lang {
            Lang::English => format!("{length}+"),
            Lang::French => format!("{length} et plus"),
        }
    }

    pub fn at_most(&self, seconds: u32) -> String {
        let length = self.length(seconds);
        match self.lang {
            Lang::English => format!("Up to {length}"),
            Lang::French => format!("Jusqu'à {length}"),
        }
    }

    pub fn hidden_fights(&self, count: usize) -> String {
        let number = self.number(count as f64);
        match (self.lang, count) {
            (Lang::English, 0) => "No hidden fight".into(),
            (Lang::English, 1) => "1 hidden fight".into(),
            (Lang::English, _) => format!("{number} hidden fights"),
            (Lang::French, 0) => "Aucun combat masqué".into(),
            (Lang::French, 1) => "1 combat masqué".into(),
            (Lang::French, _) => format!("{number} combats masqués"),
        }
    }

    pub fn exact_seconds(&self, seconds: f64) -> String {
        match self.lang {
            Lang::English => format!("{seconds:.2} s"),
            Lang::French => format!("{seconds:.2} s").replace('.', ","),
        }
    }

    pub fn seconds(&self, seconds: f64) -> String {
        match self.lang {
            Lang::English => format!("{seconds:.1} s"),
            Lang::French => format!("{seconds:.1} s").replace('.', ","),
        }
    }
}
