//! `fight-engine [--tables data/damage.json] <file>...`: checks genshin-fight files. Fails if
//! one of them has something to look at. With the tables, also works out the damage.

use std::process::ExitCode;

use anyhow::{Context, Result};
use fight_engine::Tables;

fn main() -> Result<ExitCode> {
    let mut code = ExitCode::SUCCESS;
    let mut paths: Vec<String> = std::env::args().skip(1).collect();
    let mut tables = None;
    if paths.first().is_some_and(|first| first == "--tables") {
        let path = paths.get(1).context("--tables needs a file")?;
        tables = Some(Tables::read(&read(path)?)?);
        paths.drain(..2);
    }
    for path in paths {
        let file = fight_engine::read(&read(&path)?).with_context(|| path.clone())?;
        let report = match &tables {
            Some(tables) => fight_engine::check_with(&file, tables),
            None => fight_engine::check(&file),
        };
        let verdict = if report.is_consistent() {
            "consistent"
        } else {
            code = ExitCode::FAILURE;
            "look closer"
        };
        println!("{path}: {verdict}");
        for check in &report.checks {
            println!(
                "  {:?}: {} confirmed, {} inferred, {} not checked, {} to look at",
                check.topic,
                check.confirmed,
                check.inferred,
                check.unchecked,
                check.findings.len()
            );
            if !check.reasons.is_empty() {
                let reasons = check.reasons.iter();
                let reasons: Vec<_> = reasons.map(|(why, n)| format!("{why:?} {n}")).collect();
                println!("    not checked: {}", reasons.join(", "));
            }
            for finding in &check.findings {
                println!("    {finding}");
            }
        }
    }
    Ok(code)
}

fn read(path: &str) -> Result<String> {
    std::fs::read_to_string(path).with_context(|| path.to_owned())
}
