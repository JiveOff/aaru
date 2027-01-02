use aaru_core::export::leyline::Part;

use super::*;
use crate::listing::{Lengths, Place};
use crate::overlay::nearby::Shape;
use crate::presence::Piece;

fn map_filters() -> MapFilters {
    MapFilters {
        opened: false,
        likely_opened: false,
        trail: false,
        complete_routes: true,
        puzzles_apart: [18].into(),
        puzzles_aside: Some((true, [64].into())),
        points: [141, 29].into(),
        gates_off: [3].into(),
        points_aside: [2].into(),
        hidden: [Kind::Common, Kind::Oculus(107001)].into(),
        mora: true,
        ..MapFilters::default()
    }
}

#[test]
fn survives_a_round_trip() {
    let settings = Settings {
        language: Lang::French,
        discord: false,
        images: false,
        upcoming: true,
        notebook: false,
        true_exploration: true,
        read_pages: false,
        stage_names: false,
        updates: false,
        news_read: Some("0.1.2".into()),
        asked: ["discord".into(), "from the future".into()].into(),
        announcements: false,
        closed_announcement: Some(71),
        keep_fights: 0,
        keep_fights_chosen: true,
        closed_expiry: Some(90),
        trails: false,
        sessions: false,
        count_shields: false,
        compact_buffs: true,
        show_walks: true,
        show_energy: false,
        show_auras: false,
        show_reactions: false,
        show_health: true,
        show_recharges: true,
        wonderland_timer: false,
        characters_by: Sort::Friendship,
        hidden_rarities: HiddenRarities::none(),
        export_folder: Some(r"D:\Genshin\fights".into()),
        rotation: Some("abc".into()),
        animations: false,
        tray: true,
        alerts: true,
        overlay: true,
        overlay_training: false,
        overlay_log: false,
        overlay_actions: Some(true),
        overlay_buffs: Some(false),
        overlay_buffs_anytime: false,
        overlay_buff_amounts: true,
        overlay_buff_ring: Ring::Time,
        overlay_pity: Some(false),
        overlay_radiance: Some(true),
        game_size: Some([3440, 1440]),
        overlay_map: false,
        overlay_layout: Layout {
            action: Layout::default().damage,
            fight_radar: Some(Layout::default().log),
            ..Layout::default()
        },
        listing: Listing {
            hidden: [Place::Elsewhere, Place::Theater].into(),
            hidden_enemies: [21010101].into(),
            shown_enemies: [26270301].into(),
            lengths: Lengths { from: 30, to: 120 },
        },
        overlay_chests: Chests {
            on: true,
            shape: Shape::Circle,
            range: 50,
            in_fights: true,
        },
        streaming: Streaming {
            on: true,
            port: 1234,
        },
        presence: Presence {
            first: vec![Piece::Team, Piece::Dps],
            second: Vec::new(),
            favorite: Some(10000114),
            stage: true,
            ..Presence::default()
        },
        map: map_filters(),
        tools: Tools {
            on: true,
            key: "abc".into(),
            ..Tools::default()
        },
        teyvat: Sending {
            on: true,
            chests: false,
            follow: true,
            live: true,
            parts: vec![Part::Weapons],
        },
    };
    let text = toml::to_string(&settings).unwrap();
    assert_eq!(toml::from_str::<Settings>(&text).unwrap(), settings);
}

#[test]
fn missing_and_older_fields_take_the_default() {
    assert_eq!(toml::from_str::<Settings>("").unwrap(), Settings::default());
    // Saved by 0.1.1, where it was the default.
    let old = toml::from_str::<Settings>("wonderland_timer = false").unwrap();
    assert!(old.wonderland_timer);
    // Up to 0.1.5, the names of the map could be turned off.
    let old = toml::from_str::<Settings>("[map]\nnames = false").unwrap();
    assert_eq!(old, Settings::default());
}

#[test]
fn tools_are_on_unless_they_were_turned_off() {
    let on = |text: &str| Settings::read(text).unwrap().tools.on;
    assert!(on(""));
    // Saved up to 0.1.6 by those who never used them.
    assert!(on("[tools]\non = false\nkey = \"\""));
    assert!(!on("[tools]\non = false\nkey = \"abc\""));
    assert!(on("[tools]\non = true\nkey = \"abc\""));
    let to_ask = |text: &str| Settings::read(text).unwrap().tools.by_default;
    assert!(to_ask("") && !to_ask("[tools]\non = true\nkey = \"abc\""));
}

#[test]
fn fights_never_expire_sooner_than_before() {
    let days = |text: &str| Settings::read(text).unwrap().keep_fights;
    // The old default, then the other choices of back then.
    assert_eq!(days("keep_fights = 30"), 90);
    for kept in [0, 7, 90, 365] {
        assert_eq!(days(&format!("keep_fights = {kept}")), kept);
    }
    assert_eq!(days("keep_fights = 30\nkeep_fights_chosen = true"), 30);
}

#[test]
fn keeps_what_the_old_name_saved() {
    let user = std::env::temp_dir().join(format!("aaru-{}", std::process::id()));
    let write = |folder: &str, text: &str| {
        fs::create_dir_all(user.join(folder)).unwrap();
        fs::write(user.join(folder).join("history.jsonl"), text).unwrap();
    };
    let read = || fs::read_to_string(user.join(FOLDER).join("history.jsonl")).unwrap();
    write(OLD_FOLDER, "old");
    adopt(&user).unwrap();
    assert_eq!(read(), "old");
    assert!(!user.join(OLD_FOLDER).exists());
    // Already taken over: nothing is overwritten.
    write(OLD_FOLDER, "other");
    adopt(&user).unwrap();
    assert_eq!(read(), "old");
    fs::remove_dir_all(&user).unwrap();
}

#[test]
fn mora_chests_are_off_until_turned_on() {
    let saved = "hidden = [\"common\"]\nopened = false";
    let mut chests: MapFilters = toml::from_str(saved).unwrap();
    assert!(!chests.shows_kind(Kind::Mora) && !chests.shows_kind(Kind::Common));
    assert!(chests.shows_kind(Kind::Exquisite) && !chests.opened);
    chests.turn_kind(Kind::Mora);
    chests.turn_kind(Kind::Common);
    assert!(chests.shows_kind(Kind::Mora) && chests.shows_kind(Kind::Common));
}

#[test]
fn teleport_points_are_on_until_turned_off() {
    let mut filters: MapFilters = toml::from_str("points = [32]").unwrap();
    assert!([2, 3, 154, 32].iter().all(|id| filters.shows_point(*id)));
    assert!(!filters.shows_point(33));
    filters.turn_point(3);
    filters.turn_point(32);
    assert!(![3, 32].iter().any(|id| filters.shows_point(*id)));
    filters.turn_point(3);
    assert!(filters.shows_point(3));
}

#[test]
fn the_last_actions_do_not_appear_by_themselves() {
    // As 0.1.3 left it for someone who never wanted the overlay.
    let mut settings: Settings = toml::from_str("overlay = false\noverlay_log = true").unwrap();
    assert!(!settings.shows_actions(settings.overlay) && !settings.over_game());
    assert!(settings.shows_actions(true));
    settings.overlay_actions = Some(true);
    assert!(settings.shows_actions(settings.overlay) && settings.over_game());
    // Turned off back then, with the DPS on.
    let settings: Settings = toml::from_str("overlay = true\noverlay_log = false").unwrap();
    assert!(!settings.shows_actions(settings.overlay));
}

#[test]
fn puzzles_are_turned_together_or_one_by_one() {
    // Saved before the kinds were apart.
    let mut filters: MapFilters = toml::from_str("puzzles = false").unwrap();
    assert!(!filters.shows_puzzle(18));
    filters.turn_puzzle(18);
    assert!(filters.shows_puzzle(18) && filters.picks_puzzle(18));
    assert!(!filters.shows_puzzle(64));
    filters.turn_puzzles(true);
    assert!(filters.shows_puzzle(18) && !filters.picks_puzzle(18));
    filters.turn_puzzle(64);
    assert!(!filters.shows_puzzle(64));
}

#[test]
fn hiding_a_whole_category_keeps_what_was_chosen_in_it() {
    let mut filters = MapFilters::default();
    filters.turn_puzzle(64);
    let chosen = filters.clone();
    filters.turn_puzzles(false);
    assert!(![18, 64].iter().any(|kind| filters.shows_puzzle(*kind)));
    filters.turn_puzzles(true);
    assert_eq!(filters, chosen);

    // Teleport points, on by default, and others.
    let group = [2, 3, 32, 33];
    filters.turn_point(3);
    filters.turn_point(32);
    filters.turn_point(500);
    let chosen = filters.clone();
    filters.turn_points(&group);
    assert!(!group.iter().any(|label| filters.shows_point(*label)));
    assert!(filters.shows_point(500));
    filters.turn_points(&group);
    assert_eq!(filters, chosen);
    // Nothing was hidden there.
    filters.turn_points(&[700]);
    assert_eq!(filters, chosen);
}

#[test]
fn the_challenges_of_the_game_stay_when_the_other_puzzles_are_off() {
    let shows = |saved: &str| {
        let map = Settings::read(&format!("[map]\n{saved}")).unwrap().map;
        [18, 64, 77].map(|kind| map.shows_puzzle(kind))
    };
    assert_eq!(
        shows("challenges = true\npuzzles = false"),
        [true, true, false]
    );
    assert_eq!(shows("challenges = false\npuzzles = false"), [false; 3]);
    assert_eq!(shows("challenges = false\npuzzles = true"), [true; 3]);
}
