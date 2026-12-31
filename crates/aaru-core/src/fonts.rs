//! Inter, the letters of the window, of the overlay and of its web page: the same everywhere.
//! Made by `crates/aaru-core/src/fonts/make.py`, which says what is left out.

use std::fs;
use std::path::Path;

use crate::wishes::wish_log;

pub const FAMILY: &str = "Inter";

pub const FILES: [(&str, u16, &[u8]); 4] = [
    (
        "Inter-Regular.ttf",
        400,
        include_bytes!("fonts/Inter-Regular.ttf"),
    ),
    (
        "Inter-Medium.ttf",
        500,
        include_bytes!("fonts/Inter-Medium.ttf"),
    ),
    (
        "Inter-SemiBold.ttf",
        600,
        include_bytes!("fonts/Inter-SemiBold.ttf"),
    ),
    (
        "Inter-Bold.ttf",
        700,
        include_bytes!("fonts/Inter-Bold.ttf"),
    ),
];

pub fn file(name: &str) -> Option<&'static [u8]> {
    let known = FILES.iter().find(|(file, ..)| *file == name);
    known.map(|(_, _, content)| *content)
}

/// Family of the game's own letters. Its file says a weight of 400, however bold they are.
pub const OF_THE_GAME: &str = "SDK_SC_Web";
const IN_THE_GAME: &str = "StreamingAssets/MiHoYoSDKRes/HttpServerResources/font/zh-cn.ttf";
/// It was 11.6 MB on 2026-12-31.
const HEAVIEST: u64 = 40 * 1024 * 1024;

/// The game's own letters, read where it is installed. They belong to others: never copied
/// elsewhere, sent, nor put in the repository or in a release.
pub fn of_the_game() -> Option<Vec<u8>> {
    read(&wish_log::installed()?)
}

fn read(game: &Path) -> Option<Vec<u8>> {
    let file = game.join(IN_THE_GAME);
    let known = file.metadata().is_ok_and(|file| file.len() <= HEAVIEST);
    known.then(|| fs::read(file).ok())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_letters_of_the_game_where_it_is() {
        let game = std::env::temp_dir().join(format!("aaru-letters-{}", std::process::id()));
        assert_eq!(read(&game), None);
        let file = game.join(IN_THE_GAME);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, b"letters").unwrap();
        assert_eq!(read(&game).unwrap(), b"letters");
        fs::remove_dir_all(&game).unwrap();
    }
}
