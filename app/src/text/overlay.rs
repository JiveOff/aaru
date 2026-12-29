//! The overlay and its settings.

use aaru_core::lang::Lang;

use super::Text;
use crate::overlay::nearby::Shape;

pub struct Overlay {
    pub name: &'static str,
    pub tab: &'static str,
    pub detail: &'static str,
    #[cfg(target_os = "linux")]
    pub restart: &'static str,
    pub training: &'static str,
    pub training_detail: &'static str,
    pub log: &'static str,
    pub log_detail: &'static str,
    pub buffs: &'static str,
    pub buffs_detail: &'static str,
    pub buff_amounts: &'static str,
    pub buff_amounts_detail: &'static str,
    pub buff_ring: &'static str,
    pub buff_ring_detail: &'static str,
    /// The element, the time left.
    pub buff_rings: [&'static str; 2],
    pub chests: &'static str,
    pub chests_detail: &'static str,
    /// On the Map page, where the room is short.
    pub chests_here: &'static str,
    pub chests_shape: &'static str,
    pub chests_shape_detail: &'static str,
    /// In the order of `Shape::ALL`.
    shapes: [&'static str; 3],
    pub chests_range: &'static str,
    pub chests_range_detail: &'static str,
    pub chests_in_fights: &'static str,
    pub pity: &'static str,
    pub pity_detail: &'static str,
    /// Short: its room is counted.
    pub pity_character: &'static str,
    pub pity_weapon: &'static str,
    pub pity_standard: &'static str,
    pub pity_chronicled: &'static str,
    pub map: &'static str,
    pub map_detail: &'static str,
    pub placement: &'static str,
    pub placement_detail: &'static str,
    pub placement_reset: &'static str,
    pub when_ready: &'static str,
    pub step_in: &'static str,
    pub step_late: &'static str,
    pub hold: &'static str,
}

pub(super) static ENGLISH: Overlay = Overlay {
    name: "DPS over the game",
    tab: "Overlay and streaming",
    detail: "With the damage and the team. The game must be windowed or borderless.",
    #[cfg(target_os = "linux")]
    restart: "On this desktop, it shows once Aaru has been closed and opened again, before Genshin.",
    training: "Next action in the overlay",
    training_detail: "During a training, with the rotation's team.",
    log: "Last actions in the overlay",
    log_detail: "Written as on KeqingMains: E, hE when held, Q, N3C…",
    buffs: "Active buffs over the game",
    buffs_detail: "On your character. The ring empties until the buff ends, when its duration is known.",
    buff_amounts: "Buff amounts",
    buff_amounts_detail: "Under each one, updated live: watch Furina's bonus grow.",
    buff_ring: "Color of the ring",
    buff_ring_detail: "The element of the character who gives the buff, or from green to red as it ends.",
    buff_rings: ["Element", "Time left"],
    chests: "Nearby chests and routes over the game",
    chests_detail: "Chests, oculi and challenges left around you, with the filters of the Map page, and the guide of the farming route you follow.",
    chests_here: "Show in game",
    chests_shape: "Display",
    chests_shape_detail: "The circle is around the center of the screen. Its top is where your character faces, not the camera.",
    shapes: ["Radar", "Circle", "Both"],
    chests_range: "Distance",
    chests_range_detail: "It goes away when nothing is left within this distance.",
    chests_in_fights: "Keep during fights",
    pity: "Pity over the wish screen",
    pity_detail: "For each banner, with Radiance, from the history of the Wishes page. After a wish, it waits up to a minute, so as not to spoil what you get.",
    pity_character: "Character",
    pity_weapon: "Weapon",
    pity_standard: "Standard",
    pity_chronicled: "Chronicled",
    map: "Map behind the radar",
    map_detail: "HoYoverse's map, darkened, under the nearby chests and the farming routes.",
    placement: "Position on the screen",
    placement_detail: "Drag an element: it snaps to the edges, the center and the other ones. Hold Shift to place it freely.",
    placement_reset: "Reset",
    when_ready: "When you're ready",
    step_in: "In",
    step_late: "Late by",
    hold: "hold",
};

pub(super) static FRENCH: Overlay = Overlay {
    name: "DPS sur le jeu",
    tab: "Overlay et streaming",
    detail: "Avec les dégâts et l'équipe. Le jeu doit être en fenêtré, avec ou sans bordure.",
    #[cfg(target_os = "linux")]
    restart: "Sur ce bureau, il s'affiche une fois Aaru fermé puis rouvert, avant Genshin.",
    training: "Prochaine action dans l'overlay",
    training_detail: "Pendant un entraînement, avec l'équipe de la rotation.",
    log: "Dernières actions dans l'overlay",
    log_detail: "Avec la notation de KeqingMains : E, hE si maintenu, Q, N3C…",
    buffs: "Buffs actifs sur le jeu",
    buffs_detail: "Sur ton perso. L'anneau se vide jusqu'à la fin du buff, si sa durée est connue.",
    buff_amounts: "Valeur des buffs",
    buff_amounts_detail: "Sous chacun, mise à jour en direct : regarde monter le bonus de Furina.",
    buff_ring: "Couleur de l'anneau",
    buff_ring_detail: "L'élément du perso qui donne le buff, ou du vert au rouge à mesure qu'il se termine.",
    buff_rings: ["Élément", "Temps restant"],
    chests: "Coffres proches et routes sur le jeu",
    chests_detail: "Coffres, oculus et défis qu'il te reste autour de toi, avec les filtres de la page Carte, et le guide de la route de farm que tu suis.",
    chests_here: "Afficher en jeu",
    chests_shape: "Affichage",
    chests_shape_detail: "Le cercle entoure le centre de l'écran. Son haut suit la direction de ton perso, pas celle de la caméra.",
    shapes: ["Radar", "Cercle", "Les deux"],
    chests_range: "Distance",
    chests_range_detail: "L'affichage disparaît quand il ne reste rien dans ce rayon.",
    chests_in_fights: "Garder pendant les combats",
    pity: "Pity sur l'écran des vœux",
    pity_detail: "Pour chaque bannière, avec la brillance, d'après l'historique de la page Vœux. Après un vœu, elle attend jusqu'à une minute, pour ne pas te spoiler.",
    pity_character: "Personnage",
    pity_weapon: "Arme",
    pity_standard: "Permanent",
    pity_chronicled: "Nostalgie",
    map: "Carte derrière le radar",
    map_detail: "La carte d'HoYoverse, assombrie, sous les coffres proches et les routes de farm.",
    placement: "Position à l'écran",
    placement_detail: "Fais glisser un élément : il s'aimante aux bords, au centre et aux autres éléments. Maintiens Maj pour le placer librement.",
    placement_reset: "Réinitialiser",
    when_ready: "Quand tu veux",
    step_in: "Dans",
    step_late: "Retard",
    hold: "maintenu",
};

impl Overlay {
    pub fn shape(&self, shape: Shape) -> &'static str {
        let place = Shape::ALL.iter().position(|s| *s == shape);
        place.map_or("", |place| self.shapes[place])
    }
}

impl Text {
    /// Why the radar can be empty beside a chest of the map. `range`: in metres.
    pub fn chests_here_detail(&self, range: u32) -> String {
        match self.lang {
            Lang::English => format!("Chests ({range}\u{a0}m) and routes"),
            Lang::French => format!("Coffres ({range}\u{a0}m) et routes"),
        }
    }
}
