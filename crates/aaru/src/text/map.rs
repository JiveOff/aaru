//! The texts of the Map page.

use aaru_core::map::teyvat_map::Failure;
use aaru_core::map::ticks::Refusal;
use aaru_core::map::wanderer::Spot;
use aaru_core::map::world::{Progress, State, Task};
use aaru_core::map::{Kind, MAPS, Map};

/// The window that takes the points ticked on the official map.
#[derive(Clone, Copy)]
pub struct ImportText {
    pub open: &'static str,
    pub title: &'static str,
    pub sign_in: &'static str,
    pub site: &'static str,
    /// The keys between backquotes, as in `keys`.
    pub copy: &'static str,
    pub open_page: &'static str,
    pub paste: &'static str,
    pub keys: &'static str,
    pub privacy: &'static str,
    pub remove: &'static str,
    /// After the number of chests, oculi and other points.
    pub counted: [&'static str; 3],
    signed_out: &'static str,
    no_point: &'static str,
    unreadable: &'static str,
    pub make_token: &'static str,
    pub paste_token: &'static str,
    pub token_privacy: &'static str,
    pub kept_token_privacy: &'static str,
    pub no_token: &'static str,
    pub teyvat_page: &'static str,
    pub asking: &'static str,
    pub added: &'static str,
    /// In the order of `failure`.
    failures: [&'static str; 4],
    pub ticked: &'static str,
    /// Followed by a date.
    pub ticked_detail: &'static str,
}

/// The Unusual Hilichurl. The sentences end with the time.
pub struct WandererText {
    pub seen: &'static str,
    pub empty: &'static str,
    pub here: &'static str,
    pub elsewhere: &'static str,
    pub beaten: &'static str,
    pub passed: &'static str,
}

impl WandererText {
    pub fn badge(&self, spot: Spot) -> &'static str {
        match spot {
            Spot::Here(_) => self.seen,
            _ => self.empty,
        }
    }

    pub fn words(&self, spot: Spot) -> (&'static str, i64) {
        match spot {
            Spot::Here(at) => (self.here, at),
            Spot::Elsewhere(at) => (self.elsewhere, at),
            Spot::Beaten(at) => (self.beaten, at),
            Spot::Empty(at) => (self.passed, at),
        }
    }
}

pub struct MapText {
    pub import: ImportText,
    pub title: &'static str,
    pub nearest: &'static str,
    pub nearest_detail: &'static str,
    pub left_elsewhere: &'static str,
    pub show_seen: &'static str,
    /// Before the name of what is left alone on the map, then the button to show the rest again.
    pub only: &'static str,
    pub more_kinds: &'static str,
    pub show_all: &'static str,
    pub co_op: &'static str,
    pub none_left: &'static str,
    pub none_left_detail: &'static str,
    pub kinds: &'static str,
    pub states: &'static str,
    pub to_take: &'static str,
    pub opened: &'static str,
    pub likely_opened: &'static str,
    pub likely_opened_detail: &'static str,
    pub unseen: &'static str,
    pub unseen_detail: &'static str,
    pub mark: &'static str,
    pub unmark: &'static str,
    pub marked: &'static str,
    pub found: &'static str,
    pub is_locked: &'static str,
    pub locked: &'static str,
    pub beside: &'static str,
    pub challenge: &'static str,
    pub under_rocks: &'static str,
    pub under_brambles: &'static str,
    pub frozen: &'static str,
    pub oculi: &'static str,
    /// Before the other groups of the official map.
    pub official: &'static str,
    pub search: &'static str,
    pub nothing_found: &'static str,
    pub oculus_detail: &'static str,
    taken: &'static str,
    pub puzzles: &'static str,
    pub all_puzzles: &'static str,
    pub fewer_puzzles: &'static str,
    /// The eye of a category: it hides all of it, then brings back what was chosen.
    pub turn_category: &'static str,
    pub puzzle: &'static str,
    pub puzzle_detail: &'static str,
    pub unmet_detail: &'static str,
    a_challenge: &'static str,
    a_seelie: &'static str,
    reward: &'static str,
    at_the_court: &'static str,
    to_do: &'static str,
    running: &'static str,
    won: &'static str,
    /// Followed by the monsters.
    pub guarded: &'static str,
    pub seen_at: &'static str,
    pub opened_at: &'static str,
    pub north: &'static str,
    pub higher: &'static str,
    pub lower: &'static str,
    pub floors: &'static str,
    pub all_floors: &'static str,
    pub surface: &'static str,
    /// The floor shown is the one of the player, then the button to come back to it.
    pub follows: &'static str,
    pub follow_floor: &'static str,
    pub here: &'static str,
    pub not_playing: &'static str,
    pub elsewhere: &'static str,
    pub follow: &'static str,
    pub zoom_in: &'static str,
    pub zoom_out: &'static str,
    pub trails: &'static str,
    pub trail: &'static str,
    pub trail_off: &'static str,
    pub erase: &'static str,
    pub erase_now: &'static str,
    pub not_erased: &'static str,
    /// The session, then longer and longer.
    periods: [&'static str; 5],
    pub no_images: &'static str,
    pub failed: &'static str,
    pub rights: &'static str,
    /// What a player put on a point of the official map.
    pub picture: &'static str,
    pub picture_detail: &'static str,
    pub no_picture: &'static str,
    /// An enemy that is not back.
    pub beaten: &'static str,
    /// Then the time.
    pub back_at: &'static str,
    pub wanderer: WandererText,
    pub beta: &'static str,
    pub report: &'static str,
    /// In the order of `Kind::ALL`.
    chests: [&'static str; 7],
    /// In the order of `MAPS`.
    worlds: [&'static str; 7],
}

pub static ENGLISH: MapText = MapText {
    import: ImportText {
        open: "Import my points",
        title: "Import my points",
        sign_in: "1. Sign in to HoYoLAB on the official map, in your browser.",
        site: "HoYoverse's interactive map",
        copy: "2. Open the list of a map, copy the whole page (`Ctrl` `A`, then `Ctrl` `C`) and paste it here. Teyvat alone is fine.",
        open_page: "Open",
        paste: "Paste",
        keys: "`Ctrl` `V` works too",
        privacy: "Aaru sees neither your password nor your session: only the points you paste, kept on this computer. If the game shows a chest still closed, the game is right.",
        remove: "Remove these points",
        counted: ["chests", "oculi", "other points"],
        signed_out: "HoYoLAB says that you are not signed in. Sign in on the official map, then open the list again.",
        no_point: "This list is empty: nothing is ticked on this map.",
        unreadable: "This is not a whole list of points. Copy everything on the page. In Firefox, open its \"Raw Data\" tab first.",
        make_token: "1. In the settings of Teyvat.me, make an API token without any right to write.",
        paste_token: "2. Copy the token and paste it here. Your points are added to those that Aaru already has: only those marked by hand, the API of the site does not give the chests recorded by Teyvat.me Capture.",
        token_privacy: "This token can read your whole account on Teyvat.me: Aaru uses it once, then forgets it. If the game shows a chest still closed, the game is right.",
        kept_token_privacy: "This token can read your whole account on Teyvat.me. If the game shows a chest still closed, the game is right.",
        no_token: "This is not a token of Teyvat.me: it starts with gdt_pat_. Copy it whole.",
        teyvat_page: "Settings of Teyvat.me",
        asking: "Asking Teyvat.me for your points…",
        added: "Your points of Teyvat.me were added.",
        failures: [
            "Teyvat.me refuses this token. Make another one there, for all your accounts.",
            "This token does not reach the account on display. Its UID must be on Teyvat.me.",
            "Nothing is marked on your map of Teyvat.me.",
            "Teyvat.me did not answer as expected. Try again later.",
        ],
        ticked: "Ticked",
        ticked_detail: "Ticked by you on an online map, imported on",
    },
    title: "Map",
    nearest: "Detected by Aaru, to take",
    nearest_detail: "What Aaru saw in the game while you played, and that you have not taken yet. Not everything that the official map has.",
    left_elsewhere: "Aaru also detected things to take in other worlds",
    show_seen: "Show only these on the map",
    only: "Only:",
    more_kinds: "kinds",
    show_all: "Show everything again",
    co_op: "Nothing is marked in co-op. It starts again at your next loading screen alone.",
    none_left: "Nothing in sight",
    none_left_detail: "The chests, challenges and Seelies around you show up here while you play.",
    kinds: "Chests",
    states: "Show",
    to_take: "To take",
    opened: "Opened",
    likely_opened: "Probably opened",
    likely_opened_detail: "You went by, and the game did not send it.",
    unseen: "Chests not seen in game",
    unseen_detail: "On the official map, but the game has not shown it to Aaru yet. You may have opened it already.",
    mark: "Mark as found",
    unmark: "Undo",
    marked: "Marked as found by you.",
    found: "Found",
    is_locked: "Locked",
    locked: "Unknown mechanism. If enemies guard it, they show here when they come out.",
    beside: "Beside it on the official map:",
    challenge: "The reward of a challenge.",
    under_rocks: "Under a pile of rocks: break it.",
    under_brambles: "Covered in brambles: burn them.",
    frozen: "Frozen: melt the ice.",
    oculi: "Oculi",
    official: "Official map",
    search: "Search the official map",
    nothing_found: "Nothing by this name on this map",
    oculus_detail: "On the official map, but the game has not shown it to Aaru yet. You may have taken it already.",
    taken: "Taken",
    puzzles: "Puzzles",
    all_puzzles: "All kinds",
    fewer_puzzles: "Fewer kinds",
    turn_category: "Hide or show the whole category",
    puzzle: "Puzzle",
    puzzle_detail: "On the official map. The game does not tell Aaru whether you solved it.",
    unmet_detail: "On the official map, but the game has not shown it to Aaru yet. You may have done it already.",
    a_challenge: "Challenge",
    a_seelie: "Seelie",
    at_the_court: "Follow it to its court: its chest shows up there.",
    reward: "Its chest shows up once it is started or won.",
    to_do: "To do",
    running: "Running",
    won: "Won",
    guarded: "Guarded by:",
    seen_at: "seen",
    opened_at: "opened",
    north: "N",
    higher: "higher",
    lower: "lower",
    floors: "Floors",
    all_floors: "All floors",
    surface: "Surface",
    follows: "Follows me",
    follow_floor: "Follow me",
    here: "You are here",
    not_playing: "Launch the game to see where you are",
    elsewhere: "You are outside this map",
    follow: "Follow me",
    zoom_in: "Zoom in",
    zoom_out: "Zoom out",
    trails: "Where you went",
    trail: "My trail",
    trail_off: "Turned off in the settings: nothing new is recorded.",
    erase: "Erase",
    erase_now: "Erase everything",
    not_erased: "Could not be erased",
    periods: ["Session", "Today", "7 days", "30 days", "All"],
    no_images: "The map is drawn with images from HoYoverse's site. Turn on the images in the settings to see it.",
    failed: "HoYoverse's site did not give its lists.",
    rights: "Map © HoYoverse",
    picture: "Show the picture",
    picture_detail: "From the official map. It can give the solution away.",
    no_picture: "The official map did not send this picture. Try again later.",
    beaten: "Beaten",
    back_at: "Should be back around",
    wanderer: WandererText {
        seen: "Seen here",
        empty: "Not here",
        here: "Last seen here at",
        elsewhere: "It was seen somewhere else at",
        beaten: "You beat it here at",
        passed: "It was not here when you went by at",
    },
    beta: "Beta",
    report: "Report a problem",
    chests: [
        "Common Chest",
        "Exquisite Chest",
        "Precious Chest",
        "Luxurious Chest",
        "Remarkable Chest",
        "Mora Chest",
        "Other chest",
    ],
    worlds: [
        "Teyvat",
        "Enkanomiya",
        "The Chasm: Underground Mines",
        "Sea of Bygone Eras",
        "Ancient Sacred Mountain",
        "Frost Moon",
        "Temple of Space",
    ],
};

pub static FRENCH: MapText = MapText {
    import: ImportText {
        open: "Importer mes points",
        title: "Importer mes points",
        sign_in: "1. Connecte-toi à HoYoLAB sur la carte officielle, dans ton navigateur.",
        site: "Carte interactive d'HoYoverse",
        copy: "2. Ouvre la liste d'une carte, copie toute la page (`Ctrl` `A`, puis `Ctrl` `C`) et colle-la ici. Teyvat seul suffit pour commencer.",
        open_page: "Ouvrir",
        paste: "Coller",
        keys: "`Ctrl` `V` marche aussi",
        privacy: "Aaru ne voit ni ton mot de passe ni ta session : seulement les points que tu colles, gardés sur cet ordinateur. Si le jeu montre un coffre encore fermé, c'est lui qui a raison.",
        remove: "Retirer ces points",
        counted: ["coffres", "oculus", "autres points"],
        signed_out: "HoYoLAB dit que tu n'es pas connecté. Connecte-toi sur la carte officielle, puis rouvre la liste.",
        no_point: "Cette liste est vide : rien n'est coché sur cette carte.",
        unreadable: "Ce n'est pas une liste de points entière. Copie tout ce que la page affiche. Sur Firefox, ouvre d'abord son onglet « Données brutes ».",
        make_token: "1. Dans les réglages de Teyvat.me, crée un jeton d'API sans aucun droit d'écriture.",
        paste_token: "2. Copie le jeton et colle-le ici. Tes points s'ajoutent à ceux qu'Aaru a déjà : seulement ceux cochés à la main, l'API du site ne donne pas les coffres relevés par Teyvat.me Capture.",
        token_privacy: "Ce jeton peut lire tout ton compte sur Teyvat.me : Aaru s'en sert une fois, puis l'oublie. Si le jeu montre un coffre encore fermé, c'est lui qui a raison.",
        kept_token_privacy: "Ce jeton peut lire tout ton compte sur Teyvat.me. Si le jeu montre un coffre encore fermé, c'est lui qui a raison.",
        no_token: "Ce n'est pas un jeton de Teyvat.me : il commence par gdt_pat_. Copie-le en entier.",
        teyvat_page: "Réglages de Teyvat.me",
        asking: "Lecture de tes points sur Teyvat.me…",
        added: "Tes points de Teyvat.me sont ajoutés.",
        failures: [
            "Teyvat.me refuse ce jeton. Crées-en un autre là-bas, pour tous tes comptes.",
            "Ce jeton ne donne pas accès au compte affiché. Son UID doit être sur Teyvat.me.",
            "Rien n'est coché sur ta carte de Teyvat.me.",
            "Teyvat.me n'a pas répondu comme prévu. Réessaie plus tard.",
        ],
        ticked: "Coché",
        ticked_detail: "Coché par toi sur une carte en ligne, importé le",
    },
    title: "Carte",
    nearest: "Détecté par Aaru, à prendre",
    nearest_detail: "Ce qu'Aaru a vu dans le jeu pendant que tu jouais, et que tu n'as pas encore pris. Ce n'est pas tout ce que la carte officielle contient.",
    left_elsewhere: "Aaru a aussi détecté des choses à prendre dans d'autres mondes",
    show_seen: "Voir seulement ceux-ci",
    only: "Seulement :",
    more_kinds: "types",
    show_all: "Tout réafficher",
    co_op: "Rien n'est marqué en coop. Ça reprend à ton prochain écran de chargement, une fois seul dans ton monde.",
    none_left: "Rien en vue",
    none_left_detail: "Les coffres, défis et Fées autour de toi s'affichent ici pendant que tu joues.",
    kinds: "Coffres",
    states: "Afficher",
    to_take: "À prendre",
    opened: "Ouverts",
    likely_opened: "Probablement ouverts",
    likely_opened_detail: "Tu es passé à côté, et le jeu ne l'a pas envoyé.",
    unseen: "Coffres pas vus en jeu",
    unseen_detail: "Sur la carte officielle, mais le jeu ne l'a pas encore montré à Aaru. Tu l'as peut-être déjà ouvert.",
    mark: "Marquer comme trouvé",
    unmark: "Annuler",
    marked: "Marqué comme trouvé par toi.",
    found: "Trouvé",
    is_locked: "Verrouillé",
    locked: "Mécanisme inconnu. Si des ennemis le gardent, ils s'affichent ici quand ils sortent.",
    beside: "À côté sur la carte officielle :",
    challenge: "La récompense d'un défi.",
    under_rocks: "Sous un tas de pierres : casse-le.",
    under_brambles: "Couvert de ronces : brûle-les.",
    frozen: "Gelé : fais fondre la glace.",
    oculi: "Oculus",
    official: "Carte officielle",
    search: "Chercher sur la carte officielle",
    nothing_found: "Rien de ce nom sur cette carte",
    oculus_detail: "Sur la carte officielle, mais le jeu ne l'a pas encore montré à Aaru. Tu l'as peut-être déjà pris.",
    taken: "Pris",
    puzzles: "Énigmes",
    all_puzzles: "Tous les types",
    fewer_puzzles: "Moins de types",
    turn_category: "Masquer ou réafficher toute la catégorie",
    puzzle: "Énigme",
    puzzle_detail: "Sur la carte officielle. Le jeu ne dit pas à Aaru si tu l'as résolue.",
    unmet_detail: "Sur la carte officielle, mais le jeu ne l'a pas encore montré à Aaru. C'est peut-être déjà fait.",
    a_challenge: "Défi",
    a_seelie: "Fée",
    at_the_court: "Suis-la jusqu'à sa cour : son coffre apparaît là-bas.",
    reward: "Son coffre apparaît une fois le défi lancé ou réussi.",
    to_do: "À faire",
    running: "En cours",
    won: "Réussi",
    guarded: "Gardé par :",
    seen_at: "vu",
    opened_at: "ouvert",
    north: "N",
    higher: "plus haut",
    lower: "plus bas",
    floors: "Étages",
    all_floors: "Tous les étages",
    surface: "Surface",
    follows: "Suit ma position",
    follow_floor: "Suivre ma position",
    here: "Tu es ici",
    not_playing: "Lance le jeu pour voir où tu es",
    elsewhere: "Tu es en dehors de cette carte",
    follow: "Me suivre",
    zoom_in: "Zoomer",
    zoom_out: "Dézoomer",
    trails: "Mes trajets",
    trail: "Mon trajet",
    trail_off: "Coupé dans les réglages : rien de nouveau n'est enregistré.",
    erase: "Effacer",
    erase_now: "Tout effacer",
    not_erased: "Impossible à effacer",
    periods: ["Session", "Aujourd'hui", "7 jours", "30 jours", "Tout"],
    no_images: "La carte est dessinée avec les images du site d'HoYoverse. Active les images dans les réglages pour la voir.",
    failed: "Le site d'HoYoverse n'a pas donné ses listes.",
    rights: "Carte © HoYoverse",
    picture: "Voir l'image",
    picture_detail: "De la carte officielle. Elle peut donner la solution.",
    no_picture: "La carte officielle n'a pas envoyé cette image. Réessaie plus tard.",
    beaten: "Vaincu",
    back_at: "Devrait revenir vers",
    wanderer: WandererText {
        seen: "Vu ici",
        empty: "Pas ici",
        here: "Vu ici pour la dernière fois à",
        elsewhere: "Il a été vu ailleurs à",
        beaten: "Tu l'as vaincu ici à",
        passed: "Il n'était pas là quand tu es passé à",
    },
    beta: "Bêta",
    report: "Signaler un problème",
    chests: [
        "Coffre ordinaire",
        "Coffre délicat",
        "Coffre précieux",
        "Coffre luxueux",
        "Coffre étrange",
        "Coffre à moras",
        "Autre coffre",
    ],
    worlds: [
        "Teyvat",
        "Enkanomiya",
        "Mines souterraines du Gouffre",
        "Mer d'antan",
        "Montagne sacrée ancienne",
        "Lune de givre",
        "Temple de l'espace",
    ],
};

impl ImportText {
    pub fn failure(&self, failure: Failure) -> &'static str {
        self.failures[match failure {
            Failure::Token => 0,
            Failure::Account => 1,
            Failure::Nothing => 2,
            Failure::Site => 3,
        }]
    }

    pub fn refusal(&self, refusal: Refusal) -> &'static str {
        match refusal {
            Refusal::SignedOut => self.signed_out,
            Refusal::NoPoint => self.no_point,
            Refusal::Unreadable => self.unreadable,
        }
    }
}

impl MapText {
    pub fn world(&self, map: &Map) -> &'static str {
        let place = MAPS.iter().position(|m| m == map);
        place.map_or("", |place| self.worlds[place])
    }

    pub fn kinds_more(&self, count: usize) -> String {
        format!("{count} {}", self.more_kinds)
    }

    pub fn period(&self, place: usize) -> &'static str {
        self.periods[place]
    }

    pub fn task(&self, task: Task) -> &'static str {
        match task {
            Task::Challenge => self.a_challenge,
            Task::Seelie => self.a_seelie,
        }
    }

    pub fn reward(&self, task: Task) -> &'static str {
        match task {
            Task::Challenge => self.reward,
            Task::Seelie => self.at_the_court,
        }
    }

    pub fn progress(&self, progress: Progress) -> &'static str {
        match progress {
            Progress::ToDo => self.to_do,
            Progress::Running => self.running,
            Progress::Done => self.won,
        }
    }

    pub fn chest(&self, kind: Kind) -> &'static str {
        let place = Kind::ALL.iter().position(|k| *k == kind);
        place.map_or("", |place| self.chests[place])
    }

    pub fn state(&self, kind: Kind, state: Option<State>) -> &'static str {
        match state {
            Some(State::Opened) if matches!(kind, Kind::Oculus(_)) => self.taken,
            Some(State::Locked) => self.is_locked,
            Some(State::Ready) => self.to_take,
            Some(State::Opened) => self.opened.trim_end_matches('s'),
            Some(State::LikelyOpened) => self.likely_opened.trim_end_matches('s'),
            None => self.unseen.trim_end_matches('s'),
        }
    }
}
