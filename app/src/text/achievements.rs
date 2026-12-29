//! Achievements.

pub struct Achievements {
    pub all_achievements: &'static str,
    pub search_achievements: &'static str,
    pub todo: &'static str,
    pub done: &'static str,
    pub primogems_left: &'static str,
    pub primogems_earned: &'static str,
    pub copy_stardb: &'static str,
    pub copy_uiaf: &'static str,
    pub rewards_unknown: &'static str,
    pub empty: &'static str,
}

pub(super) static ENGLISH: Achievements = Achievements {
    all_achievements: "All achievements",
    search_achievements: "Search achievements",
    todo: "To do",
    done: "Done",
    primogems_left: "Primogems left",
    primogems_earned: "Primogems earned",
    copy_stardb: "Copy for StarDB",
    copy_uiaf: "Copy as UIAF",
    rewards_unknown: "Claimed rewards are not known, so they are missing from the UIAF copy: go to Teyvat in game.",
    empty: "No achievements yet",
};

pub(super) static FRENCH: Achievements = Achievements {
    all_achievements: "Tous les succès",
    search_achievements: "Chercher un succès",
    todo: "À faire",
    done: "Finis",
    primogems_left: "Primo-gemmes restantes",
    primogems_earned: "Primo-gemmes gagnées",
    copy_stardb: "Copier pour StarDB",
    copy_uiaf: "Copier en UIAF",
    rewards_unknown: "Récompenses récupérées inconnues, donc absentes de la copie UIAF : passe en Teyvat dans le jeu.",
    empty: "Aucun succès pour l'instant",
};
