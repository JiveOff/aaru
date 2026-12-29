//! The overlay for OBS.

pub struct Streaming {
    pub name: &'static str,
    pub detail: &'static str,
    pub address: &'static str,
    pub address_detail: &'static str,
    pub open: &'static str,
    pub example: &'static str,
    pub example_detail: &'static str,
    pub failed: &'static str,
}

pub(super) static ENGLISH: Streaming = Streaming {
    name: "Overlay for OBS",
    detail: "The same overlay as a web page, for those who capture only the game. It always shows the DPS, and the buffs, nearby chests and pity if they are on.",
    address: "Address for OBS",
    address_detail: "In OBS, add a Browser source with this address, and the size of your scene, such as 1920 × 1080. If OBS was opened before Aaru, refresh the source.",
    open: "Open in the browser",
    example: "Example fight",
    example_detail: "Shown while there is no fight, to place the source. Turned off when Aaru closes.",
    failed: "The page for OBS could not start",
};

pub(super) static FRENCH: Streaming = Streaming {
    name: "Overlay pour OBS",
    detail: "Le même overlay en page web, pour ceux qui ne capturent que le jeu. Il montre toujours le DPS, et les buffs, coffres proches et pity s'ils sont activés.",
    address: "Adresse pour OBS",
    address_detail: "Dans OBS, ajoute une source Navigateur avec cette adresse et la taille de ta scène, par exemple 1920 × 1080. Si OBS était ouvert avant Aaru, actualise la source.",
    open: "Ouvrir dans le navigateur",
    example: "Combat d'exemple",
    example_detail: "Affiché tant qu'il n'y a pas de combat, pour placer la source. Coupé quand Aaru se ferme.",
    failed: "La page pour OBS n'a pas pu démarrer",
};
