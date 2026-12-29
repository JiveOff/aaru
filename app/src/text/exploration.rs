//! Exploration.

pub struct Exploration {
    pub empty: &'static str,
    pub areas_done: &'static str,
}

pub(super) static ENGLISH: Exploration = Exploration {
    empty: "No exploration data yet",
    areas_done: "areas completed",
};

pub(super) static FRENCH: Exploration = Exploration {
    empty: "Pas encore d'exploration",
    areas_done: "zones terminées",
};
