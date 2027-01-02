//! Settings, kept between launches in the user's folder.

#[cfg(test)]
mod tests;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use aaru_core::account::rarities::HiddenRarities;
use aaru_core::account::roster::Sort;
use aaru_core::combat::Count;
use aaru_core::lang::Lang;
use aaru_core::map::Kind;
use aaru_core::map::guide::Source;
use aaru_core::map::notebook::Listed;
use aaru_core::map::routes::Kind as Gate;
use aaru_core::map::world::Task;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::listing::Listing;
use crate::overlay::buffs::Ring;
use crate::overlay::layout::Layout;
use crate::overlay::nearby::Chests;
use crate::overlay::web::Streaming;
use crate::presence::Presence;
use crate::teyvat::Sending;
use crate::tools::Tools;
use crate::{accounts, setup};

pub const FILE: &str = "settings.toml";

const FOLDER: &str = "Aaru";

/// The application's name until December 2026.
const OLD_FOLDER: &str = "Genshin Helper";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub language: Lang,
    pub discord: bool,
    pub images: bool,
    pub upcoming: bool,
    /// Ask Qiqi's Notebook for the routes of players.
    pub notebook: bool,
    /// Exploration above 100%, on its page.
    pub true_exploration: bool,
    /// Read the wishes and the history of the account when the player opens them in game.
    pub read_pages: bool,
    /// Ask HoYoLAB for the name of the Miliastra's stage where the player is.
    pub stage_names: bool,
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
    /// Whether the player picked it. Up to 0.1.4, 30 days was the default, and saved as such.
    pub keep_fights_chosen: bool,
    /// The `keep_fights` for which the warning about the fights that expire was closed.
    pub closed_expiry: Option<u32>,
    pub trails: bool,
    /// Keep when the game was played.
    pub sessions: bool,
    /// Whether what the enemies' shields took counts in the damage and the DPS.
    pub count_shields: bool,
    /// Buffs below the chart: thin lines, without their names.
    pub compact_buffs: bool,
    /// Walk cancels in the rotation, the timeline and the overlay. The exports always have them.
    pub show_walks: bool,
    pub show_energy: bool,
    pub show_auras: bool,
    pub show_reactions: bool,
    pub show_health: bool,
    pub show_recharges: bool,
    /// Whether a DPS test of the Miliastra Wonderland is counted on its own timer.
    /// Another name in the file: up to 0.1.1 it was off by default, and saved as such.
    #[serde(rename = "stage_timer")]
    pub wonderland_timer: bool,
    /// How the characters are listed, below the team.
    pub characters_by: Sort,
    /// Artifacts left out of their page and of the exports.
    pub hidden_rarities: HiddenRarities,
    /// Where the last file was exported.
    pub export_folder: Option<String>,
    pub rotation: Option<String>,
    pub animations: bool,
    pub tray: bool,
    /// Notifications of the desktop before something is lost.
    pub alerts: bool,
    /// The DPS and what goes along, over the game. The nearby chests and the farming routes have
    /// their own switch: `overlay_chests.on`.
    pub overlay: bool,
    /// Whether the overlay also shows the next action of `rotation`.
    pub overlay_training: bool,
    pub overlay_log: bool,
    /// The same, once chosen apart from the DPS: see `shows_actions`. Up to 0.1.3, `overlay_log`
    /// was on for everyone, and only counted with the DPS.
    pub overlay_actions: Option<bool>,
    /// The buffs on the character played, over the game. Another switch than that of the DPS,
    /// which they follow until it is used: see `shows_buffs`.
    pub overlay_buffs: Option<bool>,
    /// Outside fights too, until they end.
    pub overlay_buffs_anytime: bool,
    pub overlay_buff_amounts: bool,
    pub overlay_buff_ring: Ring,
    /// The pity over the wish screen. It follows the DPS too, until it is used: see
    /// `shows_pity`.
    pub overlay_pity: Option<bool>,
    /// The count of Capturing Radiance, there too. It follows the pity until it is used: see
    /// `shows_radiance`.
    pub overlay_radiance: Option<bool>,
    /// Size of the game's picture when the overlay was last over it, for the preview.
    pub game_size: Option<[u32; 2]>,
    pub overlay_map: bool,
    /// Where its elements go. Tables come last in TOML: from this one on.
    pub overlay_layout: Layout,
    pub listing: Listing,
    /// What is left to take around the player. Off, the guide of a route is hidden too.
    pub overlay_chests: Chests,
    /// The overlay as a web page, for OBS.
    pub streaming: Streaming,
    pub presence: Presence,
    pub map: MapFilters,
    pub tools: Tools,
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
            stage_names: true,
            updates: true,
            news_read: None,
            // Those there were up to 0.1.3, which did not write it down.
            asked: ["discord", "overlay"].map(String::from).into(),
            announcements: true,
            closed_announcement: None,
            keep_fights: 90,
            keep_fights_chosen: false,
            closed_expiry: None,
            trails: true,
            sessions: true,
            count_shields: true,
            compact_buffs: false,
            show_walks: false,
            show_energy: true,
            show_auras: true,
            show_reactions: true,
            show_health: false,
            show_recharges: false,
            wonderland_timer: true,
            characters_by: Sort::default(),
            hidden_rarities: HiddenRarities::default(),
            export_folder: None,
            rotation: None,
            animations: true,
            tray: false,
            alerts: false,
            overlay: false,
            overlay_training: true,
            overlay_log: true,
            overlay_actions: None,
            overlay_buffs: None,
            overlay_buffs_anytime: true,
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
    /// Of the challenges and the Seelies seen in game, up to 0.1.5: they are puzzles since.
    #[serde(skip_serializing)]
    pub challenges: Option<bool>,
    pub puzzles: bool,
    /// Kinds of puzzles that do the opposite of `puzzles`.
    pub puzzles_apart: BTreeSet<u64>,
    /// `puzzles` then `puzzles_apart`, from before all of them were hidden at once.
    pub puzzles_aside: Option<(bool, BTreeSet<u64>)>,
    /// The points of the World Quests that the game has not opened yet.
    pub closed_quests: bool,
    pub trail: bool,
    /// Aaru's own route is wanted even when the site has one, whatever the material.
    pub complete_routes: bool,
    pub points: BTreeSet<u64>,
    /// Among them, the teleport points left out: they are on by default.
    pub gates_off: BTreeSet<u64>,
    /// Kinds of points hidden with their whole group, that come back with it.
    pub points_aside: BTreeSet<u64>,
    /// Kinds of chests and oculi left out. The Mora chests, too many, have their own switch, off
    /// by default: settings saved before it did not say whether they were wanted.
    pub hidden: BTreeSet<Kind>,
    pub mora: bool,
    /// Routes that the player keeps at hand: kinds of points, then those of players.
    pub favorite_labels: BTreeSet<u64>,
    pub favorite_routes: Vec<Listed>,
    /// Never saved. Shown whole, found or not, whatever the switches of the states say: the kinds
    /// of chests, then those of the official map.
    #[serde(skip)]
    pub whole: (BTreeSet<Kind>, BTreeSet<u64>),
}

impl Default for MapFilters {
    fn default() -> Self {
        Self {
            opened: true,
            likely_opened: true,
            unseen: true,
            challenges: None,
            puzzles: true,
            puzzles_apart: BTreeSet::new(),
            puzzles_aside: None,
            closed_quests: true,
            trail: true,
            complete_routes: false,
            points: BTreeSet::new(),
            gates_off: BTreeSet::new(),
            points_aside: BTreeSet::new(),
            hidden: BTreeSet::new(),
            mora: false,
            favorite_labels: BTreeSet::new(),
            favorite_routes: Vec::new(),
            whole: Default::default(),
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

    pub fn shows_kind(&self, kind: Kind) -> bool {
        match kind {
            Kind::Mora => self.mora,
            _ => !self.hidden.contains(&kind),
        }
    }

    pub fn turn_kind(&mut self, kind: Kind) {
        if kind == Kind::Mora {
            self.mora ^= true;
        } else if !self.hidden.remove(&kind) {
            self.hidden.insert(kind);
        }
    }

    pub fn add_kind(&mut self, kind: Kind) {
        if !self.shows_kind(kind) {
            self.turn_kind(kind);
        }
        self.whole.0.insert(kind);
    }

    pub fn add_puzzle(&mut self, label: u64) {
        if !self.shows_puzzle(label) {
            self.turn_puzzle(label);
        }
        self.whole.1.insert(label);
    }

    pub fn add_point(&mut self, label: u64) {
        if !self.shows_point(label) {
            self.turn_point(label);
        }
        self.whole.1.insert(label);
    }

    /// Among the points of this kind, those already found.
    pub fn shows_found(&self, label: u64) -> bool {
        self.opened || self.whole.1.contains(&label)
    }

    pub fn shows_puzzle(&self, label: u64) -> bool {
        self.puzzles != self.puzzles_apart.contains(&label)
    }

    pub fn turn_puzzle(&mut self, label: u64) {
        self.puzzles_aside = None;
        if !self.puzzles_apart.remove(&label) {
            self.puzzles_apart.insert(label);
        }
    }

    /// All kinds, those of the other worlds and the ones to come too. What the player had chosen
    /// comes back, or all of them.
    pub fn turn_puzzles(&mut self, on: bool) {
        let apart = std::mem::take(&mut self.puzzles_apart);
        if on {
            let before = self.puzzles_aside.take();
            (self.puzzles, self.puzzles_apart) = before.unwrap_or((true, BTreeSet::new()));
        } else {
            self.puzzles_aside = Some((self.puzzles, apart));
            self.puzzles = false;
        }
    }

    /// A whole group: hides what shows, or brings back what was hidden that way.
    pub fn turn_points(&mut self, group: &[u64]) {
        let shown: Vec<u64> = group
            .iter()
            .copied()
            .filter(|l| self.shows_point(*l))
            .collect();
        let turned: Vec<u64> = if shown.is_empty() {
            let aside = group.iter().copied();
            aside.filter(|l| self.points_aside.contains(l)).collect()
        } else {
            shown.clone()
        };
        self.forget_aside(group);
        for label in turned {
            self.turn_point(label);
        }
        self.points_aside.extend(shown);
    }

    /// The player chose again among them.
    pub fn forget_aside(&mut self, group: &[u64]) {
        self.points_aside.retain(|label| !group.contains(label));
    }

    /// Turned on by itself, unlike all of them together.
    pub fn picks_puzzle(&self, label: u64) -> bool {
        !self.puzzles && self.shows_puzzle(label)
    }

    pub fn shows_point(&self, label: u64) -> bool {
        match Gate::of_label(label) {
            Some(_) => !self.gates_off.contains(&label),
            None => self.points.contains(&label),
        }
    }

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
            .and_then(|text| Self::read(&text).ok())
            .unwrap_or_default()
    }

    fn read(text: &str) -> Result<Self, toml::de::Error> {
        let mut settings: Self = toml::from_str(text)?;
        if settings.keep_fights == 30 && !settings.keep_fights_chosen {
            settings.keep_fights = Self::default().keep_fights;
        }
        // Off by default up to 0.1.6. Those who turned them off after using them have a key.
        if settings.tools.key.is_empty() {
            settings.tools.on = true;
            settings.tools.by_default = true;
        }
        let map = &mut settings.map;
        if map.challenges.take() == Some(true) && !map.puzzles {
            let tasks = [Task::Challenge, Task::Seelie];
            map.puzzles_apart.extend(tasks.map(Task::label));
        }
        Ok(settings)
    }

    /// At launch. Written only over settings that were read: the first launch is known by their
    /// absence, and those of a newer version may come back.
    pub fn make_tools_key(&mut self) -> Result<()> {
        if !self.tools.make_key()? {
            return Ok(());
        }
        let text = file(FILE).and_then(|path| fs::read_to_string(path).ok());
        if text.is_some_and(|text| Self::read(&text).is_ok()) {
            self.save()?;
        }
        Ok(())
    }

    pub fn save(&self) -> Result<()> {
        let path = file(FILE).context("user folder not found")?;
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(&path, toml::to_string(self)?).with_context(|| path.display().to_string())
    }
}

fn user_folder() -> Option<PathBuf> {
    Some(match std::env::var_os("APPDATA") {
        Some(folder) => PathBuf::from(folder),
        None => PathBuf::from(std::env::var_os("HOME")?).join(".config"),
    })
}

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
