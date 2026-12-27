//! Réglages, gardés d'un lancement à l'autre dans le dossier de l'utilisateur.

use std::fs;
use std::path::{Path, PathBuf};

use aaru_core::lang::Lang;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::presence::Presence;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub language: Lang,
    pub discord: bool,
    /// Ce que Discord affiche. En dernier : TOML met les tableaux à la fin.
    pub presence: Presence,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Lang::default(),
            discord: true,
            presence: Presence::default(),
        }
    }
}

impl Settings {
    /// Fichier absent ou illisible : réglages par défaut.
    pub fn load() -> Self {
        file("settings.toml")
            .and_then(|path| fs::read_to_string(path).ok())
            .and_then(|text| toml::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> Result<()> {
        let path = file("settings.toml").context("user folder not found")?;
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(&path, toml::to_string(self)?).with_context(|| path.display().to_string())
    }
}

const FOLDER: &str = "Aaru";
/// Nom de l'application jusqu'en décembre 2026.
const OLD_FOLDER: &str = "Genshin Helper";

fn user_folder() -> Option<PathBuf> {
    Some(match std::env::var_os("APPDATA") {
        Some(folder) => PathBuf::from(folder),
        None => PathBuf::from(std::env::var_os("HOME")?).join(".config"),
    })
}

/// Un fichier du dossier de l'application, propre à l'utilisateur.
pub fn file(name: &str) -> Option<PathBuf> {
    Some(user_folder()?.join(FOLDER).join(name))
}

/// Reprend l'historique et les réglages de l'ancien nom. À appeler avant toute
/// lecture : un échec arrête tout, plutôt que de repartir de zéro.
pub fn adopt_old_folder() -> Result<()> {
    user_folder().map_or(Ok(()), |folder| adopt(&folder))
}

fn adopt(user: &Path) -> Result<()> {
    let (old, new) = (user.join(OLD_FOLDER), user.join(FOLDER));
    if old.is_dir() && !new.exists() {
        fs::rename(&old, &new).with_context(|| format!("cannot rename {}", old.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presence::Piece;

    #[test]
    fn survives_a_round_trip_and_missing_fields() {
        let settings = Settings {
            language: Lang::French,
            discord: false,
            presence: Presence {
                first: vec![Piece::Team, Piece::Dps],
                second: Vec::new(),
                favorite: Some(10000114),
                ..Presence::default()
            },
        };
        let text = toml::to_string(&settings).unwrap();
        assert_eq!(toml::from_str::<Settings>(&text).unwrap(), settings);
        assert_eq!(toml::from_str::<Settings>("").unwrap(), Settings::default());
    }

    #[test]
    fn keeps_what_the_old_name_saved() {
        let user = std::env::temp_dir().join(format!("aaru-{}", std::process::id()));
        let write = |folder: &str, text: &str| {
            fs::create_dir_all(user.join(folder)).unwrap();
            fs::write(user.join(folder).join("history.jsonl"), text).unwrap();
        };
        let read = || fs::read_to_string(user.join(FOLDER).join("history.jsonl")).unwrap();
        write(OLD_FOLDER, "old");
        adopt(&user).unwrap();
        assert_eq!(read(), "old");
        assert!(!user.join(OLD_FOLDER).exists());
        // Déjà repris : on n'écrase rien.
        write(OLD_FOLDER, "other");
        adopt(&user).unwrap();
        assert_eq!(read(), "old");
        fs::remove_dir_all(&user).unwrap();
    }
}
