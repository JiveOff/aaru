//! `fight-engine <file>...`: checks genshin-fight files. Fails if one of them has
//! something to look at.

use std::process::ExitCode;

use anyhow::{Context, Result};

fn main() -> Result<ExitCode> {
    let mut code = ExitCode::SUCCESS;
    for path in std::env::args().skip(1) {
        let text = std::fs::read_to_string(&path).with_context(|| path.clone())?;
        let file = fight_engine::read(&text).with_context(|| path.clone())?;
        let report = fight_engine::check(&file);
        let verdict = if report.is_consistent() {
            "consistent"
        } else {
            code = ExitCode::FAILURE;
            "look closer"
        };
        println!("{path}: {verdict}");
        for check in &report.checks {
            println!(
                "  {:?}: {} confirmed, {} not checked, {} to look at",
                check.topic,
                check.confirmed,
                check.unchecked,
                check.findings.len()
            );
            for finding in &check.findings {
                println!("    {finding}");
            }
        }
    }
    Ok(code)
}
