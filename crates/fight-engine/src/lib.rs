//! Checks that what a `genshin-fight` file tells holds together (`docs/fight-format.md`).
//!
//! It never says that a fight is real, nor that someone cheated: what it cannot check is
//! counted as such, and what does not add up is worth a closer look.

mod buffs;
mod cooldowns;
mod enemies;
mod field;
mod file;
mod formula;
mod gauges;
mod gear;
mod report;
mod shape;
mod tables;

use anyhow::{Result, ensure};

pub use file::{File, VERSION};
pub use report::{Check, Finding, Problem, Reason, Report, Topic};
pub use tables::Tables;

pub fn read(text: &str) -> Result<File> {
    let file: File = serde_json::from_str(text)?;
    ensure!(file.format == "genshin-fight", "not a genshin-fight file");
    ensure!(
        file.version <= VERSION,
        "version {} is newer than this reader",
        file.version
    );
    Ok(file)
}

pub fn check(file: &File) -> Report {
    Report {
        checks: vec![
            shape::check(file),
            enemies::check(file),
            gauges::check(file),
            field::check(file),
            buffs::check(file),
            gear::check(file),
        ],
    }
}

/// Also the time between two bursts, and the damage of the hits worked out from what the characters
/// wear and the buffs.
pub fn check_with(file: &File, tables: &Tables) -> Report {
    let mut report = check(file);
    report.checks.push(cooldowns::check(file, tables));
    report.checks.push(formula::check(file, tables));
    report
}

/// Each hit of the team with its verdict, the closest amount, and the stats and buffs it was
/// worked out with.
pub fn explain(file: &File, tables: &Tables) -> Vec<serde_json::Value> {
    formula::explain(file, tables)
}
