//! First launch.

use crate::overlay::nearby::Shape;

pub struct Onboarding {
    pub hello: &'static str,
    pub hello_detail: &'static str,
    pub enter: &'static str,
    pub ask_discord: &'static str,
    pub ask_discord_detail: &'static str,
    pub discord_yes: &'static str,
    /// The scenes of the overlay, above their question.
    pub exploring: &'static str,
    pub fighting: &'static str,
    pub wishing: &'static str,
    pub windowed: &'static str,
    pub ask_overlay: &'static str,
    pub ask_overlay_detail: &'static str,
    /// One of them, in their order, then two, then all.
    overlay_yes: [&'static str; 5],
    pub actions: &'static str,
    pub damage: &'static str,
    pub buffs: &'static str,
    pub overlay_example: &'static str,
    /// When only the buffs are new.
    pub add_buffs: &'static str,
    pub add_buffs_detail: &'static str,
    pub add_buffs_yes: &'static str,
    pub ask_pity: &'static str,
    pub ask_pity_detail: &'static str,
    /// The pity, Radiance, both.
    pity_yes: [&'static str; 3],
    pub pity: &'static str,
    pub pity_example: &'static str,
    pub ask_chests: &'static str,
    pub ask_chests_detail: &'static str,
    /// In the order of `Shape::ALL`.
    chests_yes: [&'static str; 3],
    /// Under their pictures, so that nobody looks for these chests there.
    pub chests_example: &'static str,
    pub ask_tools: &'static str,
    pub ask_tools_detail: &'static str,
    pub tools_yes: &'static str,
    /// What the made-up site shows.
    pub tools_site: &'static str,
    pub tools_team: &'static str,
    pub tools_team_detail: &'static str,
    pub tools_connect: &'static str,
    pub tools_open: &'static str,
    pub tools_compare: &'static str,
    pub tools_can_read: &'static str,
    pub tools_reads: &'static str,
    pub tools_connected: &'static str,
    pub tools_last_fight: &'static str,
    pub tools_example: &'static str,
    pub ask_startup: &'static str,
    pub ask_startup_detail: &'static str,
    pub startup_yes: &'static str,
    /// Above a question that an update brought.
    pub new: &'static str,
    /// Beside a part of a question, when the rest is not new.
    pub new_here: &'static str,
    pub as_before: &'static str,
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
    exploring: "While exploring",
    fighting: "In a fight",
    wishing: "On the wish screen",
    windowed: "The game must be windowed or borderless.",
    ask_overlay: "Show your fights over the game?",
    ask_overlay_detail: "Your team's DPS, the buffs active on your character and the last actions played. Your clicks go through them.",
    overlay_yes: [
        "Yes, show my actions",
        "Yes, show my DPS",
        "Yes, show my buffs",
        "Yes, show both",
        "Yes, show them all",
    ],
    actions: "Last actions",
    damage: "Damage",
    buffs: "Buffs",
    overlay_example: "Example: a real fight, played again.",
    add_buffs: "Show your buffs over the game?",
    add_buffs_detail: "The buffs active on your character, with a ring that empties until they end. The rest is as you left it.",
    add_buffs_yes: "Yes, add the buffs",
    ask_pity: "Show your pity while you wish?",
    ask_pity_detail: "How far you are on each banner, and the 50/50s lost in a row for Radiance. To be accurate, open the wish history in game now and then: Aaru does not see the wishes made without it.",
    pity_yes: ["Yes, show my pity", "Yes, show Radiance", "Yes, show both"],
    pity: "Pity",
    pity_example: "Example: these numbers are made up.",
    ask_chests: "Show nearby chests over the game?",
    ask_chests_detail: "Chests, oculi and challenges you have left around you, hidden during fights. When you follow a farming route, its guide takes their place. The directions follow your character, not the camera.",
    chests_yes: [
        "Yes, with the radar",
        "Yes, with the circle",
        "Yes, with both",
    ],
    chests_example: "Example: these chests are made up.",
    ask_tools: "Open Aaru to your\nsites and tools?",
    ask_tools_detail: "An overlay, a calculator or a tracking site can ask to read your account and your fights. You see who asks, and you accept or not. None of them gets anything before that.",
    tools_yes: "Yes, they can ask",
    tools_site: "my-team.example",
    tools_team: "My team",
    tools_team_detail: "Everyone's DPS, from your last fight.",
    tools_connect: "Connect Aaru",
    tools_open: "Open Aaru",
    tools_compare: "Check that the code is the same.",
    tools_can_read: "Can read",
    tools_reads: "Account, fights",
    tools_connected: "Connected to Aaru",
    tools_last_fight: "Last fight, 1 min 32",
    tools_example: "Example: this site and these numbers are made up.",
    ask_startup: "Open Aaru with your computer?",
    ask_startup_detail: "Aaru has to be open before the game to read it. It waits for Genshin in the notification area, without showing its window.",
    startup_yes: "Yes, open it for me",
    new: "New in Aaru",
    new_here: "New",
    as_before: "Keep it as it was",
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
    exploring: "En exploration",
    fighting: "En combat",
    wishing: "Sur l'écran des vœux",
    windowed: "Le jeu doit être en fenêtré, avec ou sans bordure.",
    ask_overlay: "Afficher tes combats sur le jeu ?",
    ask_overlay_detail: "Le DPS de l'équipe, les buffs actifs sur ton perso et les dernières actions jouées. Tes clics passent au travers.",
    overlay_yes: [
        "Oui, affiche mes actions",
        "Oui, affiche mon DPS",
        "Oui, affiche mes buffs",
        "Oui, affiche les deux",
        "Oui, affiche tout",
    ],
    actions: "Dernières actions",
    damage: "Dégâts",
    buffs: "Buffs",
    overlay_example: "Exemple : un vrai combat, rejoué.",
    add_buffs: "Afficher tes buffs sur le jeu ?",
    add_buffs_detail: "Les buffs actifs sur ton perso, avec un anneau qui se vide jusqu'à leur fin. Le reste est comme tu l'as laissé.",
    add_buffs_yes: "Oui, ajoute les buffs",
    ask_pity: "Afficher ta pity pendant tes vœux ?",
    ask_pity_detail: "Où tu en es sur chaque bannière, et tes 50/50 perdus de suite pour la brillance. Pour des chiffres justes, ouvre l'historique des vœux en jeu de temps en temps : Aaru ne voit pas les vœux faits sans lui.",
    pity_yes: [
        "Oui, affiche ma pity",
        "Oui, affiche la brillance",
        "Oui, affiche les deux",
    ],
    pity: "Pity",
    pity_example: "Exemple : ces chiffres sont fictifs.",
    ask_chests: "Afficher les coffres proches sur le jeu ?",
    ask_chests_detail: "Les coffres, oculus et défis qu'il te reste autour de toi, cachés pendant les combats. Quand tu suis une route de farm, son guide prend leur place. Les directions suivent ton perso, pas la caméra.",
    chests_yes: [
        "Oui, avec le radar",
        "Oui, avec le cercle",
        "Oui, avec les deux",
    ],
    chests_example: "Exemple : ces coffres sont fictifs.",
    ask_tools: "Ouvrir Aaru à tes\nsites et outils ?",
    ask_tools_detail: "Un overlay, un calculateur ou un site de suivi peut demander à lire ton compte et tes combats. Tu vois qui demande, et tu acceptes ou non. Aucun n'obtient rien avant ton accord.",
    tools_yes: "Oui, ils peuvent demander",
    tools_site: "mon-equipe.example",
    tools_team: "Mon équipe",
    tools_team_detail: "Le DPS de chaque perso, d'après ton dernier combat.",
    tools_connect: "Connecter Aaru",
    tools_open: "Ouvre Aaru",
    tools_compare: "Vérifie que le code est le même.",
    tools_can_read: "Il pourra lire",
    tools_reads: "Compte, combats",
    tools_connected: "Connecté à Aaru",
    tools_last_fight: "Dernier combat, 1 min 32",
    tools_example: "Exemple : ce site et ces chiffres sont fictifs.",
    ask_startup: "Lancer Aaru avec ton ordinateur ?",
    ask_startup_detail: "Aaru doit être ouvert avant le jeu pour pouvoir le lire. Il attend Genshin dans la zone de notification, sans afficher sa fenêtre.",
    startup_yes: "Oui, lance-le tout seul",
    new: "Nouveau dans Aaru",
    new_here: "Nouveau",
    as_before: "Garder comme avant",
    not_now: "Pas maintenant",
    change_later: "Tu pourras changer d'avis dans les réglages.",
    discord_playing: "Joue à",
    traveler: "Voyageur",
};

impl Onboarding {
    pub fn overlay_yes(&self, chosen: [bool; 3]) -> &'static str {
        let place = match chosen.iter().filter(|ticked| **ticked).count() {
            3 => 4,
            2 => 3,
            _ => chosen.iter().position(|ticked| *ticked).unwrap_or_default(),
        };
        self.overlay_yes[place]
    }

    pub fn pity_yes(&self, chosen: [bool; 2]) -> &'static str {
        let place = match chosen {
            [true, true] => 2,
            [false, true] => 1,
            _ => 0,
        };
        self.pity_yes[place]
    }

    pub fn chests_yes(&self, shape: Shape) -> &'static str {
        let place = Shape::ALL.iter().position(|s| *s == shape);
        place.map_or("", |place| self.chests_yes[place])
    }
}
