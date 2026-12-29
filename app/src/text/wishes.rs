//! Wishes.

use aaru_core::wishes::Banner;

use super::Text;

pub struct Wishes {
    pub all_wishes: &'static str,
    pub empty: &'static str,
    pub how: &'static str,
    pub search_wishes: &'static str,
    pub banner_character: &'static str,
    pub banner_weapon: &'static str,
    pub banner_chronicled: &'static str,
    pub banner_standard: &'static str,
    pub banner_beginner: &'static str,
    pub read_wishes: &'static str,
    /// The menu of the next three.
    pub transfer: &'static str,
    pub copy_link: &'static str,
    pub import: &'static str,
    pub export: &'static str,
    pub reading_wishes: &'static str,
    pub no_new_wish: &'static str,
    pub added: &'static str,
    pub exported: &'static str,
    pub left_out: &'static str,
    pub wish_not_ready: &'static str,
    pub no_game: &'static str,
    pub no_link: &'static str,
    pub expired: &'static str,
    pub offline: &'static str,
    pub too_fast: &'static str,
    pub refused: &'static str,
    pub none: &'static str,
    pub unreadable: &'static str,
    pub not_saved: &'static str,
    pub since_five: &'static str,
    pub since_four: &'static str,
    pub odds_won: &'static str,
    pub luck_won: &'static str,
    pub luck_lost: &'static str,
    pub luck_guaranteed: &'static str,
    pub average_pity: &'static str,
    pub total: &'static str,
    pub unknown_item: &'static str,
}

pub(super) static ENGLISH: Wishes = Wishes {
    all_wishes: "All wishes",
    empty: "No wishes yet",
    how: "Open the wish history in game, then click Update. New wishes then appear as you make them. The game only keeps recent wishes: import a file for the older ones.",
    search_wishes: "Search wishes",
    banner_character: "Character event",
    banner_weapon: "Weapon event",
    banner_chronicled: "Chronicled",
    banner_standard: "Standard",
    banner_beginner: "Beginners'",
    read_wishes: "Update",
    transfer: "Import and export",
    copy_link: "Copy link",
    import: "Import",
    export: "Export",
    reading_wishes: "Reading your wishes…",
    no_new_wish: "No new wishes.",
    added: "New wishes:",
    exported: "File saved.",
    left_out: "Left out, unknown item or wish to update first:",
    wish_not_ready: "Not exportable yet",
    no_game: if cfg!(target_os = "linux") {
        "Genshin Impact was not found. Start the game, then try again."
    } else {
        "Genshin Impact was not found on this computer."
    },
    no_link: "Open the wish history in game, then try again.",
    expired: "The link has expired. Open the wish history in game again, then try again.",
    offline: "The game's servers cannot be reached.",
    too_fast: "The game's servers ask to slow down. Try again in a few minutes.",
    refused: "The game's servers gave an unexpected answer.",
    none: "The game has no recent wishes for this account.",
    unreadable: "This file is not a readable wish history. UIGF (StarDB) and paimon.moe JSON files are supported.",
    not_saved: "The file could not be written.",
    since_five: "Since last 5★",
    since_four: "Since last 4★",
    odds_won: "won",
    luck_won: "Won",
    luck_lost: "Lost",
    luck_guaranteed: "Guaranteed",
    average_pity: "Average per 5★",
    total: "Total",
    unknown_item: "Unknown item",
};

pub(super) static FRENCH: Wishes = Wishes {
    all_wishes: "Tous les vœux",
    empty: "Aucun vœu pour l'instant",
    how: "Ouvre l'historique des vœux en jeu, puis clique sur Actualiser. Les nouveaux vœux s'ajoutent ensuite tout seuls. Le jeu ne garde que les vœux récents : importe un fichier pour les plus anciens.",
    search_wishes: "Chercher un vœu",
    banner_character: "Événement personnage",
    banner_weapon: "Événement arme",
    banner_chronicled: "Nostalgie",
    banner_standard: "Permanents",
    banner_beginner: "Débutants",
    read_wishes: "Actualiser",
    transfer: "Importer et exporter",
    copy_link: "Copier le lien",
    import: "Importer",
    export: "Exporter",
    reading_wishes: "Lecture de tes vœux…",
    no_new_wish: "Aucun nouveau vœu.",
    added: "Nouveaux vœux :",
    exported: "Fichier enregistré.",
    left_out: "Laissés de côté, objet inconnu ou vœu à actualiser d'abord :",
    wish_not_ready: "Pas encore exportable",
    no_game: if cfg!(target_os = "linux") {
        "Genshin Impact est introuvable. Lance le jeu, puis réessaie."
    } else {
        "Genshin Impact est introuvable sur ce PC."
    },
    no_link: "Ouvre l'historique des vœux en jeu, puis réessaie.",
    expired: "Le lien a expiré. Rouvre l'historique des vœux en jeu, puis réessaie.",
    offline: "Les serveurs du jeu sont injoignables.",
    too_fast: "Les serveurs du jeu demandent de ralentir. Réessaie dans quelques minutes.",
    refused: "Réponse inattendue des serveurs du jeu.",
    none: "Le jeu n'a aucun vœu récent pour ce compte.",
    unreadable: "Ce fichier n'est pas un historique de vœux lisible. Formats acceptés : UIGF (StarDB) et JSON de paimon.moe.",
    not_saved: "Impossible d'écrire le fichier.",
    since_five: "Depuis le dernier 5★",
    since_four: "Depuis le dernier 4★",
    odds_won: "gagnés",
    luck_won: "Gagné",
    luck_lost: "Perdu",
    luck_guaranteed: "Garanti",
    average_pity: "Moyenne par 5★",
    total: "Total",
    unknown_item: "Objet inconnu",
};

impl Text {
    pub fn banner(&self, banner: Banner) -> &'static str {
        match banner {
            Banner::Character => self.wishes.banner_character,
            Banner::Weapon => self.wishes.banner_weapon,
            Banner::Chronicled => self.wishes.banner_chronicled,
            Banner::Standard => self.wishes.banner_standard,
            Banner::Beginner => self.wishes.banner_beginner,
        }
    }
}
