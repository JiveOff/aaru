//! Exploration.

pub struct Exploration {
    pub empty: &'static str,
    pub areas_done: &'static str,
    pub beyond: &'static str,
    pub beyond_setting: &'static str,
    pub beyond_detail: &'static str,
    pub areas_at_max: &'static str,
    pub max_known: &'static str,
    /// Before a figure on the map, in the words of the game.
    pub progress: &'static str,
}

pub(super) static ENGLISH: Exploration = Exploration {
    empty: "No exploration data yet",
    areas_done: "areas completed",
    beyond: "Above 100%",
    beyond_setting: "Exploration above 100%",
    beyond_detail: "The game keeps counting after 100%. The second figure is the highest \
                    known, from other players, when there is one.",
    areas_at_max: "areas at the highest known",
    max_known: "Not an official maximum: the highest seen on other players",
    progress: "Exploration Progress: ",
};

pub(super) static FRENCH: Exploration = Exploration {
    empty: "Pas encore d'exploration",
    areas_done: "zones terminées",
    beyond: "Au-delà de 100 %",
    beyond_setting: "Exploration au-delà de 100 %",
    beyond_detail: "Le jeu continue de compter après 100 %. Le second chiffre est le maximum \
                    connu, relevé chez d'autres joueurs, quand il y en a un.",
    areas_at_max: "zones au maximum connu",
    max_known: "Maximum non officiel : le plus haut vu chez d'autres joueurs",
    progress: "Exploration : ",
};
