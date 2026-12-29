//! Pages, as named in the menu.

pub struct Menu {
    pub overview: &'static str,
    pub live: &'static str,
    pub to_do: &'static str,
    pub characters: &'static str,
    pub artifacts: &'static str,
    pub inventory: &'static str,
    pub achievements: &'static str,
    pub exploration: &'static str,
    /// The group of pages about the game's world.
    pub world: &'static str,
    pub wishes: &'static str,
    pub training: &'static str,
    pub fights: &'static str,
    pub settings: &'static str,
}

pub(super) static ENGLISH: Menu = Menu {
    overview: "Overview",
    live: "Current fight",
    to_do: "To do",
    characters: "Characters",
    artifacts: "Artifacts",
    inventory: "Inventory",
    achievements: "Achievements",
    exploration: "Exploration",
    world: "World",
    wishes: "Wishes",
    training: "Training",
    fights: "Fights",
    settings: "Settings",
};

pub(super) static FRENCH: Menu = Menu {
    overview: "Accueil",
    live: "Combat en cours",
    to_do: "À faire",
    characters: "Personnages",
    artifacts: "Artéfacts",
    inventory: "Inventaire",
    achievements: "Succès",
    exploration: "Exploration",
    world: "Monde",
    wishes: "Vœux",
    training: "Entraînement",
    fights: "Combats",
    settings: "Réglages",
};
