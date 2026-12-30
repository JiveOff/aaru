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
    pub open: &'static str,
    /// The badge of one.
    pub is_open: &'static str,
    pub waiting: &'static str,
    pub is_todo: &'static str,
    pub is_done: &'static str,
    pub first: &'static str,
    /// Before a character and a level.
    pub needs: &'static str,
    /// Of a point whose quests are all finished.
    pub point_done: &'static str,
    /// Of a place that the official map does not have.
    pub approximate: &'static str,
    pub on_map: &'static str,
    /// The button of an achievement.
    pub of_achievement: &'static str,
    /// In the list of the map.
    pub on_the_map: &'static str,
    pub closed: &'static str,
    /// Under the totals.
    pub primogems: &'static str,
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
    open: "Open",
    is_open: "Open",
    waiting: "Waiting",
    is_todo: "To do",
    is_done: "Finished",
    first: "First:",
    needs: "Needs",
    point_done: "You have finished every quest of this point.",
    approximate: "Start given by the game's data: the official map does not show it.",
    on_map: "Show on the map",
    of_achievement: "Show its quest",
    on_the_map: "Quests",
    closed: "Not open yet",
    primogems: "Primogems given at the end of each quest, without chests, achievements or time-limited bonuses.",
    empty: "No quests yet",
    empty_detail: "They come the next time you log in to the game.",
};

pub(super) static FRENCH: Quests = Quests {
    title: "Quêtes",
    world: "Quêtes du monde",
    archon: "Quêtes d'Archons",
    story: "Quêtes d'histoire",
    elsewhere: "Ailleurs",
    search: "Chercher une quête",
    all: "Toutes",
    todo: "À faire",
    done: "Terminées",
    open: "Ouvertes",
    is_open: "Ouverte",
    waiting: "En attente",
    is_todo: "À faire",
    is_done: "Terminée",
    first: "D'abord :",
    needs: "Il faut",
    point_done: "Tu as terminé toutes les quêtes de ce point.",
    approximate: "Départ d'après les données du jeu : la carte officielle ne le montre pas.",
    on_map: "Voir sur la carte",
    of_achievement: "Voir sa quête",
    on_the_map: "Quêtes",
    closed: "Pas encore ouvertes",
    primogems: "Primo-gemmes données à la fin de chaque quête, sans les coffres, les succès ni les bonus à durée limitée.",
    empty: "Aucune quête pour l'instant",
    empty_detail: "Elles arrivent à ta prochaine connexion au jeu.",
};
