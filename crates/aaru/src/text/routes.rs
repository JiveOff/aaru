//! The texts of the farming routes, on the Map page and over the game.

use aaru_core::lang::Lang;
use aaru_core::map::notebook::Sort;
use aaru_core::map::routes::{ENDGAME, Kind};

use super::Text;

pub struct RouteText {
    pub map: &'static str,
    pub routes: &'static str,
    pub search: &'static str,
    pub by_material: &'static str,
    pub by_players: &'static str,
    pub search_players: &'static str,
    pub more_letters: &'static str,
    pub list_loading: &'static str,
    pub site_failed: &'static str,
    pub verified: &'static str,
    pub see_page: &'static str,
    viewed: &'static str,
    recent: &'static str,
    checked: &'static str,
    pub favorites: &'static str,
    pub every_route: &'static str,
    pub favorite: &'static str,
    pub unfavorite: &'static str,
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
    /// Above the last route left before its end.
    pub left_off: &'static str,
    pub resume: &'static str,
    pub see: &'static str,
    pub forget: &'static str,
    pub start_over: &'static str,
    pub start_over_detail: &'static str,
    pub loading: &'static str,
    pub failed: &'static str,
    pub no_images: &'static str,
    /// Aaru has never seen the account's teleport points.
    pub not_known: &'static str,
    pub locked: &'static str,
    pub no_start: &'static str,
    pub to_unlock: &'static str,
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
    by_material: "By material",
    by_players: "By players",
    search_players: "Search a route by its title",
    more_letters: "Three letters at least",
    list_loading: "Loading the routes…",
    site_failed: "Qiqi's Notebook did not answer. Try again in a few minutes.",
    verified: "Verified by Qiqi's Notebook",
    see_page: "See on Qiqi's Notebook",
    viewed: "Most viewed",
    recent: "Recent",
    checked: "Verified",
    favorites: "Favorites",
    every_route: "All routes",
    favorite: "Add to favorites",
    unfavorite: "Remove from favorites",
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
    left_off: "Pick up where you left off",
    resume: "Resume",
    see: "See",
    forget: "Forget the progress of this route",
    start_over: "Start over",
    start_over_detail: "Forgets the progress. What has not grown back stays left out.",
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
    by_material: "Par ressource",
    by_players: "De joueurs",
    search_players: "Chercher une route par son titre",
    more_letters: "Trois lettres au moins",
    list_loading: "Chargement des routes…",
    site_failed: "Qiqi's Notebook n'a pas répondu. Réessaie dans quelques minutes.",
    verified: "Vérifiée par Qiqi's Notebook",
    see_page: "Voir sur Qiqi's Notebook",
    viewed: "Plus vues",
    recent: "Récentes",
    checked: "Vérifiées",
    favorites: "Favoris",
    every_route: "Toutes les routes",
    favorite: "Ajouter aux favoris",
    unfavorite: "Retirer des favoris",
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
    left_off: "Reprendre où tu en étais",
    resume: "Reprendre",
    see: "Voir",
    forget: "Oublier la progression de cette route",
    start_over: "Recommencer",
    start_over_detail: "Efface la progression. Ce qui n'a pas repoussé reste laissé de côté.",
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
    pub fn sort(&self, sort: Sort) -> &'static str {
        match sort {
            Sort::Viewed => self.viewed,
            Sort::Recent => self.recent,
            Sort::Verified => self.checked,
        }
    }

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
    pub fn routes_found(&self, count: usize) -> String {
        let number = self.number(count as f64);
        match count {
            0 | 1 => format!("{number} route"),
            _ => format!("{number} routes"),
        }
    }

    /// In thousands when there are many: the row is narrow.
    pub fn views(&self, count: u64) -> String {
        let number = match count {
            0..10_000 => self.number(count as f64),
            _ => format!("{}\u{a0}k", self.number((count / 1000) as f64)),
        };
        match (self.lang, count) {
            (Lang::English, 1) => "1 view".into(),
            (Lang::English, _) => format!("{number} views"),
            (Lang::French, 0 | 1) => format!("{number} vue"),
            (Lang::French, _) => format!("{number} vues"),
        }
    }

    /// `day`: as in "2026-12-29", or empty.
    pub fn made_by(&self, author: &str, day: &str) -> String {
        let day = day.split('-').rev().collect::<Vec<_>>().join("/");
        let author = if author.is_empty() { "?" } else { author };
        match (self.lang, day.is_empty()) {
            (Lang::English, true) => format!("By {author}"),
            (Lang::English, false) => format!("By {author}, updated on {day}"),
            (Lang::French, true) => format!("Par {author}"),
            (Lang::French, false) => format!("Par {author}, modifiée le {day}"),
        }
    }

    pub fn steps_elsewhere(&self, count: usize) -> String {
        let steps = self.steps(count);
        match (self.lang, count) {
            (Lang::English, 1) => format!("{steps} in another world, not shown"),
            (Lang::English, _) => format!("{steps} in other worlds, not shown"),
            (Lang::French, 1) => format!("{steps} dans un autre monde, pas affichée"),
            (Lang::French, _) => format!("{steps} dans d'autres mondes, pas affichées"),
        }
    }

    pub fn route_rights(&self, author: &str) -> String {
        match self.lang {
            Lang::English => format!("Route: {author}, Qiqi's Notebook · Map © HoYoverse"),
            Lang::French => format!("Route : {author}, Qiqi's Notebook · Carte © HoYoverse"),
        }
    }

    /// Things of any kind: enemies are not gathered.
    pub fn things(&self, count: usize) -> String {
        let number = self.number(count as f64);
        match (self.lang, count) {
            (Lang::English, 1) => "1 to do".into(),
            (Lang::English, _) => format!("{number} to do"),
            (Lang::French, _) => format!("{number} à faire"),
        }
    }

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

    pub fn left_at(&self, step: usize, all: usize) -> String {
        match self.lang {
            Lang::English => format!("Left at step {step} of {all}"),
            Lang::French => format!("Arrêtée à l'étape {step} sur {all}"),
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
