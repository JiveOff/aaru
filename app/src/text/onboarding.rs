//! First launch.

use crate::overlay::nearby::Shape;

pub struct Onboarding {
    pub hello: &'static str,
    pub hello_detail: &'static str,
    pub enter: &'static str,
    pub ask_discord: &'static str,
    pub ask_discord_detail: &'static str,
    pub discord_yes: &'static str,
    pub ask_overlay: &'static str,
    pub ask_overlay_detail: &'static str,
    /// The DPS, the buffs, both.
    overlay_yes: [&'static str; 3],
    pub damage: &'static str,
    pub buffs: &'static str,
    /// Under their pictures.
    pub overlay_example: &'static str,
    pub ask_chests: &'static str,
    pub ask_chests_detail: &'static str,
    /// In the order of `Shape::ALL`.
    chests_yes: [&'static str; 3],
    /// Under their pictures, so that nobody looks for these chests there.
    pub chests_example: &'static str,
    pub ask_startup: &'static str,
    pub ask_startup_detail: &'static str,
    pub startup_yes: &'static str,
    /// Above a question that an update brought.
    pub new: &'static str,
    pub not_now: &'static str,
    pub change_later: &'static str,
    /// What Discord writes before the name of the game.
    pub discord_playing: &'static str,
    pub traveler: &'static str,
}

pub(super) static ENGLISH: Onboarding = Onboarding {
    hello: "Welcome to Aaru",
    hello_detail: "Aaru reads what Genshin Impact receives from the network. It changes nothing in the game.",
    enter: "Click to enter",
    ask_discord: "Show your game on Discord?",
    ask_discord_detail: "Your friends see your region, your area and the character you play. For that, Aaru only talks to the Discord app on this PC.",
    discord_yes: "Yes, show where I am",
    ask_overlay: "Show your damage and buffs over the game?",
    ask_overlay_detail: "Your team's DPS and the buffs on your character appear on top of Genshin during fights, and your clicks go through them. The game must be windowed or borderless.",
    overlay_yes: ["Yes, show my DPS", "Yes, show my buffs", "Yes, show both"],
    damage: "Damage",
    buffs: "Buffs",
    overlay_example: "Example: this damage and these buffs are made up.",
    ask_chests: "Show nearby chests over the game?",
    ask_chests_detail: "Chests, oculi and challenges you have left around you, hidden during fights. The directions follow your character, not the camera. The game must be windowed or borderless.",
    chests_yes: [
        "Yes, with the radar",
        "Yes, with the circle",
        "Yes, with both",
    ],
    chests_example: "Example: these chests are made up.",
    ask_startup: "Open Aaru with your computer?",
    ask_startup_detail: "Aaru has to be open before the game to read it. It waits for Genshin in the notification area, without showing its window.",
    startup_yes: "Yes, open it for me",
    new: "New in Aaru",
    not_now: "Not now",
    change_later: "You can change your mind in the settings.",
    discord_playing: "Playing",
    traveler: "Traveler",
};

pub(super) static FRENCH: Onboarding = Onboarding {
    hello: "Bienvenue dans Aaru",
    hello_detail: "Aaru lit ce que Genshin Impact reçoit du réseau. Il ne modifie rien dans le jeu.",
    enter: "Clique pour entrer",
    ask_discord: "Afficher ton jeu sur Discord ?",
    ask_discord_detail: "Tes amis voient ta région, ta zone et le personnage que tu joues. Pour ça, Aaru ne parle qu'à l'application Discord de ce PC.",
    discord_yes: "Oui, montre où je suis",
    ask_overlay: "Afficher tes dégâts et tes buffs sur le jeu ?",
    ask_overlay_detail: "Le DPS de l'équipe et les buffs de ton perso s'affichent par-dessus Genshin pendant les combats, et tes clics passent au travers. Le jeu doit être en fenêtré, avec ou sans bordure.",
    overlay_yes: [
        "Oui, affiche mon DPS",
        "Oui, affiche mes buffs",
        "Oui, affiche les deux",
    ],
    damage: "Dégâts",
    buffs: "Buffs",
    overlay_example: "Exemple : ces dégâts et ces buffs sont fictifs.",
    ask_chests: "Afficher les coffres proches sur le jeu ?",
    ask_chests_detail: "Les coffres, oculus et défis qu'il te reste autour de toi, cachés pendant les combats. Les directions suivent ton perso, pas la caméra. Le jeu doit être en fenêtré, avec ou sans bordure.",
    chests_yes: [
        "Oui, avec le radar",
        "Oui, avec le cercle",
        "Oui, avec les deux",
    ],
    chests_example: "Exemple : ces coffres sont fictifs.",
    ask_startup: "Lancer Aaru avec ton ordinateur ?",
    ask_startup_detail: "Aaru doit être ouvert avant le jeu pour pouvoir le lire. Il attend Genshin dans la zone de notification, sans afficher sa fenêtre.",
    startup_yes: "Oui, lance-le tout seul",
    new: "Nouveau dans Aaru",
    not_now: "Pas maintenant",
    change_later: "Tu pourras changer d'avis dans les réglages.",
    discord_playing: "Joue à",
    traveler: "Voyageur",
};

impl Onboarding {
    /// Whether the DPS and the buffs are ticked.
    pub fn overlay_yes(&self, [damage, buffs]: [bool; 2]) -> &'static str {
        let place = match (damage, buffs) {
            (true, true) => 2,
            (false, true) => 1,
            _ => 0,
        };
        self.overlay_yes[place]
    }

    pub fn chests_yes(&self, shape: Shape) -> &'static str {
        let place = Shape::ALL.iter().position(|s| *s == shape);
        place.map_or("", |place| self.chests_yes[place])
    }
}
