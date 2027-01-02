//! Amounts read on the screen in the game and worked out by hand, without the engine.

use std::path::Path;

use fight_engine::{Check, Tables, Topic};
use serde_json::{Value, json};

fn formula(fight: &Value, tables: &Tables) -> Check {
    let file = fight_engine::read(&fight.to_string()).expect("a valid file");
    let report = fight_engine::check_with(&file, tables);
    let mut checks = report.checks.into_iter();
    checks
        .find(|check| check.topic == Topic::Formula)
        .expect("formulas were checked")
}

#[test]
fn hits_seen_in_the_game_are_right_and_refused_once_raised() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    // Made by tools/update.py, not in the repository.
    let Ok(tables) = std::fs::read_to_string(here.join("../../data/damage.json")) else {
        eprintln!("no data/damage.json: nothing compared");
        return;
    };
    let tables = Tables::read(&tables).expect("valid tables");
    for entry in std::fs::read_dir(here.join("tests/cases")).expect("the cases") {
        let path = entry.expect("a case").path();
        let case = std::fs::read_to_string(&path).expect("readable");
        let case: Value = serde_json::from_str(&case).expect("valid JSON");
        let mut fight = case["fight"].clone();
        let missing = case["not_followed"].as_array().map_or(0, Vec::len);
        let check = formula(&fight, &tables);
        assert_eq!(check.unchecked, missing, "{}", path.display());
        assert!(check.confirmed + check.inferred > 0, "{}", path.display());

        for event in fight["events"].as_array_mut().expect("events") {
            if let Some(damage) = event.get("damage").and_then(Value::as_f64) {
                event["damage"] = json!(damage * 1.01);
            }
        }
        let check = formula(&fight, &tables);
        let passed = check.confirmed + check.inferred;
        assert_eq!(passed, 0, "raised by 1%: {}", path.display());
    }
}
