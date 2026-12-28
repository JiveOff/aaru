//! Whether the game is open, under Wine or Proton. Only reads the list of programs in
//! `/proc`, as `ps` does: the game's process itself is never opened.

use std::fs;
use std::path::Path;

/// The global and Chinese versions.
const NAMES: [&str; 2] = ["GenshinImpact.exe", "YuanShen.exe"];
/// Linux cuts the names of programs.
const NAME_LENGTH: usize = 15;

/// `None` when the system does not answer.
pub fn is_open() -> Option<bool> {
    is_in(Path::new("/proc"))
}

/// Whether this process is the game.
pub fn is(process: u32) -> bool {
    is_game(&Path::new("/proc").join(process.to_string()))
}

fn is_in(list: &Path) -> Option<bool> {
    let mut programs = fs::read_dir(list).ok()?.flatten().filter(|entry| {
        let name = entry.file_name();
        name.as_encoded_bytes().iter().all(u8::is_ascii_digit)
    });
    Some(programs.any(|program| is_game(&program.path())))
}

/// Wine names the program after the Windows one, unless the program renames itself. The
/// command it was started with stays.
fn is_game(program: &Path) -> bool {
    let read = |what| fs::read(program.join(what)).unwrap_or_default();
    let name = read("comm");
    let name = String::from_utf8_lossy(name.trim_ascii_end());
    if NAMES.iter().any(|game| same(&name, short(game))) {
        return true;
    }
    let command = read("cmdline");
    // Not the arguments: launchers have the game's path there.
    let command = command.split(|b| *b == 0).next().unwrap_or_default();
    let command = String::from_utf8_lossy(command);
    let file = command.rsplit(['/', '\\']).next().unwrap_or_default();
    NAMES.iter().any(|game| same(file, game))
}

fn short(name: &str) -> &str {
    &name[..name.len().min(NAME_LENGTH)]
}

fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_game_among_the_programs() {
        let list = std::env::temp_dir().join(format!("aaru-game-{}", std::process::id()));
        let start = |id: &str, name: &str, command: &str| {
            let folder = list.join(id);
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("comm"), format!("{name}\n")).unwrap();
            fs::write(folder.join("cmdline"), command).unwrap();
        };
        start(
            "12",
            "python3",
            "python3\0umu-run\0/games/GenshinImpact.exe\0",
        );
        start("13", "wineserver", "/usr/bin/wineserver\0");
        start("self", "GenshinImpact.e", "GenshinImpact.exe\0");
        assert_eq!(is_in(&list), Some(false));

        start("14", "GenshinImpact.e", "");
        assert_eq!(is_in(&list), Some(true));
        start(
            "14",
            "UnityMain",
            "Z:\\games\\Genshin Impact game\\GenshinImpact.exe\0-x\0",
        );
        assert_eq!(is_in(&list), Some(true));
        start("14", "YuanShen.exe", "");
        assert_eq!(is_in(&list), Some(true));

        fs::remove_dir_all(&list).unwrap();
        assert_eq!(is_in(&list), None);
    }
}
