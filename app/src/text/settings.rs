//! Settings, without those that have a file of their own.

use crate::overlay::AVAILABLE;

pub struct Settings {
    pub show_zone_detail: &'static str,
    pub show_zone_replay: &'static str,
    pub language: &'static str,
    pub language_detail: &'static str,
    pub not_saved: &'static str,
    pub unreleased: &'static str,
    pub unreleased_detail: &'static str,
    pub general: &'static str,
    pub images: &'static str,
    pub images_detail: &'static str,
    pub updates: &'static str,
    pub updates_detail: &'static str,
    pub announcements: &'static str,
    pub announcements_detail: &'static str,
    pub count_shields: &'static str,
    pub count_shields_detail: &'static str,
    pub wonderland_timer: &'static str,
    pub wonderland_timer_detail: &'static str,
    pub keep_fights: &'static str,
    pub keep_fights_detail: &'static str,
    pub license: &'static str,
    pub rights: &'static str,
    pub tools: &'static str,
    pub credits: &'static str,
    pub introduction: &'static str,
    pub introduction_detail: &'static str,
    pub introduction_again: &'static str,
    pub diagnostics: &'static str,
    pub diagnostics_detail: &'static str,
    pub animations: &'static str,
    pub animations_detail: &'static str,
}

pub(super) static ENGLISH: Settings = Settings {
    show_zone_detail: "Friends see it on your profile while you play.",
    show_zone_replay: "Turned off while viewing a recording.",
    language: "Language",
    language_detail: "Used in the app and on your Discord profile.",
    not_saved: "Settings could not be saved",
    unreleased: "Unreleased content",
    unreleased_detail: "Characters of the next version, asked to api.lunaris.moe, another fan site. Everything may change before release, and nothing is kept.",
    general: "General",
    images: "Game images and descriptions",
    images_detail: "Asked to gi.yatta.moe, a fan site, when they are shown. Images are kept, descriptions are not.",
    updates: "Look for updates",
    updates_detail: "Asks GitHub for the latest version, at launch then once a day, and for what is new after an update. Installed only when you click the orange dot at the bottom left.",
    announcements: "Show announcements",
    announcements_detail: "News about Aaru, for example when a new version of the game breaks something. Asked to GitHub at launch, then every hour.",
    count_shields: "Count shields in DPS",
    count_shields_detail: "What enemies' shields absorb is added to the damage and the DPS everywhere. A shield breaking stays apart.",
    wonderland_timer: "Follow the Miliastra's timer",
    wonderland_timer_detail: "In the Miliastra Wonderland's DPS tests that Aaru knows (24801105423 and 29090551272), the DPS uses the timer shown in the game. Everywhere else, it goes from the first to the last hit.",
    keep_fights: "Keep fight details",
    keep_fights_detail: "Older details are deleted when Aaru starts, except for pinned fights. The totals always stay.",
    license: "Aaru © 2026 Antoine (JiveOff) is free software under the GNU GPL, version 3 or later, with no warranty. Its source code and license: github.com/JiveOff/aaru",
    rights: "Aaru is a free fan project, not affiliated with HoYoverse. Genshin Impact, its images and its texts belong to HoYoverse. © All rights reserved by miHoYo. Other properties belong to their respective owners.",
    tools: "Tools",
    credits: "Acknowledgements",
    introduction: "Introduction",
    introduction_detail: if AVAILABLE {
        "The first screens and their two questions. Your data stays, your answers replace these two settings."
    } else {
        "The first screens and their question. Your data stays, your answer replaces this setting."
    },
    introduction_again: "Play again",
    diagnostics: "Diagnostic information",
    diagnostics_detail: "For a GitHub issue: versions, system, graphics card, and counts of what was read. Nothing about your account.",
    animations: "Animations",
    animations_detail: if AVAILABLE {
        "When opening Aaru, when changing pages and in the overlay."
    } else {
        "When opening Aaru and when changing pages."
    },
};

pub(super) static FRENCH: Settings = Settings {
    show_zone_detail: "Tes amis le voient sur ton profil pendant que tu joues.",
    show_zone_replay: "Désactivé pendant la relecture d'une capture.",
    language: "Langue",
    language_detail: "Pour l'application et ton profil Discord.",
    not_saved: "Réglages non enregistrés",
    unreleased: "Contenu non sorti",
    unreleased_detail: "Les persos de la prochaine version, demandés à api.lunaris.moe, un autre site de fans. Tout peut changer avant la sortie, et rien n'est gardé.",
    general: "Général",
    images: "Images et descriptions du jeu",
    images_detail: "Demandées à gi.yatta.moe, un site de fans, quand elles s'affichent. Les images sont gardées, pas les descriptions.",
    updates: "Chercher les mises à jour",
    updates_detail: "Demande à GitHub la dernière version, au lancement puis une fois par jour, et les nouveautés après une mise à jour. Installée seulement si tu cliques sur le point orange en bas à gauche.",
    announcements: "Afficher les annonces",
    announcements_detail: "Les nouvelles d'Aaru, par exemple quand une nouvelle version du jeu casse quelque chose. Demandées à GitHub au lancement, puis toutes les heures.",
    count_shields: "Compter les boucliers dans le DPS",
    count_shields_detail: "Ce que les boucliers des ennemis absorbent s'ajoute partout aux dégâts et au DPS. La rupture d'un bouclier reste à part.",
    wonderland_timer: "Suivre le chrono du Miliastra",
    wonderland_timer_detail: "Dans les tests de DPS du Paradisia milliastral qu'Aaru connaît (24801105423 et 29090551272), le DPS suit le chrono affiché par le jeu. Partout ailleurs, il va du premier au dernier coup.",
    keep_fights: "Garder le détail des combats",
    keep_fights_detail: "Au-delà, le détail est supprimé au démarrage d'Aaru, sauf celui des combats épinglés. Les totaux restent toujours.",
    license: "Aaru © 2026 Antoine (JiveOff) est un logiciel libre sous licence GNU GPL, version 3 ou ultérieure, sans aucune garantie. Son code source et sa licence : github.com/JiveOff/aaru",
    rights: "Aaru est un projet de fan gratuit, sans lien avec HoYoverse. Genshin Impact, ses images et ses textes appartiennent à HoYoverse. © All rights reserved by miHoYo. Other properties belong to their respective owners.",
    tools: "Outils",
    credits: "Remerciements",
    introduction: "Introduction",
    introduction_detail: if AVAILABLE {
        "Les premiers écrans et leurs deux questions. Tes données restent, tes réponses remplacent ces deux réglages."
    } else {
        "Les premiers écrans et leur question. Tes données restent, ta réponse remplace ce réglage."
    },
    introduction_again: "Revoir",
    diagnostics: "Informations de diagnostic",
    diagnostics_detail: "Pour une issue GitHub : versions, système, carte graphique et nombre de messages lus. Rien sur ton compte.",
    animations: "Animations",
    animations_detail: if AVAILABLE {
        "À l'ouverture, entre les pages et dans l'overlay."
    } else {
        "À l'ouverture et entre les pages."
    },
};
