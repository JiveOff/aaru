//! The overview.

pub struct Overview {
    pub session: &'static str,
    pub last_fight: &'static str,
    pub earlier_fights: &'static str,
    pub open: &'static str,
    pub last_seconds: &'static str,
    pub almost_there: &'static str,
    pub fights_today: &'static str,
    pub best_hit_today: &'static str,
    pub best_here: &'static str,
    pub tries: &'static str,
    pub no_try: &'static str,
    pub unknown_place: &'static str,
}

pub(super) static ENGLISH: Overview = Overview {
    session: "Session",
    last_fight: "Last fight",
    earlier_fights: "Earlier fights",
    open: "Open",
    last_seconds: "last 5 s",
    almost_there: "Almost there",
    fights_today: "Fights today",
    best_hit_today: "Best hit today",
    best_here: "Your best here",
    tries: "tries",
    no_try: "Not fought yet",
    unknown_place: "Unknown location",
};

pub(super) static FRENCH: Overview = Overview {
    session: "Session",
    last_fight: "Dernier combat",
    earlier_fights: "Combats précédents",
    open: "Ouvrir",
    last_seconds: "5 dernières s",
    almost_there: "Presque finis",
    fights_today: "Combats du jour",
    best_hit_today: "Meilleur coup du jour",
    best_here: "Ton record ici",
    tries: "essais",
    no_try: "Pas encore affronté",
    unknown_place: "Position inconnue",
};
