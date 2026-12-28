//! The game's folder on Linux: inside a "prefix", the folder that Wine shows to a game as
//! a Windows computer. Each launcher has its own place for them.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

/// From the user's folder. `*` stands for any folder.
const PLACES: [&str; 18] = [
    ".wine",
    // TwinTail Launcher, also with Flatpak. A folder per copy of the game.
    ".local/share/twintaillauncher/compatibility/prefixes/hk4e_global/*",
    ".local/share/twintaillauncher/compatibility/prefixes/hk4e_cn/*",
    ".var/app/app.twintaillauncher.ttl/data/twintaillauncher/compatibility/prefixes/hk4e_global/*",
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

/// The prefixes in use when the game opened, for after it closes.
static SEEN: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// To call when the game opens.
pub fn remember() {
    *SEEN.lock().unwrap_or_else(PoisonError::into_inner) = running(Path::new("/proc"));
}

pub fn installed() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    // For any other place.
    let chosen = std::env::var_os("WINEPREFIX").map(PathBuf::from);
    let prefixes = PLACES.iter().flat_map(|place| folders(&home, place));
    let seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let running = running(Path::new("/proc"));
    let known = chosen.into_iter().chain(running).chain(seen);
    find(known.chain(prefixes))
}

/// The prefixes in use, wherever they are. Each one has a `wineserver`, which keeps its
/// folder open: the system lists the folders that a program has open. Nothing is read from
/// the game, nor from the memory of any program.
fn running(programs: &Path) -> Vec<PathBuf> {
    let programs = fs::read_dir(programs).into_iter().flatten().flatten();
    let servers = programs.map(|program| program.path()).filter(|program| {
        let name = fs::read(program.join("comm")).unwrap_or_default();
        name.starts_with(b"wineserver")
    });
    let open = servers.flat_map(|server| fs::read_dir(server.join("fd")).into_iter().flatten());
    let mut prefixes: Vec<PathBuf> = open
        .flatten()
        .filter_map(|file| fs::read_link(file.path()).ok())
        .filter(|folder| folder.join("drive_c").is_dir())
        .collect();
    prefixes.sort();
    prefixes.dedup();
    prefixes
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
    fn finds_a_prefix_in_use() {
        let folder = std::env::temp_dir().join(format!("aaru-server-{}", std::process::id()));
        let (list, prefix) = (folder.join("proc"), folder.join("odd place/my prefix"));
        fs::create_dir_all(prefix.join("drive_c")).unwrap();
        for (id, name) in [("12", "wineserver"), ("13", "bash")] {
            fs::create_dir_all(list.join(id).join("fd")).unwrap();
            fs::write(list.join(id).join("comm"), format!("{name}\n")).unwrap();
        }
        symlink(&prefix, list.join("13/fd/3")).unwrap();
        assert!(running(&list).is_empty());

        for (n, target) in [Path::new("/tmp"), Path::new("socket:[1]"), &prefix, &prefix]
            .iter()
            .enumerate()
        {
            symlink(target, list.join(format!("12/fd/{n}"))).unwrap();
        }
        assert_eq!(running(&list), [prefix]);
        fs::remove_dir_all(&folder).unwrap();
    }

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

        // TwinTail Launcher, started later.
        let later =
            home.join(".local/share/twintaillauncher/compatibility/prefixes/hk4e_global/1a-2b");
        fs::create_dir_all(later.parent().unwrap()).unwrap();
        fs::rename(prefix.parent().unwrap(), &later).unwrap();
        assert!(find().unwrap().starts_with(&later));
        let log = later.join("pfx").join(log.strip_prefix(&prefix).unwrap());

        // A drive that this prefix does not have.
        fs::write(&log, "Q:/Genshin Impact game/GenshinImpact_Data/a.b\n").unwrap();
        assert_eq!(find(), None);
        fs::remove_dir_all(&home).unwrap();
    }
}
