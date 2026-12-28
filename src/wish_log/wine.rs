//! The game's folder on Linux: inside a "prefix", the folder that Wine shows to a game as
//! a Windows computer. Each launcher has its own place for them.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// From the user's folder. `*` stands for any folder.
const PLACES: [&str; 15] = [
    ".wine",
    // An Anime Game Launcher, installed as a package or with Flatpak.
    ".local/share/anime-game-launcher/prefix",
    ".local/share/anime-game-launcher/prefixes/*",
    ".var/app/moe.launcher.an-anime-game-launcher/data/anime-game-launcher/prefix",
    ".var/app/moe.launcher.an-anime-game-launcher/data/anime-game-launcher/prefixes/*",
    // Heroic.
    "Games/Heroic/Prefixes/*",
    "Games/Heroic/Prefixes/default/*",
    // Lutris, and umu on its own.
    "Games/*",
    "Games/umu/*",
    // Steam, also with Flatpak.
    ".local/share/Steam/steamapps/compatdata/*",
    ".steam/steam/steamapps/compatdata/*",
    ".var/app/com.valvesoftware.Steam/.local/share/Steam/steamapps/compatdata/*",
    // Bottles.
    ".local/share/bottles/bottles/*",
    ".var/app/com.usebottles.bottles/data/bottles/bottles/*",
    ".local/share/wineprefixes/*",
];

pub fn installed() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    // For any other place.
    let chosen = std::env::var_os("WINEPREFIX").map(PathBuf::from);
    let prefixes = PLACES.iter().flat_map(|place| folders(&home, place));
    find(chosen.into_iter().chain(prefixes))
}

fn folders(home: &Path, place: &str) -> Vec<PathBuf> {
    let Some(parent) = place.strip_suffix("/*") else {
        return vec![home.join(place)];
    };
    let inside = fs::read_dir(home.join(parent)).into_iter().flatten();
    inside.flatten().map(|entry| entry.path()).collect()
}

/// The game started last, if there are several.
fn find(prefixes: impl Iterator<Item = PathBuf>) -> Option<PathBuf> {
    let mut last: Option<(SystemTime, PathBuf)> = None;
    // Proton puts the prefix one folder lower.
    for prefix in prefixes.flat_map(|prefix| [prefix.join("pfx"), prefix]) {
        for user in folders(&prefix, "drive_c/users/*") {
            for log in super::logs(&user) {
                let Ok(at) = log.metadata().and_then(|log| log.modified()) else {
                    continue;
                };
                if last.as_ref().is_some_and(|(latest, _)| *latest >= at) {
                    continue;
                }
                let text = fs::read(&log).unwrap_or_default();
                let game = super::game_folder(&String::from_utf8_lossy(&text));
                if let Some(game) = game.and_then(|game| translate(&prefix, &game)) {
                    last = Some((at, game));
                }
            }
        }
    }
    last.map(|(_, game)| game)
}

/// A path of Windows, such as `Z:\games\Genshin`, on Linux: Wine has a link per drive.
fn translate(prefix: &Path, path: &Path) -> Option<PathBuf> {
    let path = path.to_str()?.replace('\\', "/");
    let (drive, folder) = path.split_once(":/")?;
    let drive = drive.to_ascii_lowercase();
    let folder = prefix.join(format!("dosdevices/{drive}:")).join(folder);
    folder.is_dir().then_some(folder)
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;

    #[test]
    fn finds_the_game_in_the_prefix_of_a_launcher() {
        let home = std::env::temp_dir().join(format!("aaru-wine-{}", std::process::id()));
        let game = home.join("disk/Genshin Impact game");
        fs::create_dir_all(game.join("GenshinImpact_Data")).unwrap();
        let find = || find(PLACES.iter().flat_map(|place| folders(&home, place)));
        assert_eq!(find(), None);

        // Heroic with Proton, the game being on another disk.
        let prefix = home.join("Games/Heroic/Prefixes/default/Genshin Impact/pfx");
        let logs = prefix.join("drive_c/users/steamuser/AppData/LocalLow/miHoYo/Genshin Impact");
        fs::create_dir_all(&logs).unwrap();
        fs::create_dir_all(prefix.join("dosdevices")).unwrap();
        symlink(home.join("disk"), prefix.join("dosdevices/z:")).unwrap();
        let log = logs.join("output_log.txt");
        fs::write(
            &log,
            "Loading\nWarmup file Z:/Genshin Impact game/GenshinImpact_Data/a.b\n",
        )
        .unwrap();
        let found = find().unwrap();
        assert_eq!(found.canonicalize().unwrap(), {
            let data = game.join("GenshinImpact_Data");
            data.canonicalize().unwrap()
        });

        // A drive that this prefix does not have.
        fs::write(&log, "Q:/Genshin Impact game/GenshinImpact_Data/a.b\n").unwrap();
        assert_eq!(find(), None);
        fs::remove_dir_all(&home).unwrap();
    }
}
