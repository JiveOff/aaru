//! Images and icons embedded in the executable.

use std::borrow::Cow;

use anyhow::Result;
use gpui_kit::assets::AllAssets;
use gpui_kit::{AssetSource, SharedString};
use rust_embed::RustEmbed;

/// Filled by tools/fetch_images.py. Images at the root of the folder are for
/// the Discord portal.
#[derive(RustEmbed)]
#[folder = "../images"]
#[include = "*/*.webp"]
#[allow_missing = true]
struct Images;

/// Whether the executable holds this image, such as "avatars/10000087".
pub fn has_image(name: &str) -> bool {
    Images::get(&format!("{name}.webp")).is_some()
}

pub struct Files;

impl AssetSource for Files {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match path.strip_prefix("images/") {
            Some(name) => Ok(Images::get(name).map(|file| file.data)),
            None => AllAssets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        AllAssets.list(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_enemy_without_a_picture_is_noticed() {
        assert!(has_image("monsters/UI_MonsterIcon_Slime_Water_02"));
        assert!(!has_image("monsters/UI_MonsterIcon_None"));
    }

    #[test]
    fn images_are_inside_the_program() {
        for name in ["splash/10000087", "avatars/10000087", "elements/hydro"] {
            let file = Files.load(&format!("images/{name}.webp")).unwrap();
            assert!(file.is_some_and(|data| data.starts_with(b"RIFF")), "{name}");
        }
        assert!(Files.load("images/avatars/1.webp").unwrap().is_none());
    }
}
