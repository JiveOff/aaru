//! The texts of the farming routes, on the Map page and over the game.

use aaru_core::lang::Lang;
use aaru_core::routes::{ENDGAME, Kind};

use super::Text;

pub struct RouteText {
    /// The two halves of the Map page.
    pub map: &'static str,
    pub routes: &'static str,
    pub search: &'static str,
    pub goals: &'static str,
    pub not_here: &'static str,
    pub under_way: &'static str,
    pub all: &'static str,
    pub official: &'static str,
    pub complete: &'static str,
    pub official_detail: &'static str,
    pub complete_detail: &'static str,
    pub no_official: &'static str,
    pub guide: &'static str,
    pub guide_detail: &'static str,
    pub guide_off: &'static str,
    pub stop: &'static str,
    pub stop_guide: &'static str,
    pub loading: &'static str,
    pub failed: &'static str,
    pub no_images: &'static str,
    /// Aaru has never seen the account's teleport points.
    pub not_known: &'static str,
    pub locked: &'static str,
    pub no_start: &'static str,
    /// All that is there waits for a teleport point.
    pub to_unlock: &'static str,
    /// The same, for the narrow list of the steps.
    pub start_locked: &'static str,
    pub growing: &'static str,
    pub too_far: &'static str,
    pub rights: &'static str,
    /// Over the game.
    pub teleport: &'static str,
    pub walk: &'static str,
    pub next: &'static str,
    pub last: &'static str,
    pub over: &'static str,
    statue: &'static str,
    waypoint: &'static str,
    domain: &'static str,
    special: &'static str,
    /// In the order of `ENDGAME`.
    endgame: [&'static str; 3],
}

pub static ENGLISH: RouteText = RouteText {
    map: "Map",
    routes: "Routes",
    search: "Search a material",
    goals: "For your goals",
    not_here: "Not on this map",
    under_way: "Under way",
    all: "All routes",
    official: "Official",
    complete: "Complete",
    official_detail: "The one HoYoverse recommends. It can leave out some points.",
    complete_detail: "Made by Aaru from every point of the map, the most worthwhile steps first.",
    no_official: "HoYoverse recommends no route for it: Aaru made this one, the most worthwhile steps first.",
    guide: "Guide me in game",
    guide_detail: "In the overlay",
    guide_off: "Turn on “Show in game” first",
    stop: "Stop",
    stop_guide: "Stop guiding me along this route",
    loading: "Preparing the route…",
    failed: "HoYoverse's site did not give what the routes need.",
    no_images: "The routes come from the points of HoYoverse's map. Turn on the images in the settings to see them.",
    not_known: "Log into the game while Aaru is open: it will know which teleport points you have, and leave out the others.",
    locked: "A closer teleport point is still locked",
    no_start: "No teleport point",
    to_unlock: "Teleport point to unlock",
    start_locked: "Point to unlock",
    growing: "Already gathered",
    too_far: "None of your teleport points is within 600 m, or there is water in between",
    rights: "Map and route © HoYoverse",
    teleport: "Teleport here",
    walk: "Go there",
    next: "Next one",
    last: "Last one of this step",
    over: "Route finished",
    statue: "Statue of The Seven",
    waypoint: "Teleport Waypoint",
    domain: "Domain",
    special: "Special teleport point",
    endgame: ["Spiral Abyss", "Imaginarium Theater", "Stygian Onslaught"],
};

pub static FRENCH: RouteText = RouteText {
    map: "Carte",
    routes: "Routes",
    search: "Chercher une ressource",
    goals: "Pour tes objectifs",
    not_here: "Pas sur cette carte",
    under_way: "En cours",
    all: "Toutes les routes",
    official: "Officielle",
    complete: "Complète",
    official_detail: "Celle que HoYoverse recommande. Il peut y manquer des points.",
    complete_detail: "Calculée par Aaru avec tous les points de la carte, les étapes les plus rentables d'abord.",
    no_official: "HoYoverse n'en recommande pas : celle-ci est calculée par Aaru, les étapes les plus rentables d'abord.",
    guide: "Guider en jeu",
    guide_detail: "Dans l'overlay",
    guide_off: "Active d'abord « Afficher en jeu »",
    stop: "Arrêter",
    stop_guide: "Arrêter de me guider sur cette route",
    loading: "Préparation de la route…",
    failed: "Le site d'HoYoverse n'a pas donné ce qu'il faut pour les routes.",
    no_images: "Les routes viennent des points de la carte d'HoYoverse. Active les images dans les paramètres pour les voir.",
    not_known: "Connecte-toi au jeu avec Aaru ouvert : il saura quels points de téléportation tu as, et évitera les autres.",
    locked: "Un point de téléportation plus proche n'est pas débloqué",
    no_start: "Aucun point de téléportation",
    to_unlock: "Point de téléportation à débloquer",
    start_locked: "Point à débloquer",
    growing: "Déjà cueilli",
    too_far: "Aucun de tes points de téléportation n'est à moins de 600 m, ou il faudrait traverser de l'eau",
    rights: "Carte et route © HoYoverse",
    teleport: "Téléporte-toi ici",
    walk: "Va à cet endroit",
    next: "Prochain arrêt",
    last: "Dernier de l'étape",
    over: "Route terminée",
    statue: "Statue des Sept",
    waypoint: "Point de téléportation",
    domain: "Domaine",
    special: "Point de téléportation spécial",
    endgame: [
        "Profondeurs spiralées",
        "Théâtre de l'imaginarium",
        "Carnage chtonien",
    ],
};

impl RouteText {
    /// The name of a domain that the official map leaves out.
    pub fn endgame(&self, number: u64) -> Option<&'static str> {
        let place = ENDGAME.iter().position(|known| *known == number)?;
        Some(self.endgame[place])
    }

    pub fn gate(&self, kind: Kind) -> &'static str {
        match kind {
            Kind::Statue => self.statue,
            Kind::Waypoint => self.waypoint,
            Kind::Domain => self.domain,
            Kind::Special(_) => self.special,
        }
    }
}

impl Text {
    pub fn missing_items(&self, count: u64) -> String {
        let count = self.number(count as f64);
        match self.lang {
            Lang::English => format!("{count} to find"),
            Lang::French => format!("il en manque {count}"),
        }
    }

    pub fn to_gather(&self, count: usize) -> String {
        let count = self.number(count as f64);
        match self.lang {
            Lang::English => format!("{count} to gather"),
            Lang::French => format!("{count} à prendre"),
        }
    }

    pub fn gathered(&self, done: usize, all: usize) -> String {
        let [done, all] = [done, all].map(|count| self.number(count as f64));
        match self.lang {
            Lang::English => format!("{done} gathered of {all}"),
            Lang::French => format!("{done} sur {all}"),
        }
    }

    /// Left out of the route all at once.
    pub fn already_gathered(&self, count: usize) -> String {
        match (self.lang, count) {
            (Lang::English, _) => format!("{count} already gathered"),
            (Lang::French, 1) => "1 déjà cueilli".into(),
            (Lang::French, _) => format!("{count} déjà cueillis"),
        }
    }

    pub fn steps(&self, count: usize) -> String {
        match (self.lang, count) {
            (Lang::English, 1) => "1 step".into(),
            (Lang::English, _) => format!("{count} steps"),
            (Lang::French, 0 | 1) => format!("{count} étape"),
            (Lang::French, _) => format!("{count} étapes"),
        }
    }

    pub fn step_of(&self, step: usize, all: usize) -> String {
        match self.lang {
            Lang::English => format!("Step {step} of {all}"),
            Lang::French => format!("Étape {step} sur {all}"),
        }
    }

    /// After the one looked for.
    pub fn more_here(&self, count: usize) -> String {
        match (self.lang, count) {
            (Lang::English, _) => format!("{count} more in this step"),
            (Lang::French, _) => format!("encore {count} dans cette étape"),
        }
    }
}
