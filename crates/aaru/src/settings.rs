//! Settings, kept between launches in the user's folder.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use aaru_core::combat::Count;
use aaru_core::lang::Lang;
use aaru_core::map::guide::Source;
use aaru_core::map::notebook::Listed;
use aaru_core::map::routes::Kind as Gate;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::accounts;
use crate::listing::Listing;
use crate::overlay::buffs::Ring;
use crate::overlay::layout::Layout;
use crate::overlay::nearby::Chests;
use crate::overlay::web::Streaming;
use crate::presence::Presence;
use crate::setup;
use crate::teyvat::Sending;
use crate::tools::Tools;
use aaru_core::account::roster::Sort;
use aaru_core::map::Kind;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub language: Lang,
    pub discord: bool,
    /// Download the game's images.
    pub images: bool,
    /// Show the characters of the next version, asked to another site.
    pub upcoming: bool,
    /// Ask Qiqi's Notebook for the routes of players.
    pub notebook: bool,
    /// Exploration above 100%, on its page.
    pub true_exploration: bool,
    /// Read the wishes and the history of the account when the player opens them in game.
    pub read_pages: bool,
    /// Look for a new version on GitHub.
    pub updates: bool,
    /// Last version whose news were read, or the first one used. `None` before 0.1.2.
    pub news_read: Option<String>,
    /// Questions of the first launch that were already asked, by `Step::key`. An update asks
    /// the others. Unknown ones are kept: they come from a more recent version.
    pub asked: BTreeSet<String>,
    /// Show the news of Aaru, asked to GitHub.
    pub announcements: bool,
    /// The one the user closed.
    pub closed_announcement: Option<u64>,
    /// Days during which fights keep all their details; 0: forever.
    pub keep_fights: u32,
    /// Keep where the player goes, for the map.
    pub trails: bool,
    /// Keep when the game was played.
    pub sessions: bool,
    /// Whether what the enemies' shields took counts in the damage and the DPS.
    pub count_shields: bool,
    /// Buffs below the chart: thin lines, without their names.
    pub compact_buffs: bool,
    /// Walk cancels in the rotation, the timeline and the overlay. The exports always have them.
    pub show_walks: bool,
    /// Sections of a fight's timeline that are unfolded.
    pub show_energy: bool,
    pub show_health: bool,
    /// Whether a DPS test of the Miliastra Wonderland is counted on its own timer.
    /// Another name in the file: up to 0.1.1 it was off by default, and saved as such.
    #[serde(rename = "stage_timer")]
    pub wonderland_timer: bool,
    /// How the characters are listed, below the team.
    pub characters_by: Sort,
    /// Rotation chosen on the Training page.
    pub rotation: Option<String>,
    /// Movements in the window.
    pub animations: bool,
    /// Closing the window leaves Aaru running, in the notification area.
    pub tray: bool,
    /// The DPS and what goes along, over the game. The nearby chests and the farming routes have
    /// their own switch: `overlay_chests.on`.
    pub overlay: bool,
    /// Whether the overlay also shows the next action of `rotation`.
    pub overlay_training: bool,
    /// Whether the overlay also shows the last actions played.
    pub overlay_log: bool,
    /// The same, once chosen apart from the DPS: see `shows_actions`. Up to 0.1.3, `overlay_log`
    /// was on for everyone, and only counted with the DPS.
    pub overlay_actions: Option<bool>,
    /// The buffs on the character played, over the game. Another switch than that of the DPS,
    /// which they follow until it is used: see `shows_buffs`.
    pub overlay_buffs: Option<bool>,
    /// With their amounts.
    pub overlay_buff_amounts: bool,
    /// Colour of their rings.
    pub overlay_buff_ring: Ring,
    /// The pity over the wish screen. It follows the DPS too, until it is used: see
    /// `shows_pity`.
    pub overlay_pity: Option<bool>,
    /// The count of Capturing Radiance, there too. It follows the pity until it is used: see
    /// `shows_radiance`.
    pub overlay_radiance: Option<bool>,
    /// Size of the game's picture when the overlay was last over it, for the preview.
    pub game_size: Option<[u32; 2]>,
    /// Whether the official map is behind the radar and the guide of a route.
    pub overlay_map: bool,
    /// Where its elements go. Tables come last in TOML: from this one on.
    pub overlay_layout: Layout,
    /// Past fights that are listed.
    pub listing: Listing,
    /// What is left to take around the player. Off, the guide of a route is hidden too.
    pub overlay_chests: Chests,
    /// The overlay as a web page, for OBS.
    pub streaming: Streaming,
    /// What Discord shows.
    pub presence: Presence,
    /// What the Map page shows.
    pub map: MapFilters,
    /// The WebSocket for other tools.
    pub tools: Tools,
    /// The account, to Teyvat.me.
    pub teyvat: Sending,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Lang::default(),
            discord: true,
            images: true,
            upcoming: false,
            notebook: true,
            true_exploration: false,
            read_pages: true,
            updates: true,
            news_read: None,
            // Those there were up to 0.1.3, which did not write it down.
            asked: ["discord", "overlay"].map(String::from).into(),
            announcements: true,
            closed_announcement: None,
            keep_fights: 30,
            trails: true,
            sessions: true,
            count_shields: true,
            compact_buffs: false,
            show_walks: false,
            show_energy: true,
            show_health: false,
            wonderland_timer: true,
            characters_by: Sort::default(),
            rotation: None,
            animations: true,
            tray: false,
            overlay: false,
            overlay_training: true,
            overlay_log: true,
            overlay_actions: None,
            overlay_buffs: None,
            overlay_buff_amounts: false,
            overlay_buff_ring: Ring::Element,
            overlay_pity: None,
            overlay_radiance: None,
            game_size: None,
            overlay_map: true,
            overlay_layout: Layout::default(),
            listing: Listing::default(),
            overlay_chests: Chests::default(),
            streaming: Streaming::default(),
            presence: Presence::default(),
            map: MapFilters::default(),
            tools: Tools::default(),
            teyvat: Sending::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MapFilters {
    pub opened: bool,
    pub likely_opened: bool,
    pub unseen: bool,
    pub challenges: bool,
    pub puzzles: bool,
    /// The points of the World Quests that the game has not opened yet.
    pub closed_quests: bool,
    /// Names of the regions and of the places.
    pub names: bool,
    /// Where the player went.
    pub trail: bool,
    /// Aaru's own route is wanted even when the site has one, whatever the material.
    pub complete_routes: bool,
    /// Kinds of points of the official map, by their number there.
    pub points: BTreeSet<u64>,
    /// Among them, the teleport points left out: they are on by default.
    pub gates_off: BTreeSet<u64>,
    /// Kinds of chests and oculi left out. The Mora chests, too many, have their own switch, off
    /// by default: settings saved before it did not say whether they were wanted.
    pub hidden: BTreeSet<Kind>,
    pub mora: bool,
    /// Routes that the player keeps at hand: kinds of points, then those of players.
    pub favorite_labels: BTreeSet<u64>,
    pub favorite_routes: Vec<Listed>,
}

impl Default for MapFilters {
    fn default() -> Self {
        Self {
            opened: true,
            likely_opened: true,
            unseen: true,
            challenges: true,
            puzzles: true,
            closed_quests: true,
            names: true,
            trail: true,
            complete_routes: false,
            points: BTreeSet::new(),
            gates_off: BTreeSet::new(),
            hidden: BTreeSet::new(),
            mora: false,
            favorite_labels: BTreeSet::new(),
            favorite_routes: Vec::new(),
        }
    }
}

impl MapFilters {
    pub fn is_favorite(&self, route: &Source) -> bool {
        match route {
            Source::Label(label) => self.favorite_labels.contains(label),
            Source::Notebook(id) => self.favorite_routes.iter().any(|r| r.id == *id),
        }
    }

    /// Keeps this route, or not any more. `listed`: what to show of a player's route.
    pub fn turn_favorite(&mut self, route: &Source, listed: Option<Listed>) {
        let kept = self.is_favorite(route);
        match route {
            Source::Label(label) if kept => {
                self.favorite_labels.remove(label);
            }
            Source::Label(label) => {
                self.favorite_labels.insert(*label);
            }
            Source::Notebook(id) if kept => self.favorite_routes.retain(|r| r.id != *id),
            Source::Notebook(id) => {
                let listed = listed.filter(|listed| listed.id == *id);
                self.favorite_routes.extend(listed);
            }
        }
    }

    /// Whether a kind of chests or oculi is on.
    pub fn shows_kind(&self, kind: Kind) -> bool {
        match kind {
            Kind::Mora => self.mora,
            _ => !self.hidden.contains(&kind),
        }
    }

    /// Turns it on, or off.
    pub fn turn_kind(&mut self, kind: Kind) {
        if kind == Kind::Mora {
            self.mora ^= true;
        } else if !self.hidden.remove(&kind) {
            self.hidden.insert(kind);
        }
    }

    /// Whether a kind of points of the official map is on.
    pub fn shows_point(&self, label: u64) -> bool {
        match Gate::of_label(label) {
            Some(_) => !self.gates_off.contains(&label),
            None => self.points.contains(&label),
        }
    }

    /// Turns it on, or off.
    pub fn turn_point(&mut self, label: u64) {
        let turned = match Gate::of_label(label) {
            Some(_) => &mut self.gates_off,
            None => &mut self.points,
        };
        if !turned.remove(&label) {
            turned.insert(label);
        }
    }
}

impl Settings {
    /// Whether something chosen here goes over the game.
    pub fn over_game(&self) -> bool {
        self.overlay
            || self.shows_actions(self.overlay)
            || self.shows_buffs()
            || self.shows_pity()
            || self.shows_radiance()
            || self.overlay_chests.on
    }

    /// The last actions. `fights`: whether the DPS is there, which it always is for OBS.
    pub fn shows_actions(&self, fights: bool) -> bool {
        self.overlay_actions.unwrap_or(fights && self.overlay_log)
    }

    pub fn shows_buffs(&self) -> bool {
        self.overlay_buffs.unwrap_or(self.overlay)
    }

    pub fn shows_pity(&self) -> bool {
        self.overlay_pity.unwrap_or(self.overlay)
    }

    pub fn shows_radiance(&self) -> bool {
        self.overlay_radiance.unwrap_or_else(|| self.shows_pity())
    }

    /// The same choices, with every element of the overlay on.
    pub fn with_all_elements(&self) -> Self {
        let mut settings = self.clone();
        settings.overlay = true;
        settings.overlay_training = true;
        settings.overlay_actions = Some(true);
        settings.overlay_buffs = Some(true);
        settings.overlay_pity = Some(true);
        settings.overlay_radiance = Some(true);
        settings.overlay_chests.on = true;
        settings.overlay_chests.in_fights = true;
        settings
    }

    pub fn count(&self) -> Count {
        Count {
            shields: self.count_shields,
            timer: self.wonderland_timer,
        }
    }

    /// Missing or unreadable file: default settings, in the language of Windows for
    /// someone who has never used Aaru.
    pub fn load() -> Self {
        if accounts::first_launch() {
            return Self {
                language: setup::language().unwrap_or_else(Lang::system),
                ..Self::default()
            };
        }
        file(FILE)
            .and_then(|path| fs::read_to_string(path).ok())
            .and_then(|text| toml::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> Result<()> {
        let path = file(FILE).context("user folder not found")?;
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(&path, toml::to_string(self)?).with_context(|| path.display().to_string())
    }
}

pub const FILE: &str = "settings.toml";
const FOLDER: &str = "Aaru";
/// The application's name until December 2026.
const OLD_FOLDER: &str = "Genshin Helper";

fn user_folder() -> Option<PathBuf> {
    Some(match std::env::var_os("APPDATA") {
        Some(folder) => PathBuf::from(folder),
        None => PathBuf::from(std::env::var_os("HOME")?).join(".config"),
    })
}

/// A file in the application's folder, specific to the user.
pub fn file(name: &str) -> Option<PathBuf> {
    Some(user_folder()?.join(FOLDER).join(name))
}

/// Takes over the history and settings saved under the old name. Call before
/// reading anything: a failure stops everything rather than starting afresh.
pub fn adopt_old_folder() -> Result<()> {
    user_folder().map_or(Ok(()), |folder| adopt(&folder))
}

fn adopt(user: &Path) -> Result<()> {
    let (old, new) = (user.join(OLD_FOLDER), user.join(FOLDER));
    if old.is_dir() && !new.exists() {
        fs::rename(&old, &new).with_context(|| format!("cannot rename {}", old.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use aaru_core::export::leyline::Part;

    use super::*;
    use crate::listing::{Lengths, Place};
    use crate::overlay::nearby::Shape;
    use crate::presence::Piece;

    #[test]
    fn survives_a_round_trip_and_missing_fields() {
        let settings = Settings {
            language: Lang::French,
            discord: false,
            images: false,
            upcoming: true,
            notebook: false,
            true_exploration: true,
            read_pages: false,
            updates: false,
            news_read: Some("0.1.2".into()),
            asked: ["discord".into(), "from the future".into()].into(),
            announcements: false,
            closed_announcement: Some(71),
            keep_fights: 0,
            trails: false,
            sessions: false,
            count_shields: false,
            compact_buffs: true,
            show_walks: true,
            show_energy: false,
            show_health: true,
            wonderland_timer: false,
            characters_by: Sort::Friendship,
            rotation: Some("abc".into()),
            animations: false,
            tray: true,
            overlay: true,
            overlay_training: false,
            overlay_log: false,
            overlay_actions: Some(true),
            overlay_buffs: Some(false),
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
                ..Presence::default()
            },
            map: MapFilters {
                opened: false,
                likely_opened: false,
                trail: false,
                complete_routes: true,
                points: [141, 29].into(),
                gates_off: [3].into(),
                hidden: [Kind::Common, Kind::Oculus(107001)].into(),
                mora: true,
                ..MapFilters::default()
            },
            tools: Tools {
                on: true,
                key: "abc".into(),
                ..Tools::default()
            },
            teyvat: Sending {
                on: true,
                live: true,
                parts: vec![Part::Weapons],
            },
        };
        let text = toml::to_string(&settings).unwrap();
        assert_eq!(toml::from_str::<Settings>(&text).unwrap(), settings);
        assert_eq!(toml::from_str::<Settings>("").unwrap(), Settings::default());
        // Saved by 0.1.1, where it was the default.
        let old = toml::from_str::<Settings>("wonderland_timer = false").unwrap();
        assert!(old.wonderland_timer);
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
        // Settings saved before the switch keep their other choices.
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
}
