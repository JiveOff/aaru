//! The numbers are shared by the whole process: a single test here.

use std::fs;

use aaru_core::protocol::{self, Command};

#[test]
fn uses_a_file_unless_it_is_missing_or_outdated() {
    let path = std::env::temp_dir().join(format!("protocol-{}.toml", std::process::id()));
    let text =
        include_str!("../../../config/protocol.toml").replace("command = 9390", "command = 1");
    let write = |game: &str| {
        let line = text.lines().find(|l| l.starts_with("game = ")).unwrap();
        fs::write(&path, text.replace(line, &format!("game = {game}"))).unwrap();
    };
    protocol::load(&path).unwrap();
    write("[7, 2]");
    protocol::load(&path).unwrap();
    fs::write(&path, "game = ").unwrap();
    assert!(protocol::load(&path).is_err());
    // Neither a missing, an older nor a damaged file is used: this one still can be.
    write("[99, 10]");
    protocol::load(&path).unwrap();
    fs::remove_file(&path).unwrap();

    let protocol = protocol::current();
    assert_eq!(protocol.game, (99, 10));
    assert_eq!(protocol.identify(1), Some(Command::Scene));
}
