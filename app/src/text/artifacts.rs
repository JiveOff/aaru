//! Artifacts.

pub struct Artifacts {
    pub all_artifacts: &'static str,
    pub search_sets: &'static str,
    pub equipped: &'static str,
    pub unequipped: &'static str,
    pub best_crit_value: &'static str,
    pub crit_value: &'static str,
    pub over_30: &'static str,
    pub filter: &'static str,
    pub main_stat: &'static str,
    pub sort_by: &'static str,
    pub empty: &'static str,
}

pub(super) static ENGLISH: Artifacts = Artifacts {
    all_artifacts: "All artifacts",
    search_sets: "Search sets",
    equipped: "Equipped",
    unequipped: "Unequipped",
    best_crit_value: "Best crit value",
    crit_value: "Crit value",
    over_30: "Crit value over 30",
    filter: "Show",
    main_stat: "Main stat",
    sort_by: "Sort by",
    empty: "No artifacts yet",
};

pub(super) static FRENCH: Artifacts = Artifacts {
    all_artifacts: "Tous les artéfacts",
    search_sets: "Chercher un ensemble",
    equipped: "Équipés",
    unequipped: "Non équipés",
    best_crit_value: "Meilleure valeur crit",
    crit_value: "Valeur crit",
    over_30: "Valeur crit > 30",
    filter: "Afficher",
    main_stat: "Stat princ.",
    sort_by: "Trier par",
    empty: "Aucun artéfact pour l'instant",
};
