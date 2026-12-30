//! Quests.

pub struct Quests {
    pub title: &'static str,
    pub world: &'static str,
    pub archon: &'static str,
    pub story: &'static str,
    /// The World Quests of no region.
    pub elsewhere: &'static str,
    pub search: &'static str,
    pub all: &'static str,
    pub todo: &'static str,
    pub done: &'static str,
    /// The badge of one.
    pub is_todo: &'static str,
    pub is_done: &'static str,
    /// Of a point whose quests are all finished.
    pub point_done: &'static str,
    /// Of a place that the official map does not have.
    pub approximate: &'static str,
    pub on_map: &'static str,
    /// The button of an achievement.
    pub of_achievement: &'static str,
    /// In the list of the map.
    pub on_the_map: &'static str,
    pub empty: &'static str,
    pub empty_detail: &'static str,
}

pub(super) static ENGLISH: Quests = Quests {
    title: "Quests",
    world: "World Quests",
    archon: "Archon Quests",
    story: "Story Quests",
    elsewhere: "Elsewhere",
    search: "Search quests",
    all: "All",
    todo: "To do",
    done: "Finished",
    is_todo: "To do",
    is_done: "Finished",
    point_done: "You have finished every quest of this point.",
    approximate: "Approximate place, from the game's data: the official map does not have this quest.",
    on_map: "Show on the map",
    of_achievement: "Show its quest",
    on_the_map: "Quests",
    empty: "No quests yet",
    empty_detail: "They come the next time you log in to the game.",
};

pub(super) static FRENCH: Quests = Quests {
    title: "Quêtes",
    world: "Quêtes du monde",
    archon: "Quêtes d'Archon",
    story: "Quêtes de légende",
    elsewhere: "Ailleurs",
    search: "Chercher une quête",
    all: "Toutes",
    todo: "À faire",
    done: "Terminées",
    is_todo: "À faire",
    is_done: "Terminée",
    point_done: "Tu as terminé toutes les quêtes de ce point.",
    approximate: "Position approximative, d'après les données du jeu : la carte officielle n'a pas cette quête.",
    on_map: "Voir sur la carte",
    of_achievement: "Voir sa quête",
    on_the_map: "Quêtes",
    empty: "Aucune quête pour l'instant",
    empty_detail: "Elles arrivent à ta prochaine connexion au jeu.",
};
