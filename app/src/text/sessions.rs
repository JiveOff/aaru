//! The times the game was played, in the settings.

pub struct Sessions {
    pub title: &'static str,
    pub keep: &'static str,
    pub keep_detail: &'static str,
    pub none: &'static str,
    /// The last 7 days, the last 30, and all.
    pub periods: [&'static str; 3],
    pub live: &'static str,
    pub more: &'static str,
    pub erase: &'static str,
    pub erase_detail: &'static str,
}

pub(super) static ENGLISH: Sessions = Sessions {
    title: "Play sessions",
    keep: "Keep my play sessions",
    keep_detail: "From logging in to going back to the title screen or closing the game. One list for each account, on this computer only.",
    none: "No session yet. The next one is counted if Aaru is open before you log in.",
    periods: ["Last 7 days", "Last 30 days", "In total"],
    live: "now",
    more: "Show older ones",
    erase: "Erase these sessions",
    erase_detail: "Those of this account only. Fights stay.",
};

pub(super) static FRENCH: Sessions = Sessions {
    title: "Sessions de jeu",
    keep: "Garder mes sessions de jeu",
    keep_detail: "De la connexion au retour à l'écran titre ou à la fermeture du jeu. Une liste par compte, sur cet ordinateur seulement.",
    none: "Aucune session pour l'instant. La prochaine sera comptée si Aaru est ouvert avant ta connexion.",
    periods: ["7 derniers jours", "30 derniers jours", "Au total"],
    live: "en cours",
    more: "Voir les plus anciennes",
    erase: "Effacer ces sessions",
    erase_detail: "Celles de ce compte seulement. Les combats restent.",
};
