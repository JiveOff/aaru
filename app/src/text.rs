//! All the application's text, in each language. A text missing from one
//! language breaks the build.

use aaru_core::combat::Element;
use aaru_core::gear::Stat;
use aaru_core::lang::Lang;
use aaru_core::origins::Origin;

use crate::presence::{Picture, Piece};

pub struct Text {
    lang: Lang,
    pub live: &'static str,
    pub presence: &'static str,
    pub settings: &'static str,
    pub history: &'static str,
    pub no_fight: &'static str,
    pub fight: &'static str,
    pub new_fight: &'static str,
    pub coop: &'static str,
    pub self_inflicted: &'static str,
    pub not_in_dps: &'static str,
    pub reactions: &'static str,
    pub unknown_target: &'static str,
    pub team: &'static str,
    pub characters: &'static str,
    pub name: &'static str,
    pub damage: &'static str,
    pub dps: &'static str,
    pub share: &'static str,
    pub hits: &'static str,
    pub crits: &'static str,
    pub best: &'static str,
    pub enemies: &'static str,
    pub level: &'static str,
    pub recent: &'static str,
    pub biggest: &'static str,
    pub crit: &'static str,
    pub duration: &'static str,
    pub best_hit: &'static str,
    pub taken: &'static str,
    pub damage_per_second: &'static str,
    pub attack: &'static str,
    pub skill: &'static str,
    pub burst: &'static str,
    pub passive: &'static str,
    pub other: &'static str,
    pub physical: &'static str,
    pub electro: &'static str,
    pub anemo: &'static str,
    pub geo: &'static str,
    pub show_zone_detail: &'static str,
    pub show_zone_replay: &'static str,
    pub language: &'static str,
    pub language_detail: &'static str,
    pub not_saved: &'static str,
    pub starting: &'static str,
    pub starting_detail: &'static str,
    pub ready: &'static str,
    pub ready_detail: &'static str,
    pub waiting: &'static str,
    pub opened: &'static str,
    pub opened_detail: &'static str,
    pub connecting: &'static str,
    pub connecting_detail: &'static str,
    pub login_missed: &'static str,
    pub login_missed_detail: &'static str,
    pub key_lost: &'static str,
    pub key_lost_detail: &'static str,
    pub restart_game: &'static str,
    pub restart_steps: [&'static str; 3],
    pub failed: &'static str,
    pub failed_detail: &'static str,
    pub playing: &'static str,
    pub replay: &'static str,
    pub no_hits_detail: &'static str,
    pub characters_empty: &'static str,
    pub hp: &'static str,
    pub atk: &'static str,
    pub def: &'static str,
    pub mastery: &'static str,
    pub crit_rate: &'static str,
    pub crit_damage: &'static str,
    pub recharge: &'static str,
    pub healing: &'static str,
    pub bonus: &'static str,
    pub no_weapon: &'static str,
    pub recent_fights: &'static str,
    pub no_recent_fights: &'static str,
    pub when: &'static str,
    pub search: &'static str,
    pub friendship: &'static str,
    pub full_level: &'static str,
    pub equipment: &'static str,
    pub mastery_short: &'static str,
    pub recharge_short: &'static str,
    pub healing_short: &'static str,
    pub empty_slots: [&'static str; 5],
    pub overview: &'static str,
    pub artifacts: &'static str,
    pub achievements: &'static str,
    pub welcome: &'static str,
    pub adventure_rank: &'static str,
    pub session: &'static str,
    pub fights: &'static str,
    pub last_fight: &'static str,
    pub earlier_fights: &'static str,
    pub open: &'static str,
    pub on_field: &'static str,
    pub last_seconds: &'static str,
    pub almost_there: &'static str,
    pub all_achievements: &'static str,
    pub all_artifacts: &'static str,
    pub all: &'static str,
    pub todo: &'static str,
    pub done: &'static str,
    pub primogems_left: &'static str,
    pub primogems_earned: &'static str,
    pub copy_stardb: &'static str,
    pub copy_good: &'static str,
    pub copied: &'static str,
    pub search_sets: &'static str,
    pub search_achievements: &'static str,
    pub equipped: &'static str,
    pub best_crit_value: &'static str,
    pub crit_value: &'static str,
    pub over_30: &'static str,
    pub unequipped: &'static str,
    pub current_team: &'static str,
    pub everyone_else: &'static str,
    pub browse_saved: &'static str,
    pub loading_profile: &'static str,
    pub nothing_here: &'static str,
    pub achievements_empty: &'static str,
    pub artifacts_empty: &'static str,
    pub filled_by_game: &'static str,
    pub of: &'static str,
    pub best_here: &'static str,
    pub tries: &'static str,
    pub no_try: &'static str,
    pub unknown_place: &'static str,
    pub general: &'static str,
    pub show_on_discord: &'static str,
    pub preview: &'static str,
    pub first_line: &'static str,
    pub second_line: &'static str,
    pub large_image: &'static str,
    pub small_image: &'static str,
    pub favorite: &'static str,
    pub play_time: &'static str,
    pub piece_place: &'static str,
    pub piece_area: &'static str,
    pub piece_character: &'static str,
    pub none: &'static str,
    pub exploration: &'static str,
    pub exploration_empty: &'static str,
    pub areas_done: &'static str,
    pub rotation: &'static str,
    pub copy_gcsim: &'static str,
    pub copy_rotation: &'static str,
    pub gcsim_unknown: &'static str,
    pub dodges: &'static str,
    pub away: &'static str,
}

static ENGLISH: Text = Text {
    lang: Lang::English,
    live: "Current fight",
    presence: "Discord presence",
    settings: "Settings",
    history: "History",
    no_fight: "No fights yet",
    fight: "Fight",
    new_fight: "New fight",
    coop: "co-op",
    self_inflicted: "Self-inflicted",
    not_in_dps: "not in DPS",
    reactions: "Reactions and environment",
    unknown_target: "Unknown target",
    team: "Team",
    characters: "Characters",
    name: "Name",
    damage: "Damage",
    dps: "DPS",
    share: "Share",
    hits: "Hits",
    crits: "Crit rate",
    best: "Best",
    enemies: "Enemies",
    level: "Lv.",
    recent: "Recent",
    biggest: "Biggest",
    crit: "Crit",
    duration: "Duration",
    best_hit: "Best hit",
    taken: "Damage taken",
    damage_per_second: "Damage per second",
    attack: "Attack",
    skill: "Skill",
    burst: "Burst",
    passive: "Passive",
    other: "Other",
    physical: "Physical",
    electro: "Electro",
    anemo: "Anemo",
    geo: "Geo",
    show_zone_detail: "Friends see it on your profile while you play.",
    show_zone_replay: "Turned off while viewing a recording.",
    unknown_place: "Unknown location",
    language: "Language",
    language_detail: "Used in the app and on your Discord profile.",
    not_saved: "Settings could not be saved",
    starting: "Starting",
    starting_detail: "Opening the capture…",
    ready: "Ready",
    ready_detail: "Start the game now: the capture has to be running before it.",
    waiting: "Waiting for the game",
    opened: "Genshin is open",
    opened_detail: "Log in to the game. If you are already playing, close Genshin and start it again.",
    connecting: "Connecting",
    connecting_detail: "The game is connecting…",
    login_missed: "Genshin was already running",
    login_missed_detail: "Aaru has to be open before you log in to the game to read this session.",
    key_lost: "Session unreadable",
    key_lost_detail: "Aaru cannot decrypt this game session.",
    restart_game: "Restart the game",
    restart_steps: [
        "Close Genshin completely",
        "Keep Aaru open",
        "Start Genshin again and log in",
    ],
    failed: "Capture unavailable",
    failed_detail: "Run the app as administrator, before the game.",
    playing: "Game connected",
    replay: "Recording",
    no_hits_detail: "Statistics appear with your first hit.",
    characters_empty: "No characters yet",
    hp: "HP",
    atk: "ATK",
    def: "DEF",
    mastery: "Elemental Mastery",
    crit_rate: "CRIT Rate",
    crit_damage: "CRIT DMG",
    recharge: "Energy Recharge",
    healing: "Healing Bonus",
    bonus: "DMG",
    no_weapon: "No weapon",
    recent_fights: "Recent fights",
    no_recent_fights: "No fights recorded with this character yet.",
    when: "When",
    search: "Search",
    friendship: "Friendship",
    full_level: "Level",
    equipment: "Equipment",
    mastery_short: "Mastery",
    recharge_short: "Recharge",
    healing_short: "Healing",
    empty_slots: [
        "No flower",
        "No plume",
        "No sands",
        "No goblet",
        "No circlet",
    ],
    overview: "Overview",
    artifacts: "Artifacts",
    achievements: "Achievements",
    welcome: "Welcome back",
    adventure_rank: "Adventure Rank",
    session: "Session",
    fights: "Fights",
    last_fight: "Last fight",
    earlier_fights: "Earlier fights",
    open: "Open",
    on_field: "On field",
    last_seconds: "last 5 s",
    almost_there: "Almost there",
    all_achievements: "All achievements",
    all_artifacts: "All artifacts",
    all: "All",
    todo: "To do",
    done: "Done",
    primogems_left: "Primogems left",
    primogems_earned: "Primogems earned",
    copy_stardb: "Copy for StarDB",
    copy_good: "Copy as GOOD",
    copied: "Copied",
    search_sets: "Search sets",
    search_achievements: "Search achievements",
    equipped: "Equipped",
    best_crit_value: "Best crit value",
    crit_value: "Crit value",
    over_30: "Crit value over 30",
    unequipped: "Unequipped",
    current_team: "Current team",
    everyone_else: "Everyone else",
    browse_saved: "Browse saved data",
    loading_profile: "Loading your profile",
    nothing_here: "Nothing here.",
    achievements_empty: "No achievements yet",
    artifacts_empty: "No artifacts yet",
    filled_by_game: "They appear when the game connects.",
    of: "of",
    best_here: "Your best here",
    tries: "tries",
    no_try: "Not fought yet",
    general: "General",
    show_on_discord: "Show my game on Discord",
    preview: "Preview",
    first_line: "First line",
    second_line: "Second line",
    large_image: "Large image",
    small_image: "Small image",
    favorite: "Favorite character",
    play_time: "Play time",
    piece_place: "Region or mode",
    piece_area: "Area or boss",
    piece_character: "Character in play",
    none: "None",
    exploration: "Exploration",
    exploration_empty: "No exploration data yet",
    areas_done: "areas completed",
    rotation: "Rotation",
    copy_gcsim: "Copy for gcsim",
    copy_rotation: "Copy rotation",
    gcsim_unknown: "gcsim does not know yet:",
    dodges: "Dashes",
    away: "Away from enemies",
};

static FRENCH: Text = Text {
    lang: Lang::French,
    live: "Combat en cours",
    presence: "Présence Discord",
    settings: "Réglages",
    history: "Historique",
    no_fight: "Aucun combat",
    fight: "Combat",
    new_fight: "Nouveau combat",
    coop: "coop",
    self_inflicted: "Auto-infligés",
    not_in_dps: "hors DPS",
    reactions: "Réactions et environnement",
    unknown_target: "Cible inconnue",
    team: "Équipe",
    characters: "Personnages",
    name: "Nom",
    damage: "Dégâts",
    dps: "DPS",
    share: "Part",
    hits: "Coups",
    crits: "Critiques",
    best: "Meilleur",
    enemies: "Ennemis",
    level: "Niv.",
    recent: "Récents",
    biggest: "Plus gros",
    crit: "Critique",
    duration: "Durée",
    best_hit: "Meilleur coup",
    taken: "Dégâts subis",
    damage_per_second: "Dégâts par seconde",
    attack: "Attaque",
    skill: "Compétence",
    burst: "Déchaînement",
    passive: "Passif",
    other: "Autre",
    physical: "Physique",
    electro: "Électro",
    anemo: "Anémo",
    geo: "Géo",
    show_zone_detail: "Tes amis le voient sur ton profil pendant que tu joues.",
    show_zone_replay: "Désactivé pendant la relecture d'une capture.",
    unknown_place: "Position inconnue",
    language: "Langue",
    language_detail: "Pour l'application et ton profil Discord.",
    not_saved: "Réglages non enregistrés",
    starting: "Démarrage",
    starting_detail: "Ouverture de la capture…",
    ready: "Prêt",
    ready_detail: "Lance le jeu maintenant : la capture doit démarrer avant lui.",
    waiting: "En attente du jeu",
    opened: "Genshin est ouvert",
    opened_detail: "Connecte-toi au jeu. Si tu es déjà en train de jouer, ferme Genshin et relance-le.",
    connecting: "Connexion",
    connecting_detail: "Le jeu se connecte…",
    login_missed: "Genshin tournait déjà",
    login_missed_detail: "Pour lire la partie, Aaru doit être ouvert avant ta connexion au jeu.",
    key_lost: "Session illisible",
    key_lost_detail: "Aaru n'arrive pas à déchiffrer cette session de jeu.",
    restart_game: "Relance le jeu",
    restart_steps: [
        "Ferme complètement Genshin",
        "Laisse Aaru ouvert",
        "Relance Genshin et connecte-toi",
    ],
    failed: "Capture impossible",
    failed_detail: "Lance l'application en administrateur, avant le jeu.",
    playing: "Jeu connecté",
    replay: "Relecture",
    no_hits_detail: "Les statistiques arrivent au premier coup porté.",
    characters_empty: "Aucun personnage",
    hp: "PV",
    atk: "ATQ",
    def: "DÉF",
    mastery: "Maîtrise élémentaire",
    crit_rate: "Taux CRIT",
    crit_damage: "DGT CRIT",
    recharge: "Recharge d'énergie",
    healing: "Bonus de soins",
    bonus: "DGT",
    no_weapon: "Aucune arme",
    recent_fights: "Derniers combats",
    no_recent_fights: "Aucun combat enregistré avec ce personnage.",
    when: "Quand",
    search: "Rechercher",
    friendship: "Amitié",
    full_level: "Niveau",
    equipment: "Équipement",
    mastery_short: "Maîtrise",
    recharge_short: "Recharge",
    healing_short: "Soins",
    empty_slots: [
        "Pas de fleur",
        "Pas de plume",
        "Pas de sablier",
        "Pas de coupe",
        "Pas de couronne",
    ],
    overview: "Accueil",
    artifacts: "Artéfacts",
    achievements: "Succès",
    welcome: "Bon retour",
    adventure_rank: "Rang d'aventure",
    session: "Session",
    fights: "Combats",
    last_fight: "Dernier combat",
    earlier_fights: "Combats précédents",
    open: "Ouvrir",
    on_field: "En jeu",
    last_seconds: "5 dernières s",
    almost_there: "Presque finis",
    all_achievements: "Tous les succès",
    all_artifacts: "Tous les artéfacts",
    all: "Tous",
    todo: "À faire",
    done: "Finis",
    primogems_left: "Primo-gemmes restantes",
    primogems_earned: "Primo-gemmes gagnées",
    copy_stardb: "Copier pour StarDB",
    copy_good: "Copier en GOOD",
    copied: "Copié",
    search_sets: "Chercher un ensemble",
    search_achievements: "Chercher un succès",
    equipped: "Équipés",
    best_crit_value: "Meilleure valeur crit",
    crit_value: "Valeur crit",
    over_30: "Valeur crit > 30",
    unequipped: "Non équipés",
    current_team: "Équipe actuelle",
    everyone_else: "Les autres",
    browse_saved: "Voir mes données enregistrées",
    loading_profile: "Chargement de ton profil",
    nothing_here: "Rien ici.",
    achievements_empty: "Aucun succès pour l'instant",
    artifacts_empty: "Aucun artéfact pour l'instant",
    filled_by_game: "Ils apparaissent à la connexion du jeu.",
    of: "sur",
    best_here: "Ton record ici",
    tries: "essais",
    no_try: "Pas encore affronté",
    general: "Général",
    show_on_discord: "Afficher mon jeu sur Discord",
    preview: "Aperçu",
    first_line: "Première ligne",
    second_line: "Deuxième ligne",
    large_image: "Grande image",
    small_image: "Petite image",
    favorite: "Personnage préféré",
    play_time: "Temps de jeu",
    piece_place: "Région ou mode",
    piece_area: "Zone ou boss",
    piece_character: "Personnage joué",
    none: "Aucune",
    exploration: "Exploration",
    exploration_empty: "Pas encore d'exploration",
    areas_done: "zones terminées",
    rotation: "Rotation",
    copy_gcsim: "Copier pour gcsim",
    copy_rotation: "Copier la rotation",
    gcsim_unknown: "gcsim ne connaît pas encore :",
    dodges: "Esquives",
    away: "Loin des ennemis",
};

impl Text {
    pub fn of(lang: Lang) -> &'static Self {
        match lang {
            Lang::English => &ENGLISH,
            Lang::French => &FRENCH,
        }
    }

    pub fn piece(&self, piece: Piece) -> &'static str {
        match piece {
            Piece::Place => self.piece_place,
            Piece::Area => self.piece_area,
            Piece::Character => self.piece_character,
            Piece::Team => self.team,
            Piece::Dps => self.dps,
            Piece::Rank => self.adventure_rank,
        }
    }

    pub fn picture(&self, picture: Picture) -> &'static str {
        match picture {
            Picture::None => self.none,
            Picture::Place => self.piece_place,
            Picture::Character => self.piece_character,
            Picture::Favorite => self.favorite,
        }
    }

    pub fn origin(&self, origin: Origin) -> &'static str {
        match origin {
            Origin::Attack => self.attack,
            Origin::Skill => self.skill,
            Origin::Burst => self.burst,
            Origin::Passive => self.passive,
            Origin::Other => self.other,
        }
    }

    pub fn element(&self, element: Element) -> &'static str {
        match element {
            Element::Physical => self.physical,
            Element::Pyro => "Pyro",
            Element::Hydro => "Hydro",
            Element::Dendro => "Dendro",
            Element::Electro => self.electro,
            Element::Cryo => "Cryo",
            Element::Anemo => self.anemo,
            Element::Geo => self.geo,
            Element::Other(_) => self.other,
        }
    }

    /// 21942.1 -> "21,942" or "21 942"
    pub fn number(&self, value: f64) -> String {
        let separator = match self.lang {
            Lang::English => ',',
            Lang::French => '\u{202f}',
        };
        let digits = format!("{:.0}", value.max(0.0));
        let mut out = String::new();
        for (i, digit) in digits.chars().enumerate() {
            if i > 0 && (digits.len() - i) % 3 == 0 {
                out.push(separator);
            }
            out.push(digit);
        }
        out
    }

    pub fn percent(&self, ratio: f64) -> String {
        match self.lang {
            Lang::English => format!("{:.0}%", ratio * 100.0),
            Lang::French => format!("{:.0} %", ratio * 100.0),
        }
    }

    /// Short name, for gear cards.
    pub fn stat_name(&self, stat: Stat) -> String {
        if let Some(element) = stat.element() {
            return self.element_bonus(element);
        }
        match stat {
            Stat::Hp | Stat::HpPercent => self.hp,
            Stat::BaseAttack | Stat::Attack | Stat::AttackPercent => self.atk,
            Stat::Defense | Stat::DefensePercent => self.def,
            Stat::ElementMastery => self.mastery_short,
            Stat::ChargeEfficiency => self.recharge_short,
            Stat::Critical => self.crit_rate,
            Stat::CriticalHurt => self.crit_damage,
            Stat::HealAdd => self.healing_short,
            _ => self.other,
        }
        .into()
    }

    /// "Hydro DMG", "DGT Hydro"
    pub fn element_bonus(&self, element: Element) -> String {
        match self.lang {
            Lang::English => format!("{} {}", self.element(element), self.bonus),
            Lang::French => format!("{} {}", self.bonus, self.element(element)),
        }
    }

    /// 0.466 -> "46.6%", 4780 -> "4,780"
    pub fn stat(&self, stat: Stat, value: f32) -> String {
        if stat.is_flat() {
            self.number(f64::from(value))
        } else {
            self.precise(value)
        }
    }

    pub fn decimal(&self, value: f32) -> String {
        match self.lang {
            Lang::English => format!("{value:.1}"),
            Lang::French => format!("{value:.1}").replace('.', ","),
        }
    }

    pub fn precise(&self, ratio: f32) -> String {
        match self.lang {
            Lang::English => format!("{:.1}%", ratio * 100.0),
            Lang::French => format!("{:.1} %", ratio * 100.0).replace('.', ","),
        }
    }

    /// "12 min", "1 h 24"
    pub fn long_duration(&self, seconds: i64) -> String {
        let minutes = seconds.max(0) / 60;
        match minutes / 60 {
            0 => format!("{minutes} min"),
            hours => format!("{hours} h {:02}", minutes % 60),
        }
    }

    pub fn seconds(&self, seconds: f64) -> String {
        match self.lang {
            Lang::English => format!("{seconds:.1} s"),
            Lang::French => format!("{seconds:.1} s").replace('.', ","),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_follow_the_language() {
        let (en, fr) = (Text::of(Lang::English), Text::of(Lang::French));
        assert_eq!(en.number(675.0), "675");
        assert_eq!(en.number(1234567.0), "1,234,567");
        assert_eq!(fr.number(21942.1), "21\u{202f}942");
        assert_eq!(en.seconds(75.4), "75.4 s");
        assert_eq!(fr.seconds(75.4), "75,4 s");
        assert_eq!(en.percent(0.72), "72%");
        assert_eq!(en.long_duration(725), "12 min");
        assert_eq!(en.long_duration(5_045), "1 h 24");
        assert_eq!(en.stat(Stat::CriticalHurt, 0.466), "46.6%");
        assert_eq!(fr.stat(Stat::CriticalHurt, 0.466), "46,6 %");
        assert_eq!(en.stat(Stat::Hp, 4780.0), "4,780");
    }
}
