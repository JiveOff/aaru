//! All the application's text, in each language. A text missing from one
//! language breaks the build.

use aaru_core::buffs;
use aaru_core::client::Newer;
use aaru_core::combat::Element;
use aaru_core::gear::{self, Stat};
use aaru_core::lang::Lang;
use aaru_core::materials::Kind;
use aaru_core::origins::Origin;
use aaru_core::reactions::Reaction;
use aaru_core::wishes::Banner;
use chrono::{Datelike, NaiveDate};

use crate::overlay::AVAILABLE;
use crate::presence::{Picture, Piece};

pub struct Text {
    lang: Lang,
    pub live: &'static str,
    pub presence: &'static str,
    pub settings: &'static str,
    pub account: &'static str,
    pub no_fight: &'static str,
    pub all_fights: &'static str,
    pub search_fights: &'static str,
    pub all_characters: &'static str,
    pub everywhere: &'static str,
    pub elsewhere: &'static str,
    pub pinned_fights: &'static str,
    pub deleted_fights: &'static str,
    pub pin: &'static str,
    pub unpin: &'static str,
    pub delete: &'static str,
    pub restore: &'static str,
    pub undo: &'static str,
    pub fight_deleted: &'static str,
    pub fight_deleted_detail: &'static str,
    pub totals_only: &'static str,
    pub fight: &'static str,
    pub new_fight: &'static str,
    pub coop: &'static str,
    pub buffs: &'static str,
    pub unknown_buff: &'static str,
    /// About a hit.
    pub no_buff: &'static str,
    pub artifact_set: &'static str,
    pub all_elements: &'static str,
    pub resistance: &'static str,
    pub ignored_def: &'static str,
    pub attack_speed: &'static str,
    pub unknown_reaction: &'static str,
    pub self_inflicted: &'static str,
    pub absorbed: &'static str,
    pub on_shield: &'static str,
    pub in_dps: &'static str,
    pub not_in_dps: &'static str,
    pub reactions: &'static str,
    pub unknown_target: &'static str,
    pub team: &'static str,
    pub characters: &'static str,
    pub name: &'static str,
    pub damage: &'static str,
    pub dps: &'static str,
    /// How the DPS is counted.
    first_to_last: &'static str,
    on_timer: &'static str,
    pub share: &'static str,
    pub hits: &'static str,
    pub crits: &'static str,
    pub best: &'static str,
    pub enemies: &'static str,
    pub resistances: &'static str,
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
    pub discord_connected: &'static str,
    pub discord_searching: &'static str,
    pub discord_off: &'static str,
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
    pub healing_received: &'static str,
    pub at_most: &'static str,
    pub flat_damage: &'static str,
    pub off_field: &'static str,
    /// Normal, charged, plunging, skill, burst.
    pub attacks: [&'static str; 5],
    pub empty_slots: [&'static str; 5],
    pub overview: &'static str,
    pub artifacts: &'static str,
    pub achievements: &'static str,
    pub welcome: &'static str,
    pub first_welcome: &'static str,
    pub hello: &'static str,
    pub hello_detail: &'static str,
    pub enter: &'static str,
    pub ask_discord: &'static str,
    pub ask_discord_detail: &'static str,
    pub discord_yes: &'static str,
    pub ask_overlay: &'static str,
    pub ask_overlay_detail: &'static str,
    pub overlay_yes: &'static str,
    pub not_now: &'static str,
    pub change_later: &'static str,
    /// What Discord writes before the name of the game.
    pub discord_playing: &'static str,
    pub traveler: &'static str,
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
    pub copy_uiaf: &'static str,
    pub rewards_unknown: &'static str,
    pub export_account: &'static str,
    pub export_detail: &'static str,
    pub materials: &'static str,
    pub copy_good: &'static str,
    pub save_good: &'static str,
    pub save_as_file: &'static str,
    pub whole_account: &'static str,
    pub only_characters: &'static str,
    pub only_artifacts: &'static str,
    pub only_inventory: &'static str,
    pub fights_today: &'static str,
    pub best_hit_today: &'static str,
    pub copied: &'static str,
    pub search_sets: &'static str,
    pub search_achievements: &'static str,
    pub equipped: &'static str,
    pub best_crit_value: &'static str,
    pub crit_value: &'static str,
    pub over_30: &'static str,
    pub unequipped: &'static str,
    pub filter: &'static str,
    pub main_stat: &'static str,
    pub sort_by: &'static str,
    pub current_team: &'static str,
    pub everyone_else: &'static str,
    pub browse_saved: &'static str,
    pub which_account: &'static str,
    pub older_data: &'static str,
    pub back: &'static str,
    pub loading_profile: &'static str,
    pub nothing_here: &'static str,
    pub achievements_empty: &'static str,
    pub artifacts_empty: &'static str,
    pub inventory: &'static str,
    pub inventory_empty: &'static str,
    pub all_items: &'static str,
    pub search_items: &'static str,
    pub weapons: &'static str,
    pub ascension: &'static str,
    pub bag: &'static str,
    pub to_do: &'static str,
    pub goals_empty: &'static str,
    pub goals_empty_detail: &'static str,
    pub goal: &'static str,
    pub set_goal: &'static str,
    pub remove_goal: &'static str,
    pub goal_reached: &'static str,
    pub can_be_raised: &'static str,
    pub move_up: &'static str,
    pub move_down: &'static str,
    pub talents: &'static str,
    pub talents_and_constellations: &'static str,
    pub asking_talents: &'static str,
    pub no_talents: &'static str,
    pub try_again: &'static str,
    pub unreleased: &'static str,
    pub unreleased_detail: &'static str,
    pub upcoming: &'static str,
    pub asking_upcoming: &'static str,
    pub no_upcoming: &'static str,
    pub game_version: &'static str,
    pub may_change: &'static str,
    pub weapon: &'static str,
    pub character_exp: &'static str,
    pub weapon_exp: &'static str,
    pub add_character: &'static str,
    pub close: &'static str,
    pub edit_goal: &'static str,
    pub filled_by_game: &'static str,
    pub of: &'static str,
    pub best_here: &'static str,
    pub tries: &'static str,
    pub no_try: &'static str,
    pub unknown_place: &'static str,
    pub general: &'static str,
    pub images: &'static str,
    pub images_detail: &'static str,
    pub updates: &'static str,
    pub updates_detail: &'static str,
    pub announcements: &'static str,
    pub announcements_detail: &'static str,
    pub read_more: &'static str,
    pub hide_notice: &'static str,
    pub show_notice: &'static str,
    /// Followed by a version.
    pub update_ready: &'static str,
    /// A build that does not come from the release workflow.
    pub unofficial: &'static str,
    pub updating: &'static str,
    pub updating_detail: &'static str,
    pub update_done: &'static str,
    pub update_done_detail: &'static str,
    pub update_failed: &'static str,
    pub update_failed_detail: &'static str,
    pub update_refused: &'static str,
    pub update_refused_detail: &'static str,
    /// Of the versions installed by an update.
    pub whats_new: &'static str,
    pub release_notes: &'static str,
    pub count_shields: &'static str,
    pub count_shields_detail: &'static str,
    pub wonderland_timer: &'static str,
    pub wonderland_timer_detail: &'static str,
    pub keep_fights: &'static str,
    pub keep_fights_detail: &'static str,
    pub license: &'static str,
    pub rights: &'static str,
    pub tools: &'static str,
    pub open_to_tools: &'static str,
    pub open_to_tools_detail: &'static str,
    pub address: &'static str,
    pub address_detail: &'static str,
    pub copy_address: &'static str,
    pub copy_command: &'static str,
    pub missing_right: &'static str,
    pub allow_title: &'static str,
    pub allow_detail: &'static str,
    pub allow: &'static str,
    pub allowing: &'static str,
    pub new_key: &'static str,
    pub events: &'static str,
    pub events_detail: &'static str,
    pub events_fight: &'static str,
    pub events_game: &'static str,
    pub live_events: &'static str,
    pub buff_over: &'static str,
    pub pause: &'static str,
    pub resume: &'static str,
    pub no_event_yet: &'static str,
    pub no_event_chosen: &'static str,
    pub example: &'static str,
    pub documentation: &'static str,
    pub schema: &'static str,
    pub example_page: &'static str,
    pub danger_zone: &'static str,
    pub change_key: &'static str,
    pub change_key_detail: &'static str,
    pub keyless: &'static str,
    pub keyless_detail: &'static str,
    pub credits: &'static str,
    pub credits_detail: &'static str,
    pub credits_game: &'static str,
    pub credits_data: &'static str,
    pub credits_tools: &'static str,
    pub credits_libraries: &'static str,
    pub credits_more: &'static str,
    pub packets: &'static str,
    pub packets_detail: &'static str,
    pub tools_failed: &'static str,
    pub introduction: &'static str,
    pub introduction_detail: &'static str,
    pub introduction_again: &'static str,
    pub diagnostics: &'static str,
    pub diagnostics_detail: &'static str,
    pub copy_diagnostics: &'static str,
    pub animations: &'static str,
    pub animations_detail: &'static str,
    pub overlay_tab: &'static str,
    pub overlay: &'static str,
    pub overlay_detail: &'static str,
    #[cfg(target_os = "linux")]
    pub overlay_restart: &'static str,
    pub overlay_training: &'static str,
    pub overlay_training_detail: &'static str,
    pub overlay_log: &'static str,
    pub overlay_log_detail: &'static str,
    pub placement: &'static str,
    pub placement_detail: &'static str,
    pub placement_reset: &'static str,
    pub when_ready: &'static str,
    pub step_in: &'static str,
    pub step_late: &'static str,
    pub hold: &'static str,
    pub show_on_discord: &'static str,
    pub preview: &'static str,
    pub first_line: &'static str,
    pub second_line: &'static str,
    pub lines_detail: &'static str,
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
    pub export_fight: &'static str,
    pub export_failed: &'static str,
    pub exported: &'static str,
    pub with_gear: &'static str,
    pub gcsim_unknown: &'static str,
    pub dodges: &'static str,
    pub away: &'static str,
    pub training: &'static str,
    pub search_rotations: &'static str,
    pub training_pick: &'static str,
    pub training_how: &'static str,
    pub other_team: &'static str,
    pub simulated_dps: &'static str,
    pub simulated_gear: &'static str,
    pub your_dps: &'static str,
    pub steps_played: &'static str,
    pub loop_time: &'static str,
    pub no_loop: &'static str,
    pub rotation_by: &'static str,
    pub now: &'static str,
    pub then: &'static str,
    pub rotation_done: &'static str,
    pub notation: &'static str,
    pub training_review: &'static str,
    pub training_none: &'static str,
    pub training_idle: &'static str,
    pub training_start: &'static str,
    pub training_stop: &'static str,
    pub training_perfect: &'static str,
    pub expected: &'static str,
    pub played: &'static str,
    pub step: &'static str,
    pub late_by: &'static str,
    pub short_string: &'static str,
    pub skipped: &'static str,
    pub unseen_attack: &'static str,
    pub extra_steps: &'static str,
    pub wishes: &'static str,
    pub all_wishes: &'static str,
    pub wishes_empty: &'static str,
    pub wishes_how: &'static str,
    pub search_wishes: &'static str,
    pub banner_character: &'static str,
    pub banner_weapon: &'static str,
    pub banner_chronicled: &'static str,
    pub banner_standard: &'static str,
    pub banner_beginner: &'static str,
    pub read_wishes: &'static str,
    pub copy_link: &'static str,
    pub import: &'static str,
    pub export: &'static str,
    pub reading_wishes: &'static str,
    pub no_new_wish: &'static str,
    pub wishes_added: &'static str,
    pub wishes_exported: &'static str,
    pub wishes_left_out: &'static str,
    pub wish_not_ready: &'static str,
    pub wishes_no_game: &'static str,
    pub wishes_no_link: &'static str,
    pub wishes_expired: &'static str,
    pub wishes_offline: &'static str,
    pub wishes_too_fast: &'static str,
    pub wishes_refused: &'static str,
    pub wishes_none: &'static str,
    pub wishes_unreadable: &'static str,
    pub wishes_not_saved: &'static str,
    pub since_five: &'static str,
    pub since_four: &'static str,
    pub odds_won: &'static str,
    pub luck_won: &'static str,
    pub luck_lost: &'static str,
    pub luck_guaranteed: &'static str,
    pub average_pity: &'static str,
    pub total: &'static str,
    pub unknown_item: &'static str,
}

static ENGLISH: Text = Text {
    lang: Lang::English,
    live: "Current fight",
    presence: "Discord presence",
    settings: "Settings",
    account: "Account",
    no_fight: "No fights yet",
    all_fights: "All fights",
    search_fights: "Search enemies or characters",
    all_characters: "All characters",
    everywhere: "Everywhere",
    elsewhere: "Open world and others",
    pinned_fights: "Pinned",
    deleted_fights: "Deleted",
    pin: "Pin: its details are never cleaned up",
    unpin: "Unpin",
    delete: "Delete",
    restore: "Restore",
    undo: "Undo",
    fight_deleted: "Fight deleted",
    fight_deleted_detail: "It can be restored for 30 days.",
    totals_only: "Only the totals of this fight are left: its details were deleted, or it dates from before Aaru kept them.",
    fight: "Fight",
    new_fight: "New fight",
    coop: "co-op",
    buffs: "Buffs and debuffs",
    unknown_buff: "Unknown effect",
    no_buff: "Nothing active",
    artifact_set: "Set",
    all_elements: "Elemental DMG",
    resistance: "RES",
    ignored_def: "DEF ignored",
    attack_speed: "ATK SPD",
    unknown_reaction: "Unknown reaction",
    self_inflicted: "Self-inflicted",
    absorbed: "Absorbed by shields",
    on_shield: "shield",
    in_dps: "included in DPS",
    not_in_dps: "not in DPS",
    reactions: "Reactions and environment",
    unknown_target: "Unknown target",
    team: "Team",
    characters: "Characters",
    name: "Name",
    damage: "Damage",
    dps: "DPS",
    first_to_last: "from first to last hit",
    on_timer: "on the stage's timer",
    share: "Share",
    hits: "Hits",
    crits: "Crit rate",
    best: "Best",
    enemies: "Enemies",
    resistances: "Resistances",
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
    opened_detail: "Go through the door to enter the game. If you are already playing, close Genshin and start it again.",
    connecting: "Connecting",
    connecting_detail: "The game is connecting…",
    login_missed: "Genshin was already running",
    login_missed_detail: "Aaru has to be open before you go through the door.",
    key_lost: "Session unreadable",
    key_lost_detail: "Aaru cannot decrypt this game session. It happens now and then.",
    restart_game: "Restart the game",
    restart_steps: [
        "Close Genshin completely",
        "Keep Aaru open",
        "Start Genshin again and go through the door",
    ],
    failed: "Capture unavailable",
    failed_detail: if cfg!(target_os = "linux") {
        "Follow the message below, open Aaru again, then start the game."
    } else {
        "Open Aaru again, accept the administrator rights, then start the game."
    },
    playing: "Game connected",
    replay: "Recording",
    discord_connected: "Discord connected",
    discord_searching: "Discord not found. Aaru connects as soon as it opens.",
    discord_off: "Not shown on Discord",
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
    healing_received: "Healing received",
    at_most: "(max)",
    flat_damage: "Flat DMG",
    off_field: "off field",
    attacks: ["Normal", "Charged", "Plunging", "Skill", "Burst"],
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
    first_welcome: "Welcome",
    hello: "Welcome to Aaru",
    hello_detail: "Aaru reads what Genshin Impact receives from the network. It changes nothing in the game.",
    enter: "Click to enter",
    ask_discord: "Show your game on Discord?",
    ask_discord_detail: "Your friends see your region, your area and the character you play. For that, Aaru only talks to the Discord app on this PC.",
    discord_yes: "Yes, show where I am",
    ask_overlay: "Show your damage over the game?",
    ask_overlay_detail: "Your team's DPS appears on top of Genshin during fights, and your clicks go through it. The game must be windowed or borderless.",
    overlay_yes: "Yes, show my DPS",
    not_now: "Not now",
    change_later: "You can change your mind in the settings.",
    discord_playing: "Playing",
    traveler: "Traveler",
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
    copy_uiaf: "Copy as UIAF",
    rewards_unknown: "Claimed rewards are not known, so they are missing from the UIAF copy: go to Teyvat in game.",
    export_account: "Export the account",
    export_detail: "In the GOOD format, for Genshin Optimizer and similar tools.",
    materials: "Materials",
    copy_good: "Copy as GOOD",
    save_good: "Save as GOOD",
    save_as_file: "Save as a file",
    whole_account: "Whole account",
    only_characters: "Characters only",
    only_artifacts: "Artifacts only",
    only_inventory: "Weapons and materials only",
    fights_today: "Fights today",
    best_hit_today: "Best hit today",
    copied: "Copied",
    search_sets: "Search sets",
    search_achievements: "Search achievements",
    equipped: "Equipped",
    best_crit_value: "Best crit value",
    crit_value: "Crit value",
    over_30: "Crit value over 30",
    unequipped: "Unequipped",
    filter: "Show",
    main_stat: "Main stat",
    sort_by: "Sort by",
    current_team: "Current team",
    everyone_else: "Everyone else",
    browse_saved: "Browse saved data",
    which_account: "Which account?",
    older_data: "Saved before accounts were separate",
    back: "Back",
    loading_profile: "Loading your profile",
    nothing_here: "Nothing here.",
    achievements_empty: "No achievements yet",
    artifacts_empty: "No artifacts yet",
    inventory: "Inventory",
    inventory_empty: "Nothing in the bag yet",
    all_items: "Everything",
    search_items: "Search items",
    weapons: "Weapons",
    ascension: "Ascension",
    bag: "Bag",
    to_do: "To do",
    goals_empty: "Nothing to do yet",
    goals_empty_detail: "Add a character here, or set a goal on their page.",
    goal: "Goal",
    set_goal: "Set a goal",
    remove_goal: "Remove the goal",
    goal_reached: "Reached",
    can_be_raised: "Ready to raise",
    move_up: "Higher priority",
    move_down: "Lower priority",
    talents: "Talents",
    talents_and_constellations: "Talents and constellations",
    asking_talents: "Asking gi.yatta.moe…",
    no_talents: "gi.yatta.moe did not answer.",
    try_again: "Try again",
    unreleased: "Unreleased content",
    unreleased_detail: "Characters of the next version, asked to api.lunaris.moe, another fan site. Everything may change before release, and nothing is kept.",
    upcoming: "Upcoming",
    asking_upcoming: "Asking api.lunaris.moe…",
    no_upcoming: "api.lunaris.moe did not answer.",
    game_version: "Version",
    may_change: "At level 10. May change before release.",
    weapon: "Weapon",
    character_exp: "Character EXP",
    weapon_exp: "Weapon EXP",
    add_character: "Add a character",
    close: "Close",
    edit_goal: "Change the goal",
    filled_by_game: "They appear when the game connects.",
    of: "of",
    best_here: "Your best here",
    tries: "tries",
    no_try: "Not fought yet",
    general: "General",
    images: "Game images and descriptions",
    images_detail: "Asked to gi.yatta.moe, a fan site, when they are shown. Images are kept, descriptions are not.",
    updates: "Look for updates",
    updates_detail: "Asks GitHub for the latest version, at launch then once a day, and for what is new after an update. Installed only when you click the orange dot at the bottom left.",
    announcements: "Show announcements",
    announcements_detail: "News about Aaru, for example when a new version of the game breaks something. Asked to GitHub at launch, then every hour.",
    read_more: "Read more",
    hide_notice: "Hide the announcement",
    show_notice: "Show the announcement",
    update_ready: "Click to install version",
    unofficial: "Unofficial build",
    updating: "Updating…",
    updating_detail: "Downloads the new version and checks its signature.",
    update_done: "Restart to update",
    update_done_detail: "Close Genshin, then click. Otherwise, the new version is used the next time Aaru starts.",
    update_failed: "Update failed",
    update_failed_detail: "The new version could not be downloaded, checked or installed. Click to open its page.",
    update_refused: "Update refused",
    update_refused_detail: "Nothing proves that this version comes from Aaru's author, so it was not installed. Do not install it by hand either.",
    whats_new: "What's new in Aaru",
    release_notes: "Release notes",
    count_shields: "Count shields in DPS",
    count_shields_detail: "What enemies' shields absorb is added to the damage and the DPS everywhere. A shield breaking stays apart.",
    wonderland_timer: "Follow the Miliastra's timer",
    wonderland_timer_detail: "In the Miliastra Wonderland's DPS tests that Aaru knows (24801105423 and 29090551272), the DPS uses the timer shown in the game. Everywhere else, it goes from the first to the last hit.",
    keep_fights: "Keep fight details",
    keep_fights_detail: "Older details are deleted when Aaru starts, except for pinned fights. The totals always stay.",
    license: "Aaru © 2026 Antoine (JiveOff) is free software under the GNU GPL, version 3 or later, with no warranty. Its source code and license: github.com/JiveOff/aaru",
    rights: "Aaru is a free fan project, not affiliated with HoYoverse. Genshin Impact, its images and its texts belong to HoYoverse. © All rights reserved by miHoYo. Other properties belong to their respective owners.",
    tools: "Tools",
    open_to_tools: "Open Aaru to other tools",
    open_to_tools_detail: "Overlays, web pages and scripts on this PC can follow your game live.",
    address: "WebSocket address",
    address_detail: "A tool that has this address can receive everything. Your UID and nickname never go out.",
    copy_address: "Copy",
    copy_command: "Copy the command",
    allow_title: "One permission to give",
    allow_detail: "Aaru needs the right to read the network, to be given once for each version. Linux asks for your password, then Aaru opens again.",
    allow: "Allow",
    allowing: "Waiting for your password…",
    missing_right: "Your system could not ask for the password. Run this in a terminal, then open Aaru again:",
    new_key: "New key",
    events: "Events",
    events_detail: "Tick what you want to follow live: the example adapts. Tools choose their own.",
    events_fight: "Fight",
    events_game: "Game",
    live_events: "Live",
    buff_over: "over",
    pause: "Pause",
    resume: "Resume",
    no_event_yet: "Nothing yet: events appear here as you play.",
    no_event_chosen: "Tick at least one event.",
    example: "Example",
    documentation: "Documentation",
    schema: "Protobuf schema",
    example_page: "Example page",
    danger_zone: "Danger zone",
    change_key: "Change the key",
    change_key_detail: "Disconnects every tool: they will need the new address.",
    keyless: "Do without the key",
    keyless_detail: "Any program on this PC will be able to follow your game. Web pages still need the key.",
    credits: "Acknowledgements",
    credits_detail: "Aaru stands on these projects and the people behind them. Thank you! None of them is a partner of Aaru or endorses it.",
    credits_game: "Reading the game",
    credits_data: "Data and images",
    credits_tools: "Tools and formats",
    credits_libraries: "Building the application",
    credits_more: "And all the libraries that these ones rely on.",
    packets: "Debug mode",
    packets_detail: "Also gives the game's packets, with your account's data. Turn it off when you are done.",
    tools_failed: "The WebSocket could not start",
    introduction: "Introduction",
    introduction_detail: if AVAILABLE {
        "The first screens and their two questions. Your data stays, your answers replace these two settings."
    } else {
        "The first screens and their question. Your data stays, your answer replaces this setting."
    },
    introduction_again: "Play again",
    diagnostics: "Diagnostic information",
    diagnostics_detail: "For a GitHub issue: versions, system, graphics card, and counts of what was read. Nothing about your account.",
    copy_diagnostics: "Copy the diagnostic information",
    animations: "Animations",
    animations_detail: if AVAILABLE {
        "When opening Aaru, when changing pages and in the overlay."
    } else {
        "When opening Aaru and when changing pages."
    },
    overlay_tab: "Overlay",
    overlay: "Overlay on the game",
    overlay_detail: "DPS, damage and team. The game must be windowed or borderless.",
    #[cfg(target_os = "linux")]
    overlay_restart: "On this desktop, it shows once Aaru has been closed and opened again, before Genshin.",
    overlay_training: "Next action in the overlay",
    overlay_training_detail: "During a training, with the rotation's team.",
    overlay_log: "Last actions in the overlay",
    overlay_log_detail: "Written as on KeqingMains: E, hE when held, Q, N3C…",
    placement: "Position on the screen",
    placement_detail: "Drag an element: it snaps to the edges, the center and the other ones. Hold Shift to place it freely.",
    placement_reset: "Reset",
    when_ready: "When you're ready",
    step_in: "In",
    step_late: "Late by",
    hold: "hold",
    show_on_discord: "Show my game on Discord",
    preview: "Preview",
    first_line: "First line",
    second_line: "Second line",
    lines_detail: "Click to add or remove. Drag to reorder, or to move to the other line.",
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
    export_fight: "Export",
    export_failed: "Export failed",
    exported: "Exported",
    with_gear: "With gear",
    gcsim_unknown: "gcsim does not know yet:",
    dodges: "Dashes",
    away: "Away from enemies",
    training: "Training",
    search_rotations: "Search characters",
    training_pick: "Pick a rotation",
    training_how: "The list starts with your current team, then the teams you can build. Type one or more characters to narrow it down.",
    other_team: "Your current team is not the one of this rotation.",
    simulated_dps: "Simulated DPS",
    simulated_gear: "with the author's gear",
    your_dps: "Your DPS",
    steps_played: "Steps played",
    loop_time: "Loop",
    no_loop: "no fixed loop",
    rotation_by: "By",
    now: "Now",
    then: "Then",
    rotation_done: "Rotation complete",
    notation: "N3: three attacks · C: charged or aimed · P: plunge · D: dash · J: jump · hE: hold E",
    training_review: "Last fight",
    training_idle: "Start the training to follow the rotation in game and get a review of your fight.",
    training_start: "Start training",
    training_stop: "Stop",
    training_none: "Your next fight with this team will be reviewed here.",
    training_perfect: "Nothing to say, clean rotation.",
    expected: "Expected",
    played: "Played",
    step: "Step",
    late_by: "Late by",
    short_string: "String cut short:",
    skipped: "Skipped",
    unseen_attack: "Attack not seen: skipped, or it hit nothing",
    extra_steps: "Not in the rotation:",
    wishes: "Wishes",
    all_wishes: "All wishes",
    wishes_empty: "No wishes yet",
    wishes_how: "Open the wish history in game, then click Update. New wishes then appear as you make them. The game only keeps recent wishes: import a file for the older ones.",
    search_wishes: "Search wishes",
    banner_character: "Character event",
    banner_weapon: "Weapon event",
    banner_chronicled: "Chronicled",
    banner_standard: "Standard",
    banner_beginner: "Beginners'",
    read_wishes: "Update",
    copy_link: "Copy link",
    import: "Import",
    export: "Export",
    reading_wishes: "Reading your wishes…",
    no_new_wish: "No new wishes.",
    wishes_added: "New wishes:",
    wishes_exported: "File saved.",
    wishes_left_out: "Left out, unknown item or wish to update first:",
    wish_not_ready: "Not exportable yet",
    wishes_no_game: if cfg!(target_os = "linux") {
        "Genshin Impact was not found. Start the game, then try again."
    } else {
        "Genshin Impact was not found on this computer."
    },
    wishes_no_link: "Open the wish history in game, then try again.",
    wishes_expired: "The link has expired. Open the wish history in game again, then try again.",
    wishes_offline: "The game's servers cannot be reached.",
    wishes_too_fast: "The game's servers ask to slow down. Try again in a few minutes.",
    wishes_refused: "The game's servers gave an unexpected answer.",
    wishes_none: "The game has no recent wishes for this account.",
    wishes_unreadable: "This file is not a readable wish history. UIGF (StarDB) and paimon.moe JSON files are supported.",
    wishes_not_saved: "The file could not be written.",
    since_five: "Since last 5★",
    since_four: "Since last 4★",
    odds_won: "won",
    luck_won: "Won",
    luck_lost: "Lost",
    luck_guaranteed: "Guaranteed",
    average_pity: "Average per 5★",
    total: "Total",
    unknown_item: "Unknown item",
};

static FRENCH: Text = Text {
    lang: Lang::French,
    live: "Combat en cours",
    presence: "Présence Discord",
    settings: "Réglages",
    account: "Compte",
    no_fight: "Aucun combat",
    all_fights: "Tous les combats",
    search_fights: "Chercher ennemis ou persos",
    all_characters: "Tous les persos",
    everywhere: "Partout",
    elsewhere: "Monde ouvert et autres",
    pinned_fights: "Épinglés",
    deleted_fights: "Supprimés",
    pin: "Épingler : son détail ne sera jamais effacé",
    unpin: "Désépingler",
    delete: "Supprimer",
    restore: "Restaurer",
    undo: "Annuler",
    fight_deleted: "Combat supprimé",
    fight_deleted_detail: "Tu peux le restaurer pendant 30 jours.",
    totals_only: "Il ne reste que les totaux de ce combat : son détail a été supprimé, ou il date d'avant qu'Aaru ne le garde.",
    fight: "Combat",
    new_fight: "Nouveau combat",
    coop: "coop",
    buffs: "Buffs et debuffs",
    unknown_buff: "Effet inconnu",
    no_buff: "Rien d'actif",
    artifact_set: "Set",
    all_elements: "DGT élémentaires",
    resistance: "RÉS",
    ignored_def: "DÉF ignorée",
    attack_speed: "Vitesse d'ATQ",
    unknown_reaction: "Réaction inconnue",
    self_inflicted: "Auto-infligés",
    absorbed: "Absorbés par les boucliers",
    on_shield: "bouclier",
    in_dps: "comptés dans le DPS",
    not_in_dps: "hors DPS",
    reactions: "Réactions et environnement",
    unknown_target: "Cible inconnue",
    team: "Équipe",
    characters: "Personnages",
    name: "Nom",
    damage: "Dégâts",
    dps: "DPS",
    first_to_last: "du premier au dernier coup",
    on_timer: "sur le chrono du stage",
    share: "Part",
    hits: "Coups",
    crits: "Critiques",
    best: "Meilleur",
    enemies: "Ennemis",
    resistances: "Résistances",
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
    opened_detail: "Passe la porte pour entrer dans le jeu. Si tu es déjà en train de jouer, ferme Genshin et relance-le.",
    connecting: "Connexion",
    connecting_detail: "Le jeu se connecte…",
    login_missed: "Genshin tournait déjà",
    login_missed_detail: "Pour lire la partie, Aaru doit être ouvert avant que tu passes la porte.",
    key_lost: "Session illisible",
    key_lost_detail: "Aaru n'arrive pas à déchiffrer cette session de jeu. Ça arrive de temps en temps.",
    restart_game: "Relance le jeu",
    restart_steps: [
        "Ferme complètement Genshin",
        "Laisse Aaru ouvert",
        "Relance Genshin et passe la porte",
    ],
    failed: "Capture impossible",
    failed_detail: if cfg!(target_os = "linux") {
        "Suis le message ci-dessous, rouvre Aaru, puis lance le jeu."
    } else {
        "Rouvre Aaru, accepte les droits administrateur, puis lance le jeu."
    },
    playing: "Jeu connecté",
    replay: "Relecture",
    discord_connected: "Discord connecté",
    discord_searching: "Discord introuvable. Aaru se connecte dès qu'il s'ouvre.",
    discord_off: "Rien n'est affiché sur Discord",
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
    healing_received: "Soins reçus",
    at_most: "(max.)",
    flat_damage: "Dégâts plats",
    off_field: "hors terrain",
    attacks: [
        "Normales",
        "Chargées",
        "Plongeantes",
        "Compétence",
        "Déchaînement",
    ],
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
    first_welcome: "Bienvenue",
    hello: "Bienvenue dans Aaru",
    hello_detail: "Aaru lit ce que Genshin Impact reçoit du réseau. Il ne modifie rien dans le jeu.",
    enter: "Clique pour entrer",
    ask_discord: "Afficher ton jeu sur Discord ?",
    ask_discord_detail: "Tes amis voient ta région, ta zone et le personnage que tu joues. Pour ça, Aaru ne parle qu'à l'application Discord de ce PC.",
    discord_yes: "Oui, montre où je suis",
    ask_overlay: "Afficher tes dégâts sur le jeu ?",
    ask_overlay_detail: "Le DPS de l'équipe s'affiche par-dessus Genshin pendant les combats, et tes clics passent au travers. Le jeu doit être en fenêtré, avec ou sans bordure.",
    overlay_yes: "Oui, affiche mon DPS",
    not_now: "Pas maintenant",
    change_later: "Tu pourras changer d'avis dans les réglages.",
    discord_playing: "Joue à",
    traveler: "Voyageur",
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
    copy_uiaf: "Copier en UIAF",
    rewards_unknown: "Récompenses récupérées inconnues, donc absentes de la copie UIAF : passe en Teyvat dans le jeu.",
    export_account: "Exporter le compte",
    export_detail: "Au format GOOD, pour Genshin Optimizer et les outils similaires.",
    materials: "Matériaux",
    copy_good: "Copier en GOOD",
    save_good: "Enregistrer en GOOD",
    save_as_file: "Enregistrer un fichier",
    whole_account: "Tout le compte",
    only_characters: "Seulement les persos",
    only_artifacts: "Seulement les artéfacts",
    only_inventory: "Seulement les armes et matériaux",
    fights_today: "Combats du jour",
    best_hit_today: "Meilleur coup du jour",
    copied: "Copié",
    search_sets: "Chercher un ensemble",
    search_achievements: "Chercher un succès",
    equipped: "Équipés",
    best_crit_value: "Meilleure valeur crit",
    crit_value: "Valeur crit",
    over_30: "Valeur crit > 30",
    unequipped: "Non équipés",
    filter: "Afficher",
    main_stat: "Stat princ.",
    sort_by: "Trier par",
    current_team: "Équipe actuelle",
    everyone_else: "Les autres",
    browse_saved: "Voir mes données enregistrées",
    which_account: "Quel compte ?",
    older_data: "D'avant la séparation par compte",
    back: "Retour",
    loading_profile: "Chargement de ton profil",
    nothing_here: "Rien ici.",
    achievements_empty: "Aucun succès pour l'instant",
    artifacts_empty: "Aucun artéfact pour l'instant",
    inventory: "Inventaire",
    inventory_empty: "Rien dans le sac pour l'instant",
    all_items: "Tout l'inventaire",
    search_items: "Chercher un objet",
    weapons: "Armes",
    ascension: "Élévation",
    bag: "Sac",
    to_do: "À faire",
    goals_empty: "Rien à faire pour l'instant",
    goals_empty_detail: "Ajoute un perso ici, ou fixe un objectif sur sa fiche.",
    goal: "Objectif",
    set_goal: "Fixer un objectif",
    remove_goal: "Retirer l'objectif",
    goal_reached: "Atteint",
    can_be_raised: "Prêt à monter",
    move_up: "Plus prioritaire",
    move_down: "Moins prioritaire",
    talents: "Aptitudes",
    talents_and_constellations: "Aptitudes et constellations",
    asking_talents: "Demande à gi.yatta.moe…",
    no_talents: "gi.yatta.moe n'a pas répondu.",
    try_again: "Réessayer",
    unreleased: "Contenu non sorti",
    unreleased_detail: "Les persos de la prochaine version, demandés à api.lunaris.moe, un autre site de fans. Tout peut changer avant la sortie, et rien n'est gardé.",
    upcoming: "À venir",
    asking_upcoming: "Demande à api.lunaris.moe…",
    no_upcoming: "api.lunaris.moe n'a pas répondu.",
    game_version: "Version",
    may_change: "Au niveau 10. Peut changer avant la sortie.",
    weapon: "Arme",
    character_exp: "EXP de personnage",
    weapon_exp: "EXP d'arme",
    add_character: "Ajouter un perso",
    close: "Fermer",
    edit_goal: "Modifier l'objectif",
    filled_by_game: "Ils apparaissent à la connexion du jeu.",
    of: "sur",
    best_here: "Ton record ici",
    tries: "essais",
    no_try: "Pas encore affronté",
    general: "Général",
    images: "Images et descriptions du jeu",
    images_detail: "Demandées à gi.yatta.moe, un site de fans, quand elles s'affichent. Les images sont gardées, pas les descriptions.",
    updates: "Chercher les mises à jour",
    updates_detail: "Demande à GitHub la dernière version, au lancement puis une fois par jour, et les nouveautés après une mise à jour. Installée seulement si tu cliques sur le point orange en bas à gauche.",
    announcements: "Afficher les annonces",
    announcements_detail: "Les nouvelles d'Aaru, par exemple quand une nouvelle version du jeu casse quelque chose. Demandées à GitHub au lancement, puis toutes les heures.",
    read_more: "Lire la suite",
    hide_notice: "Masquer l'annonce",
    show_notice: "Afficher l'annonce",
    update_ready: "Clique pour installer la version",
    unofficial: "Version non officielle",
    updating: "Mise à jour…",
    updating_detail: "Télécharge la nouvelle version et vérifie sa signature.",
    update_done: "Redémarrer Aaru",
    update_done_detail: "Ferme Genshin, puis clique. Sinon, la nouvelle version servira au prochain lancement d'Aaru.",
    update_failed: "Mise à jour ratée",
    update_failed_detail: "La nouvelle version n'a pas pu être téléchargée, vérifiée ou installée. Clique pour ouvrir sa page.",
    update_refused: "Mise à jour refusée",
    update_refused_detail: "Rien ne prouve que cette version vient de l'auteur d'Aaru, elle n'a donc pas été installée. Ne l'installe pas à la main non plus.",
    whats_new: "Les nouveautés d'Aaru",
    release_notes: "Notes de version",
    count_shields: "Compter les boucliers dans le DPS",
    count_shields_detail: "Ce que les boucliers des ennemis absorbent s'ajoute partout aux dégâts et au DPS. La rupture d'un bouclier reste à part.",
    wonderland_timer: "Suivre le chrono du Miliastra",
    wonderland_timer_detail: "Dans les tests de DPS du Paradisia milliastral qu'Aaru connaît (24801105423 et 29090551272), le DPS suit le chrono affiché par le jeu. Partout ailleurs, il va du premier au dernier coup.",
    keep_fights: "Garder le détail des combats",
    keep_fights_detail: "Au-delà, le détail est supprimé au démarrage d'Aaru, sauf celui des combats épinglés. Les totaux restent toujours.",
    license: "Aaru © 2026 Antoine (JiveOff) est un logiciel libre sous licence GNU GPL, version 3 ou ultérieure, sans aucune garantie. Son code source et sa licence : github.com/JiveOff/aaru",
    rights: "Aaru est un projet de fan gratuit, sans lien avec HoYoverse. Genshin Impact, ses images et ses textes appartiennent à HoYoverse. © All rights reserved by miHoYo. Other properties belong to their respective owners.",
    tools: "Outils",
    open_to_tools: "Ouvrir Aaru aux autres outils",
    open_to_tools_detail: "Overlays, pages web et scripts sur ce PC peuvent suivre ta partie en direct.",
    address: "Adresse du WebSocket",
    address_detail: "Un outil qui a cette adresse peut tout recevoir. Ton UID et ton pseudo ne sortent jamais.",
    copy_address: "Copier",
    copy_command: "Copier la commande",
    allow_title: "Une autorisation à donner",
    allow_detail: "Aaru a besoin du droit de lire le réseau, à donner une fois par version. Linux te demande ton mot de passe, puis Aaru se rouvre.",
    allow: "Autoriser",
    allowing: "En attente du mot de passe…",
    missing_right: "Ton système n'a pas pu demander le mot de passe. Lance ceci dans un terminal, puis rouvre Aaru :",
    new_key: "Nouvelle clé",
    events: "Événements",
    events_detail: "Coche ce que tu veux suivre en direct : l'exemple s'adapte. Chaque outil choisit les siens.",
    events_fight: "Combat",
    events_game: "Partie",
    live_events: "En direct",
    buff_over: "terminé",
    pause: "Pause",
    resume: "Reprendre",
    no_event_yet: "Rien pour l'instant : les événements s'affichent ici quand tu joues.",
    no_event_chosen: "Coche au moins un événement.",
    example: "Exemple",
    documentation: "Documentation",
    schema: "Schéma protobuf",
    example_page: "Page d'exemple",
    danger_zone: "Danger zone",
    change_key: "Changer de clé",
    change_key_detail: "Débranche tous les outils : il faudra leur donner la nouvelle adresse.",
    keyless: "Se passer de clé",
    keyless_detail: "N'importe quel programme de ce PC pourra suivre ta partie. Les pages web ont toujours besoin de la clé.",
    credits: "Remerciements",
    credits_detail: "Aaru repose sur le travail de ces projets et des gens qui les font vivre. Merci à eux ! Aucun n'est partenaire d'Aaru ni ne le cautionne.",
    credits_game: "Lire le jeu",
    credits_data: "Données et images",
    credits_tools: "Outils et formats",
    credits_libraries: "Construire l'application",
    credits_more: "Et toutes les bibliothèques sur lesquelles celles-ci s'appuient.",
    packets: "Mode debug",
    packets_detail: "Donne aussi les paquets du jeu, avec les données de ton compte. À couper quand tu as fini.",
    tools_failed: "Le WebSocket n'a pas pu démarrer",
    introduction: "Introduction",
    introduction_detail: if AVAILABLE {
        "Les premiers écrans et leurs deux questions. Tes données restent, tes réponses remplacent ces deux réglages."
    } else {
        "Les premiers écrans et leur question. Tes données restent, ta réponse remplace ce réglage."
    },
    introduction_again: "Revoir",
    diagnostics: "Informations de diagnostic",
    diagnostics_detail: "Pour une issue GitHub : versions, système, carte graphique et nombre de messages lus. Rien sur ton compte.",
    copy_diagnostics: "Copier les informations de diagnostic",
    animations: "Animations",
    animations_detail: if AVAILABLE {
        "À l'ouverture, entre les pages et dans l'overlay."
    } else {
        "À l'ouverture et entre les pages."
    },
    overlay_tab: "Overlay",
    overlay: "Overlay sur le jeu",
    overlay_detail: "DPS, dégâts et équipe. Le jeu doit être en fenêtré, avec ou sans bordure.",
    #[cfg(target_os = "linux")]
    overlay_restart: "Sur ce bureau, il s'affiche une fois Aaru fermé puis rouvert, avant Genshin.",
    overlay_training: "Prochaine action dans l'overlay",
    overlay_training_detail: "Pendant un entraînement, avec l'équipe de la rotation.",
    overlay_log: "Dernières actions dans l'overlay",
    overlay_log_detail: "Avec la notation de KeqingMains : E, hE si maintenu, Q, N3C…",
    placement: "Position à l'écran",
    placement_detail: "Fais glisser un élément : il s'aimante aux bords, au centre et aux autres éléments. Maintiens Maj pour le placer librement.",
    placement_reset: "Réinitialiser",
    when_ready: "Quand tu veux",
    step_in: "Dans",
    step_late: "Retard",
    hold: "maintenu",
    show_on_discord: "Afficher mon jeu sur Discord",
    preview: "Aperçu",
    first_line: "Première ligne",
    second_line: "Deuxième ligne",
    lines_detail: "Clique pour ajouter ou retirer. Glisse pour réordonner, ou pour changer de ligne.",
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
    export_fight: "Exporter",
    export_failed: "Échec de l’export",
    exported: "Exporté",
    with_gear: "Avec le stuff",
    gcsim_unknown: "gcsim ne connaît pas encore :",
    dodges: "Esquives",
    away: "Loin des ennemis",
    training: "Entraînement",
    search_rotations: "Chercher des persos",
    training_pick: "Choisis une rotation",
    training_how: "La liste commence par ton équipe actuelle, puis celles que tu peux monter. Tape un ou plusieurs persos pour affiner.",
    other_team: "Ton équipe actuelle n'est pas celle de cette rotation.",
    simulated_dps: "DPS simulé",
    simulated_gear: "avec le stuff de l'auteur",
    your_dps: "Ton DPS",
    steps_played: "Étapes jouées",
    loop_time: "Boucle",
    no_loop: "pas de boucle fixe",
    rotation_by: "Par",
    now: "Maintenant",
    then: "Ensuite",
    rotation_done: "Rotation terminée",
    notation: "N3 : trois attaques · C : chargée ou visée · P : plongeante · D : dash · J : saut · hE : E maintenu",
    training_review: "Dernier combat",
    training_idle: "Lance l'entraînement pour suivre la rotation en jeu et avoir l'analyse de ton combat.",
    training_start: "Lancer l'entraînement",
    training_stop: "Arrêter",
    training_none: "Ton prochain combat avec cette équipe sera analysé ici.",
    training_perfect: "Rien à redire, rotation propre.",
    expected: "Prévu",
    played: "Joué",
    step: "Étape",
    late_by: "En retard de",
    short_string: "Enchaînement coupé court :",
    skipped: "Sautée",
    unseen_attack: "Attaque pas vue : sautée, ou dans le vide",
    extra_steps: "En trop :",
    wishes: "Vœux",
    all_wishes: "Tous les vœux",
    wishes_empty: "Aucun vœu pour l'instant",
    wishes_how: "Ouvre l'historique des vœux en jeu, puis clique sur Actualiser. Les nouveaux vœux s'ajoutent ensuite tout seuls. Le jeu ne garde que les vœux récents : importe un fichier pour les plus anciens.",
    search_wishes: "Chercher un vœu",
    banner_character: "Événement personnage",
    banner_weapon: "Événement arme",
    banner_chronicled: "Nostalgie",
    banner_standard: "Permanents",
    banner_beginner: "Débutants",
    read_wishes: "Actualiser",
    copy_link: "Copier le lien",
    import: "Importer",
    export: "Exporter",
    reading_wishes: "Lecture de tes vœux…",
    no_new_wish: "Aucun nouveau vœu.",
    wishes_added: "Nouveaux vœux :",
    wishes_exported: "Fichier enregistré.",
    wishes_left_out: "Laissés de côté, objet inconnu ou vœu à actualiser d'abord :",
    wish_not_ready: "Pas encore exportable",
    wishes_no_game: if cfg!(target_os = "linux") {
        "Genshin Impact est introuvable. Lance le jeu, puis réessaie."
    } else {
        "Genshin Impact est introuvable sur ce PC."
    },
    wishes_no_link: "Ouvre l'historique des vœux en jeu, puis réessaie.",
    wishes_expired: "Le lien a expiré. Rouvre l'historique des vœux en jeu, puis réessaie.",
    wishes_offline: "Les serveurs du jeu sont injoignables.",
    wishes_too_fast: "Les serveurs du jeu demandent de ralentir. Réessaie dans quelques minutes.",
    wishes_refused: "Réponse inattendue des serveurs du jeu.",
    wishes_none: "Le jeu n'a aucun vœu récent pour ce compte.",
    wishes_unreadable: "Ce fichier n'est pas un historique de vœux lisible. Formats acceptés : UIGF (StarDB) et JSON de paimon.moe.",
    wishes_not_saved: "Impossible d'écrire le fichier.",
    since_five: "Depuis le dernier 5★",
    since_four: "Depuis le dernier 4★",
    odds_won: "gagnés",
    luck_won: "Gagné",
    luck_lost: "Perdu",
    luck_guaranteed: "Garanti",
    average_pity: "Moyenne par 5★",
    total: "Total",
    unknown_item: "Objet inconnu",
};

impl Text {
    /// How the DPS is counted.
    pub fn counted(&self, timed: bool) -> &'static str {
        if timed {
            self.on_timer
        } else {
            self.first_to_last
        }
    }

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
            Piece::Exploration => self.exploration,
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

    pub fn banner(&self, banner: Banner) -> &'static str {
        match banner {
            Banner::Character => self.banner_character,
            Banner::Weapon => self.banner_weapon,
            Banner::Chronicled => self.banner_chronicled,
            Banner::Standard => self.banner_standard,
            Banner::Beginner => self.banner_beginner,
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

    /// Where a buff comes from, beside its name. Reactions have theirs in the name.
    pub fn buff_origin(&self, origin: buffs::Origin) -> Option<String> {
        use buffs::Origin;
        let known = match origin {
            Origin::Attack => self.attack,
            Origin::Skill => self.skill,
            Origin::Burst => self.burst,
            Origin::Passive => self.passive,
            Origin::Constellation(rank) => return Some(format!("C{rank}")),
            Origin::Weapon(_) => self.weapon,
            Origin::Set(_) => self.artifact_set,
            Origin::Resonance | Origin::Reaction | Origin::Moonsign => return None,
        };
        Some(known.into())
    }

    pub fn buffs_on(&self, name: &str) -> String {
        match self.lang {
            Lang::English => format!("On {name}"),
            Lang::French => format!("Sur {name}"),
        }
    }

    /// "ATK +45% · Pyro, Cryo RES −20%". An unknown amount is left out.
    pub fn buff_stats(&self, stats: &buffs::Stats) -> String {
        // Elements with the same amount go together.
        let mut parts: Vec<(Vec<buffs::Stat>, Option<f32>)> = Vec::new();
        for (stat, value) in stats {
            let same = parts.iter_mut().find(|(stats, v)| {
                v == value && stat.element().is_some() && stats[0].same_kind(*stat)
            });
            match same {
                Some((stats, _)) => stats.push(*stat),
                None => parts.push((vec![*stat], *value)),
            }
        }
        let parts = parts.into_iter().map(|(stats, value)| {
            let label = self.buff_stat(&stats);
            let Some(value) = value else {
                return label;
            };
            let sign = if value < 0.0 { '−' } else { '+' };
            let size = f64::from(value.abs());
            let amount = if stats[0].is_flat() {
                self.number(size)
            } else {
                self.short_percent(size)
            };
            format!("{label} {sign}{amount}")
        });
        parts.collect::<Vec<_>>().join(" · ")
    }

    /// Several stats only for elements.
    fn buff_stat(&self, stats: &[buffs::Stat]) -> String {
        use buffs::Stat;
        let elements: Vec<_> = stats.iter().filter_map(|s| s.element()).collect();
        let names: Vec<_> = elements.iter().map(|e| self.element(*e)).collect();
        let names = names.join(", ");
        let label = match stats[0] {
            Stat::ElementDamage(_)
                if !elements.contains(&Element::Physical) && stats.len() == 7 =>
            {
                self.all_elements
            }
            Stat::ElementDamage(_) | Stat::ElementResist(_) => {
                let what = match stats[0] {
                    Stat::ElementDamage(_) => self.bonus,
                    _ => self.resistance,
                };
                return match self.lang {
                    Lang::English => format!("{names} {what}"),
                    Lang::French => format!("{what} {names}"),
                };
            }
            Stat::ReactionDamage(reaction) => {
                let reaction = self.reaction(reaction);
                return match self.lang {
                    Lang::English => format!("{reaction} {}", self.bonus),
                    Lang::French => format!("{} {reaction}", self.bonus),
                };
            }
            Stat::Atk | Stat::AtkRatio => self.atk,
            Stat::Hp | Stat::HpRatio => self.hp,
            Stat::Def | Stat::DefRatio => self.def,
            Stat::IgnoredDef => self.ignored_def,
            Stat::Mastery => self.mastery_short,
            Stat::CritRate => self.crit_rate,
            Stat::CritDamage => self.crit_damage,
            Stat::Recharge => self.recharge_short,
            Stat::Healing => self.healing_short,
            Stat::HealingReceived => self.healing_received,
            Stat::AttackSpeed => self.attack_speed,
            Stat::Damage => self.bonus,
            Stat::FlatDamage => self.flat_damage,
            Stat::Limited(bonus, scope) => {
                let elements = scope.elements().map(|e| self.element(e));
                let elements: Vec<_> = elements.collect();
                let attacks = scope.attacks().map(|a| self.attack_kind(a));
                let attacks: Vec<_> = attacks.collect();
                // All five is what a character does itself: no need to list them.
                let attacks = attacks.join(", ");
                let every = scope.attacks().count() == self.attacks.len();
                let hits = [
                    elements.join(", "),
                    if every { String::new() } else { attacks },
                ];
                let hits = hits.into_iter().filter(|part| !part.is_empty());
                let hits = hits.collect::<Vec<_>>().join(", ");
                let label = self.buff_stat(&[bonus.stat()]);
                return if hits.is_empty() {
                    label
                } else {
                    format!("{label} ({hits})")
                };
            }
            Stat::Resist => self.resistance,
        };
        label.into()
    }

    fn attack_kind(&self, attack: buffs::Attack) -> &'static str {
        use buffs::Attack;
        let place = match attack {
            Attack::Normal => 0,
            Attack::Charged => 1,
            Attack::Plunge => 2,
            Attack::Skill => 3,
            Attack::Burst => 4,
            Attack::Other => return self.other,
        };
        self.attacks[place]
    }

    /// "25 hits", for a buff that each hit uses up.
    pub fn buff_hits(&self, count: u32) -> String {
        match (self.lang, count) {
            (Lang::English, 1) => "1 hit".into(),
            (Lang::English, _) => format!("{count} hits"),
            (Lang::French, 1) => "1 coup".into(),
            (Lang::French, _) => format!("{count} coups"),
        }
    }

    /// One decimal, only when it matters: "25.6%", "20%".
    fn short_percent(&self, ratio: f64) -> String {
        let value = (ratio * 1000.0).round() / 10.0;
        match self.lang {
            Lang::English => format!("{value}%"),
            Lang::French => format!("{value} %").replace('.', ","),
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

    /// Name and description of an event of the WebSocket.
    pub fn event(&self, event: &str) -> (&'static str, &'static str) {
        match self.lang {
            Lang::English => match event {
                "state" => (
                    "Place and team",
                    "Region, area, team and character on the field",
                ),
                "fight" => (
                    "Fight summary",
                    "DPS, damage by character, enemies' HP and resistances",
                ),
                "fight_end" => ("Fight over", "The whole fight, in the export format"),
                "hit" => ("Hits", "Character, enemy, damage, critical hit and element"),
                "action" => ("Actions", "Attacks, skill, burst, dash, with held skills"),
                "reaction" => ("Reactions", "Who triggers it, and on which enemy"),
                "application" => (
                    "Applied elements",
                    "Who applies which element, and on which enemy",
                ),
                "buff" => (
                    "Buffs",
                    "Who gives it, to whom, what it changes, start and end",
                ),
                "exploration" => ("Exploration", "An area's progress, when it goes up"),
                "wish" => ("Wishes", "Item, stars, banner and pity"),
                "achievement" => ("Achievements", "The one just completed, and its Primogems"),
                "item" => ("Items gained", "Materials gained, and how many you have"),
                "character" => (
                    "Characters raised",
                    "Level, talents or constellation going up",
                ),
                _ => ("", ""),
            },
            Lang::French => match event {
                "state" => ("Lieu et équipe", "Région, zone, équipe et perso actif"),
                "fight" => (
                    "Résumé du combat",
                    "DPS, dégâts par perso, PV et résistances des ennemis",
                ),
                "fight_end" => ("Combat terminé", "Le combat complet, au format d'export"),
                "hit" => ("Coups", "Perso, ennemi, dégâts, critique et élément"),
                "action" => (
                    "Actions",
                    "Attaques, compétence, déchaînement, dash, avec les E maintenus",
                ),
                "reaction" => ("Réactions", "Qui la déclenche, et sur quel ennemi"),
                "application" => (
                    "Applications d'élément",
                    "Quel perso pose quel élément, et sur quel ennemi",
                ),
                "buff" => (
                    "Buffs",
                    "Qui le donne, à qui, ce qu'il change, début et fin",
                ),
                "exploration" => ("Exploration", "Le pourcentage d'une zone, quand il monte"),
                "wish" => ("Vœux", "Objet obtenu, étoiles, bannière et pity"),
                "achievement" => ("Succès", "Le succès terminé et ses primo-gemmes"),
                "item" => ("Objets obtenus", "Matériaux gagnés et quantité totale"),
                "character" => (
                    "Progression des persos",
                    "Niveau, aptitudes ou constellation qui montent",
                ),
                _ => ("", ""),
            },
        }
    }

    pub fn connected_tools(&self, count: usize) -> String {
        match (self.lang, count) {
            (Lang::English, 0) => "No tool connected".into(),
            (Lang::English, 1) => "1 tool connected".into(),
            (Lang::English, _) => format!("{count} tools connected"),
            (Lang::French, 0) => "Aucun outil connecté".into(),
            (Lang::French, 1) => "1 outil connecté".into(),
            (Lang::French, _) => format!("{count} outils connectés"),
        }
    }

    /// Why wishes seen live are not in the exports, and what to do.
    pub fn wishes_not_ready(&self, count: usize) -> String {
        let number = self.number(count as f64);
        match (self.lang, count) {
            (Lang::English, 1) => "1 wish not exportable yet. The game can take up to two hours to publish it: then click Update.".into(),
            (Lang::English, _) => format!("{number} wishes not exportable yet. The game can take up to two hours to publish them: then click Update."),
            (Lang::French, 1) => "1 vœu pas encore exportable. Le jeu peut mettre jusqu'à deux heures à le publier : clique ensuite sur Actualiser.".into(),
            (Lang::French, _) => format!("{number} vœux pas encore exportables. Le jeu peut mettre jusqu'à deux heures à les publier : clique ensuite sur Actualiser."),
        }
    }

    /// Materials a goal still needs.
    pub fn missing(&self, count: usize) -> String {
        match (self.lang, count) {
            (Lang::English, 1) => "1 material missing".into(),
            (Lang::French, 1) => "Il manque 1 matériau".into(),
            (Lang::English, _) => format!("{count} materials missing"),
            (Lang::French, _) => format!("Il manque {count} matériaux"),
        }
    }

    /// Short enough for under an icon: "7.1M", "350k".
    pub fn short(&self, value: u64) -> String {
        let (value, unit) = match value {
            1_000_000.. => (value as f64 / 1e6, "M"),
            10_000.. => (value as f64 / 1e3, "k"),
            _ => return self.number(value as f64),
        };
        let digits = usize::from(value < 10.);
        let short = format!("{value:.digits$}{unit}");
        match self.lang {
            Lang::English => short,
            Lang::French => short.replace('.', ","),
        }
    }

    /// Three digits, to follow damage at a glance: "1.53M", "48.2k".
    pub fn brief(&self, value: f64) -> String {
        // From where rounding would give "1000k".
        let (value, unit) = match value {
            999_500.0.. => (value / 1e6, "M"),
            10_000.0.. => (value / 1e3, "k"),
            _ => return self.number(value),
        };
        let digits = match value {
            99.95.. => 0,
            9.995.. => 1,
            _ => 2,
        };
        let brief = format!("{value:.digits$}{unit}");
        match self.lang {
            Lang::English => brief,
            Lang::French => brief.replace('.', ","),
        }
    }

    pub fn to_craft(&self, count: u64) -> String {
        let count = self.number(count as f64);
        match self.lang {
            Lang::English => format!("{count} to craft"),
            Lang::French => format!("{count} à synthétiser"),
        }
    }

    /// Experience is counted in the largest books or ores.
    pub fn counted_in(&self, item: &str) -> String {
        match self.lang {
            Lang::English => format!("Counted in {item}, smaller ones included"),
            Lang::French => format!("Compté en « {item} », les plus petits compris"),
        }
    }

    pub fn talents_need(&self, level: u32) -> String {
        match self.lang {
            Lang::English => format!("These talents need level {level}: it is counted in."),
            Lang::French => {
                format!("Ces aptitudes demandent le niveau {level} : il est compté.")
            }
        }
    }

    /// A kind of item in the bag.
    pub fn kind(&self, kind: Kind) -> &'static str {
        let (english, french) = match kind {
            Kind::Exp => ("EXP", "EXP"),
            Kind::Gems => ("Gemstones", "Pierres précieuses"),
            Kind::Bosses => ("World bosses", "Boss de monde"),
            Kind::WeeklyBosses => ("Weekly bosses", "Boss hebdomadaires"),
            Kind::Specialties => ("Local specialties", "Spécialités locales"),
            Kind::Enemies => ("Enemies", "Ennemis"),
            Kind::Talents => ("Talents", "Aptitudes"),
            Kind::WeaponAscension => ("Weapon ascension", "Élévation d'arme"),
            Kind::Ingredients => ("Ingredients", "Ingrédients"),
            Kind::Food => ("Food", "Nourriture"),
            Kind::Materials => ("Materials", "Matériaux"),
            Kind::Gadgets => ("Gadgets", "Gadgets"),
            Kind::Precious => ("Precious items", "Objets précieux"),
            Kind::Quest => ("Quest items", "Objets de quête"),
        };
        match self.lang {
            Lang::English => english,
            Lang::French => french,
        }
    }

    /// The game's own names.
    pub fn reaction(&self, reaction: Reaction) -> String {
        let (english, french) = match reaction {
            Reaction::Overloaded => ("Overloaded", "Surcharge"),
            Reaction::Vaporize => ("Vaporize", "Évaporation"),
            Reaction::Burning => ("Burning", "Brûlure"),
            Reaction::Bloom => ("Bloom", "Fleurissement"),
            Reaction::Melt => ("Melt", "Fonte"),
            Reaction::Frozen => ("Frozen", "Gel"),
            Reaction::ElectroCharged => ("Electro-Charged", "Électrocution"),
            Reaction::Superconduct => ("Superconduct", "Supraconduction"),
            Reaction::Swirl => ("Swirl", "Dispersion"),
            Reaction::Crystallize => ("Crystallize", "Cristallisation"),
            Reaction::Shatter => ("Shatter", "Brise-glace"),
            Reaction::Quicken => ("Quicken", "Stimulation"),
            Reaction::Aggravate => ("Aggravate", "Suractivation"),
            Reaction::Spread => ("Spread", "Propagation"),
            Reaction::Burgeon => ("Burgeon", "Bourgeonnement"),
            Reaction::Hyperbloom => ("Hyperbloom", "Exubérance"),
            Reaction::LunarCharged => ("Lunar-Charged", "Sélénocution"),
            Reaction::LunarBloom => ("Lunar-Bloom", "Sélénofleurissement"),
            Reaction::LunarCrystallize => ("Lunar-Crystallize", "Sélénocristallisation"),
            Reaction::StellarConduct => ("Stellar-Conduct", "Astroconduction"),
            Reaction::StellarSwirl => ("Stellar Swirl", "Astrodispersion"),
            Reaction::Unknown(id) => return format!("{} {id}", self.unknown_reaction),
        };
        match self.lang {
            Lang::English => english,
            Lang::French => french,
        }
        .into()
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

    /// Heading of the fights of one day.
    pub fn day(&self, day: NaiveDate, today: NaiveDate) -> String {
        let (now, before) = match self.lang {
            Lang::English => ("Today", "Yesterday"),
            Lang::French => ("Aujourd'hui", "Hier"),
        };
        match (today - day).num_days() {
            0 => now.into(),
            1 => before.into(),
            _ if day.year() == today.year() => day.format("%d/%m").to_string(),
            _ => day.format("%d/%m/%Y").to_string(),
        }
    }

    /// How long fights are kept; 0: forever.
    pub fn days(&self, days: u32) -> String {
        match (self.lang, days) {
            (Lang::English, 0) => "Forever".into(),
            (Lang::French, 0) => "Toujours".into(),
            (Lang::English, _) => format!("{days} days"),
            (Lang::French, _) => format!("{days} jours"),
        }
    }

    pub fn percent(&self, ratio: f64) -> String {
        match self.lang {
            Lang::English => format!("{:.0}%", ratio * 100.0),
            Lang::French => format!("{:.0} %", ratio * 100.0),
        }
    }

    /// Progress of the exploration: 99.9% must not read as 100%.
    pub fn explored(&self, ratio: f64) -> String {
        // Without the thousandths first, 0.29 would give 28%.
        self.percent(((ratio * 1000.0).round() / 10.0).floor() / 100.0)
    }

    /// The same, where nothing around says what the number is.
    pub fn area_explored(&self, ratio: f64) -> String {
        let percent = self.explored(ratio);
        match self.lang {
            Lang::English => format!("{percent} explored"),
            Lang::French => format!("{percent} d’exploration"),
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

    /// The same, telling HP % from HP.
    pub fn stat_label(&self, stat: Stat) -> String {
        let name = self.stat_name(stat);
        match stat {
            Stat::HpPercent | Stat::AttackPercent | Stat::DefensePercent => format!("{name} %"),
            _ => name,
        }
    }

    /// "Hydro DMG", "DGT Hydro"
    pub fn element_bonus(&self, element: Element) -> String {
        match self.lang {
            Lang::English => format!("{} {}", self.element(element), self.bonus),
            Lang::French => format!("{} {}", self.bonus, self.element(element)),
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

    /// 0.466 -> "46.6%", 4780 -> "4,780"
    pub fn stat(&self, stat: Stat, value: f32) -> String {
        if stat.is_flat() {
            self.number(stat.shown(value))
        } else {
            self.precise(value)
        }
    }

    pub fn decimal(&self, value: f32) -> String {
        let value = gear::tenths(value.into());
        match self.lang {
            Lang::English => format!("{value:.1}"),
            Lang::French => format!("{value:.1}").replace('.', ","),
        }
    }

    pub fn precise(&self, ratio: f32) -> String {
        let percent = gear::tenths(f64::from(ratio) * 100.0);
        match self.lang {
            Lang::English => format!("{percent:.1}%"),
            Lang::French => format!("{percent:.1} %").replace('.', ","),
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
        assert_eq!(en.area_explored(0.876), "87% explored");
        assert_eq!(fr.area_explored(1.0), "100 % d’exploration");
        assert_eq!(en.long_duration(725), "12 min");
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
