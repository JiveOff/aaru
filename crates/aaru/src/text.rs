//! All the application's text, in each language. A text missing from one
//! language breaks the build.
//!
//! Each page has its file, with both languages. What several pages share is here.

mod access;
mod accounts;
mod achievements;
mod artifacts;
mod characters;
mod credits;
mod discord;
mod exploration;
mod export;
mod fight;
mod fights;
mod gifts;
mod goals;
mod inventory;
mod ledger;
mod map;
mod menu;
mod numbers;
mod onboarding;
mod overlay;
mod overview;
mod quests;
mod reminders;
mod routes;
mod sessions;
mod settings;
mod setup;
mod stats;
mod status;
mod streaming;
mod teyvat;
mod tools;
mod training;
mod tray;
mod updates;
mod wishes;

use aaru_core::capture::client::Newer;
use aaru_core::lang::Lang;

pub struct Text {
    lang: Lang,
    pub no_fight: &'static str,
    pub team: &'static str,
    pub name: &'static str,
    pub damage: &'static str,
    pub dps: &'static str,
    pub share: &'static str,
    pub crits: &'static str,
    pub best: &'static str,
    pub enemies: &'static str,
    pub level: &'static str,
    pub duration: &'static str,
    pub when: &'static str,
    pub search: &'static str,
    pub full_level: &'static str,
    pub adventure_rank: &'static str,
    pub server: &'static str,
    pub on_field: &'static str,
    pub all: &'static str,
    pub back: &'static str,
    pub nothing_here: &'static str,
    pub weapons: &'static str,
    pub weapon: &'static str,
    pub close: &'static str,
    pub filled_by_game: &'static str,
    pub of: &'static str,
    pub access: &'static access::Access,
    pub achievements: &'static achievements::Achievements,
    pub artifacts: &'static artifacts::Artifacts,
    pub characters: &'static characters::Characters,
    pub credits: &'static credits::Credits,
    pub discord: &'static discord::Discord,
    pub exploration: &'static exploration::Exploration,
    pub export: &'static export::Export,
    pub fight: &'static fight::Fight,
    pub fights: &'static fights::Fights,
    pub gifts: &'static gifts::Gifts,
    pub goals: &'static goals::Goals,
    pub inventory: &'static inventory::Inventory,
    pub ledger: &'static ledger::Ledger,
    pub map: &'static map::MapText,
    pub menu: &'static menu::Menu,
    pub onboarding: &'static onboarding::Onboarding,
    pub overlay: &'static overlay::Overlay,
    pub quests: &'static quests::Quests,
    pub routes: &'static routes::RouteText,
    pub streaming: &'static streaming::Streaming,
    pub overview: &'static overview::Overview,
    pub accounts: &'static accounts::Accounts,
    pub sessions: &'static sessions::Sessions,
    pub settings: &'static settings::Settings,
    pub setup: &'static setup::Setup,
    pub stats: &'static stats::Stats,
    pub status: &'static status::Status,
    pub teyvat: &'static teyvat::Teyvat,
    pub tools: &'static tools::Tools,
    pub training: &'static training::Training,
    pub tray: &'static tray::Tray,
    pub updates: &'static updates::Updates,
    pub wishes: &'static wishes::Wishes,
}

static ENGLISH: Text = Text {
    lang: Lang::English,
    no_fight: "No fights yet",
    team: "Team",
    name: "Name",
    damage: "Damage",
    dps: "DPS",
    share: "Share",
    crits: "Crit rate",
    best: "Best",
    enemies: "Enemies",
    level: "Lv.",
    duration: "Duration",
    when: "When",
    search: "Search",
    full_level: "Level",
    adventure_rank: "Adventure Rank",
    server: "Server",
    on_field: "On field",
    all: "All",
    back: "Back",
    nothing_here: "Nothing here.",
    weapons: "Weapons",
    weapon: "Weapon",
    close: "Close",
    filled_by_game: "They appear when the game connects.",
    of: "of",
    access: &access::ENGLISH,
    achievements: &achievements::ENGLISH,
    artifacts: &artifacts::ENGLISH,
    characters: &characters::ENGLISH,
    credits: &credits::ENGLISH,
    discord: &discord::ENGLISH,
    exploration: &exploration::ENGLISH,
    export: &export::ENGLISH,
    fight: &fight::ENGLISH,
    fights: &fights::ENGLISH,
    gifts: &gifts::ENGLISH,
    goals: &goals::ENGLISH,
    inventory: &inventory::ENGLISH,
    ledger: &ledger::ENGLISH,
    map: &map::ENGLISH,
    menu: &menu::ENGLISH,
    onboarding: &onboarding::ENGLISH,
    overlay: &overlay::ENGLISH,
    quests: &quests::ENGLISH,
    routes: &routes::ENGLISH,
    streaming: &streaming::ENGLISH,
    overview: &overview::ENGLISH,
    accounts: &accounts::ENGLISH,
    sessions: &sessions::ENGLISH,
    settings: &settings::ENGLISH,
    setup: &setup::ENGLISH,
    stats: &stats::ENGLISH,
    status: &status::ENGLISH,
    teyvat: &teyvat::ENGLISH,
    tools: &tools::ENGLISH,
    training: &training::ENGLISH,
    tray: &tray::ENGLISH,
    updates: &updates::ENGLISH,
    wishes: &wishes::ENGLISH,
};

static FRENCH: Text = Text {
    lang: Lang::French,
    no_fight: "Aucun combat",
    team: "Équipe",
    name: "Nom",
    damage: "Dégâts",
    dps: "DPS",
    share: "Part",
    crits: "Critiques",
    best: "Meilleur",
    enemies: "Ennemis",
    level: "Niv.",
    duration: "Durée",
    when: "Quand",
    search: "Rechercher",
    full_level: "Niveau",
    adventure_rank: "Rang d'aventure",
    server: "Serveur",
    on_field: "En jeu",
    all: "Tous",
    back: "Retour",
    nothing_here: "Rien ici.",
    weapons: "Armes",
    weapon: "Arme",
    close: "Fermer",
    filled_by_game: "Ils apparaissent à la connexion du jeu.",
    of: "sur",
    access: &access::FRENCH,
    achievements: &achievements::FRENCH,
    artifacts: &artifacts::FRENCH,
    characters: &characters::FRENCH,
    credits: &credits::FRENCH,
    discord: &discord::FRENCH,
    exploration: &exploration::FRENCH,
    export: &export::FRENCH,
    fight: &fight::FRENCH,
    fights: &fights::FRENCH,
    gifts: &gifts::FRENCH,
    goals: &goals::FRENCH,
    inventory: &inventory::FRENCH,
    ledger: &ledger::FRENCH,
    map: &map::FRENCH,
    menu: &menu::FRENCH,
    onboarding: &onboarding::FRENCH,
    overlay: &overlay::FRENCH,
    quests: &quests::FRENCH,
    routes: &routes::FRENCH,
    streaming: &streaming::FRENCH,
    overview: &overview::FRENCH,
    accounts: &accounts::FRENCH,
    sessions: &sessions::FRENCH,
    settings: &settings::FRENCH,
    setup: &setup::FRENCH,
    stats: &stats::FRENCH,
    status: &status::FRENCH,
    teyvat: &teyvat::FRENCH,
    tools: &tools::FRENCH,
    training: &training::FRENCH,
    tray: &tray::FRENCH,
    updates: &updates::FRENCH,
    wishes: &wishes::FRENCH,
};

impl Text {
    pub fn of(lang: Lang) -> &'static Self {
        match lang {
            Lang::English => &ENGLISH,
            Lang::French => &FRENCH,
        }
    }

    /// Why wishes seen live are not in the exports, and what to do.
    pub fn wishes_not_ready(&self, count: usize) -> String {
        let number = self.number(count as f64);
        match (self.lang, count) {
            (Lang::English, 1) => "1 wish not exportable yet. The game can take up to two hours to publish it: then open the wish history in game again.".into(),
            (Lang::English, _) => format!("{number} wishes not exportable yet. The game can take up to two hours to publish them: then open the wish history in game again."),
            (Lang::French, 1) => "1 vœu pas encore exportable. Le jeu peut mettre jusqu'à deux heures à le publier : rouvre ensuite l'historique des vœux en jeu.".into(),
            (Lang::French, _) => format!("{number} vœux pas encore exportables. Le jeu peut mettre jusqu'à deux heures à les publier : rouvre ensuite l'historique des vœux en jeu."),
        }
    }

    /// The game is more recent than the version Aaru `knows`.
    pub fn newer_game(&self, newer: Newer, knows: (u32, u32)) -> String {
        let knows = format!("{}.{}", knows.0, knows.1);
        match (self.lang, newer) {
            (Lang::English, Newer::Version(major, minor)) => format!(
                "You are playing Genshin {major}.{minor}. This version of Aaru was made for {knows}: some things may be missing or wrong."
            ),
            (Lang::French, Newer::Version(major, minor)) => format!(
                "Tu joues à Genshin {major}.{minor}. Cette version d'Aaru est faite pour la {knows} : il peut y avoir des manques ou des erreurs."
            ),
            (Lang::English, Newer::Unreadable) => format!(
                "Genshin has been updated, and this version of Aaru, made for {knows}, cannot read it. The next one will."
            ),
            (Lang::French, Newer::Unreadable) => format!(
                "Genshin a été mis à jour, et cette version d'Aaru, faite pour la {knows}, n'arrive pas à le lire. La prochaine y arrivera."
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use aaru_core::account::gear::{self, Stat};
    use aaru_core::combat::Element;
    use aaru_core::combat::buffs;

    use super::*;

    #[test]
    fn all_resistances_are_one() {
        let all = gear::RESISTS.map(|e| (buffs::Stat::ElementResist(e), Some(1.0)));
        assert_eq!(
            Text::of(Lang::English).buff_stats(&all.to_vec()),
            "RES +100%"
        );
    }

    #[test]
    fn a_multiplier_is_not_a_percentage() {
        let stats = vec![(
            buffs::Stat::ReactionMultiplier(aaru_core::combat::reactions::Reaction::StellarConduct),
            Some(1.45),
        )];
        let of = |lang| Text::of(lang).buff_stats(&stats);
        assert_eq!(of(Lang::English), "Stellar-Conduct ×1.45");
        assert!(of(Lang::French).ends_with(" ×1,45"));
    }

    #[test]
    fn a_bonus_for_a_reaction_names_it() {
        let stats = |key| vec![(buffs::Stat::from_key(key).expect("a stat"), Some(0.05))];
        let of = |lang, key| Text::of(lang).buff_stats(&stats(key));
        let elevated = "stellar_conduct_elevation";
        assert_eq!(of(Lang::English, elevated), "Elevated Stellar-Conduct +5%");
        assert!(of(Lang::French, elevated).starts_with("Élévation "));
        let crit = of(Lang::English, "crit_damage:::stellar_conduct");
        assert_eq!(crit, "CRIT DMG (Stellar-Conduct) +5%");
    }

    #[test]
    fn buffs_are_short() {
        use buffs::Stat;
        let stats = vec![
            (Stat::AtkRatio, Some(0.45)),
            (Stat::Atk, Some(1200.0)),
            (Stat::CritRate, None),
            (Stat::ElementResist(Element::Pyro), Some(-0.2)),
            (Stat::ElementResist(Element::Cryo), Some(-0.2)),
            (Stat::ElementDamage(Element::Geo), Some(0.256)),
        ];
        assert_eq!(
            Text::of(Lang::English).buff_stats(&stats),
            "ATK +45% · ATK +1,200 · CRIT Rate · Pyro, Cryo RES −20% · Geo DMG +25.6%"
        );
        assert_eq!(
            Text::of(Lang::English).buff_total(&stats[1..3].to_vec()),
            "ATK +1,200 · CRIT Rate ?"
        );
        assert!(
            Text::of(Lang::French)
                .buff_stats(&stats)
                .ends_with("DGT Géo +25,6 %")
        );
    }

    #[test]
    fn numbers_follow_the_language() {
        let (en, fr) = (Text::of(Lang::English), Text::of(Lang::French));
        assert_eq!(en.number(675.0), "675");
        assert_eq!(en.number(1234567.0), "1,234,567");
        assert_eq!(fr.number(21942.1), "21\u{202f}942");
        assert_eq!(
            (en.short(9_999), fr.short(7_050_030)),
            ("9,999".into(), "7,1M".into())
        );
        assert_eq!(en.distance(840.2), "840 m");
        assert_eq!(fr.distance(12_430.), "12,4 km");
        assert_eq!(en.distance(1_234_567.), "1,235 km");
        assert_eq!(en.short(350_400), "350k");
        assert_eq!(en.brief(9_999.0), "9,999");
        assert_eq!(en.brief(48_210.0), "48.2k");
        assert_eq!(en.brief(999_400.0), "999k");
        assert_eq!(en.brief(999_600.0), "1.00M");
        assert_eq!(fr.brief(1_534_000.0), "1,53M");
        assert_eq!(en.brief(9_996_000.0), "10.0M");
        assert_eq!(en.brief(123_400_000.0), "123M");
        assert_eq!(en.seconds(75.4), "75.4 s");
        assert_eq!(fr.seconds(75.4), "75,4 s");
        assert_eq!(en.percent(0.72), "72%");
        assert_eq!(
            (en.explored(0.29), en.explored(0.999)),
            ("29%".into(), "99%".into())
        );
        assert_eq!(en.explored_of(1.014, 1.021), "101.4 / 102.1%");
        assert_eq!(fr.explored_of(1.014, 1.1), "101,4 / 110,0 %");
        assert_eq!(en.area_explored(0.876), "87% explored");
        assert_eq!(fr.area_explored(1.0), "100 % d’exploration");
        assert_eq!(en.long_duration(725), "12 min");
        let day = |y, m, d| chrono::NaiveDate::from_ymd_opt(y, m, d).unwrap();
        let today = day(2026, 12, 30);
        assert_eq!(fr.long_day(day(2026, 12, 29), today), "Hier");
        assert_eq!(fr.long_day(day(2026, 12, 28), today), "Lundi 28 décembre");
        assert_eq!(en.long_day(day(2026, 12, 28), today), "Monday 28 December");
        assert_eq!(fr.long_day(day(2025, 3, 1), today), "Samedi 1er mars 2025");
        let july = day(2026, 7, 3);
        assert_eq!(fr.span(july, today), "Du 3 juillet au 30 décembre 2026");
        assert_eq!(en.span(july, today), "From 3 July to 30 December 2026");
        assert_eq!(
            fr.span(day(2025, 12, 1), today),
            "Du 1er décembre 2025 au 30 décembre 2026"
        );
        assert_eq!(fr.span(today, today), "30 décembre 2026");
        assert_eq!(en.long_duration(5_045), "1 h 24");
        assert_eq!(en.stat(Stat::CriticalHurt, 0.466), "46.6%");
        assert_eq!(fr.stat(Stat::CriticalHurt, 0.466), "46,6 %");
        assert_eq!(en.stat(Stat::Hp, 4780.0), "4,780");
        // Seen in game, 2026-12-28.
        assert_eq!(en.stat(Stat::AttackPercent, 0.0525), "5.3%");
        // Six times 298.75.
        assert_eq!(en.stat(Stat::Hp, 1792.5), "1,793");
    }
}
