//! Checks that what a `genshin-fight` file tells holds together (`docs/fight-format.md`).
//!
//! It never says that a fight is real, nor that someone cheated: what it cannot check is
//! counted as such, and what does not add up is worth a closer look.

mod buffs;
mod enemies;
mod field;
mod file;
mod gauges;
mod gear;
mod report;
mod shape;

use anyhow::{Result, ensure};

pub use file::{File, VERSION};
pub use report::{Check, Finding, Problem, Report, Topic};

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
