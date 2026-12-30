//! Which past fights are listed. The others are hidden, never erased.

use std::collections::BTreeSet;

use aaru_core::combat::endgame::Endgame;
use aaru_core::combat::history::Summary;
use serde::{Deserialize, Serialize};

use crate::text::Text;

/// Where a fight took place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    /// The open world and domains, or not known: Aaru did not always note it.
    Elsewhere,
    Abyss,
    Theater,
    Stygian,
    Wonderland,
}

impl Place {
    pub const ALL: [Self; 5] = [
        Self::Elsewhere,
        Self::Abyss,
        Self::Theater,
        Self::Stygian,
        Self::Wonderland,
    ];

    pub fn of(endgame: Option<Endgame>) -> Self {
        match endgame {
            None => Self::Elsewhere,
            Some(Endgame::Abyss { .. }) => Self::Abyss,
            Some(Endgame::Theater) => Self::Theater,
            Some(Endgame::Stygian(_)) => Self::Stygian,
            Some(Endgame::Wonderland) => Self::Wonderland,
        }
    }

    /// The mode on its own, for its name.
    pub fn mode(self) -> Option<Endgame> {
        Some(match self {
            Self::Elsewhere => return None,
            Self::Abyss => Endgame::Abyss {
                floor: 0,
                chamber: 0,
            },
            Self::Theater => Endgame::Theater,
            Self::Stygian => Endgame::Stygian(None),
            Self::Wonderland => Endgame::Wonderland,
        })
    }
}

/// The lengths listed, in seconds, both ends included.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lengths {
    pub from: u32,
    pub to: u32,
}

impl Default for Lengths {
    fn default() -> Self {
        Self::from(0)
    }
}

impl Lengths {
    /// The end of the slider: from there on, there is no limit.
    pub const MOST: u32 = 300;
    pub const STEP: u32 = 5;

    pub const fn from(from: u32) -> Self {
        Self {
            from,
            to: Self::MOST,
        }
    }

    /// As the list writes it: a fight shown as 120.0 s did last two minutes.
    pub fn holds(self, seconds: f64) -> bool {
        let seconds = (seconds * 10.).round() / 10.;
        seconds >= self.from.into() && (self.to >= Self::MOST || seconds <= self.to.into())
    }

    /// The two ends as they were set: the one that moves stops before the other.
    pub fn set(self, from: u32, to: u32) -> Self {
        if to >= from + Self::STEP {
            Self { from, to }
        } else if to == self.to {
            let from = to.saturating_sub(Self::STEP);
            Self { from, to }
        } else {
            let to = (from + Self::STEP).min(Self::MOST);
            let from = to - Self::STEP;
            Self { from, to }
        }
    }

    /// `None` for all of them.
    pub fn label(self, text: &Text) -> Option<String> {
        let Self { from, to } = self;
        match (from, to) {
            (0, Self::MOST) => None,
            (_, Self::MOST) => Some(text.at_least(from)),
            (0, _) => Some(text.at_most(to)),
            _ => Some(format!("{} – {}", text.length(from), text.length(to))),
        }
    }
}

/// What is done with the fights against an enemy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Treatment {
    /// The lengths and places decide.
    Usual,
    /// Hidden, unless another enemy was there.
    Hidden,
    Shown,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Listing {
    pub hidden: BTreeSet<Place>,
    pub hidden_enemies: BTreeSet<u64>,
    /// Their fights are listed whatever the rest says.
    pub shown_enemies: BTreeSet<u64>,
    /// A table, so last in TOML.
    pub lengths: Lengths,
}

impl Listing {
    /// `seconds` as the lists show them.
    pub fn holds(&self, fight: &Summary, seconds: f64) -> bool {
        let mut enemies = fight.enemies.iter().map(|(id, _)| id);
        if enemies.clone().any(|id| self.shown_enemies.contains(id)) {
            return true;
        }
        let known = !fight.enemies.is_empty();
        self.lengths.holds(seconds)
            && !self.hidden.contains(&Place::of(fight.endgame))
            && !(known && enemies.all(|id| self.hidden_enemies.contains(id)))
    }

    pub fn treatment(&self, enemy: u64) -> Treatment {
        if self.shown_enemies.contains(&enemy) {
            Treatment::Shown
        } else if self.hidden_enemies.contains(&enemy) {
            Treatment::Hidden
        } else {
            Treatment::Usual
        }
    }

    pub fn treat(&mut self, enemies: &[u64], treatment: Treatment) {
        for enemy in enemies {
            self.hidden_enemies.remove(enemy);
            self.shown_enemies.remove(enemy);
        }
        match treatment {
            Treatment::Usual => {}
            Treatment::Hidden => self.hidden_enemies.extend(enemies),
            Treatment::Shown => self.shown_enemies.extend(enemies),
        }
    }

    pub fn toggle(&mut self, place: Place) {
        if !self.hidden.remove(&place) {
            self.hidden.insert(place);
        }
    }
}

#[cfg(test)]
mod tests {
    use aaru_core::lang::Lang;

    use super::*;

    #[test]
    fn both_ends_are_included() {
        let runs = Lengths::from(120);
        assert!(!runs.holds(119.9));
        // Written 120.0 s.
        assert!(runs.holds(119.96));
        assert!(runs.holds(4_000.));
        let short = Lengths { from: 0, to: 30 };
        assert!(short.holds(0.) && short.holds(30.));
        assert!(!short.holds(30.1));
    }

    #[test]
    fn an_end_stops_before_the_other() {
        let before = Lengths { from: 60, to: 120 };
        let set = |from, to| {
            let Lengths { from, to } = before.set(from, to);
            (from, to)
        };
        assert_eq!(set(30, 120), (30, 120));
        assert_eq!(set(120, 120), (115, 120));
        assert_eq!(set(60, 60), (60, 65));
        let most = Lengths::MOST;
        let last = Lengths::from(most - 5).set(most, most);
        assert_eq!(last, Lengths::from(most - 5));
        assert_eq!(Lengths { from: 0, to: 5 }.set(0, 0).to, 5);
    }

    #[test]
    fn the_lengths_say_what_is_kept() {
        let text = Text::of(Lang::English);
        let label = |from, to| Lengths { from, to }.label(text);
        assert_eq!(label(0, Lengths::MOST), None);
        assert_eq!(label(120, Lengths::MOST).unwrap(), "2 min+");
        assert_eq!(label(0, 95).unwrap(), "Up to 1 min 35");
        assert_eq!(label(30, 60).unwrap(), "30 s – 1 min");
    }

    fn fight(endgame: Option<Endgame>, enemies: &[u64]) -> Summary {
        Summary {
            at: 1,
            seconds: 1.0,
            total: 1.0,
            enemies: enemies.iter().map(|id| (*id, 1)).collect(),
            characters: Vec::new(),
            lent: Vec::new(),
            endgame,
            shields: None,
            timed: None,
            timed_shields: None,
        }
    }

    #[test]
    fn a_fight_needs_both_its_place_and_its_length() {
        let stygian = fight(Some(Endgame::Stygian(None)), &[]);
        let outside = fight(None, &[]);
        assert!(Listing::default().holds(&outside, 0.5));
        let mut listing = Listing {
            lengths: Lengths::from(30),
            ..Listing::default()
        };
        listing.toggle(Place::Elsewhere);
        assert!(listing.holds(&stygian, 45.));
        assert!(!listing.holds(&stygian, 12.));
        assert!(!listing.holds(&outside, 45.));
        listing.toggle(Place::Elsewhere);
        assert!(listing.holds(&outside, 45.));
    }

    #[test]
    fn enemies_can_be_hidden_or_always_shown() {
        let mut listing = Listing {
            lengths: Lengths::from(30),
            ..Listing::default()
        };
        listing.treat(&[1, 2], Treatment::Hidden);
        assert!(!listing.holds(&fight(None, &[1, 2]), 45.));
        // Something else was there.
        assert!(listing.holds(&fight(None, &[1, 3]), 45.));
        // Appeared before Aaru started.
        assert!(listing.holds(&fight(None, &[]), 45.));
        listing.treat(&[3], Treatment::Shown);
        listing.toggle(Place::Elsewhere);
        assert!(listing.holds(&fight(None, &[1, 3]), 2.));
        listing.treat(&[3], Treatment::Hidden);
        assert_eq!(listing.treatment(3), Treatment::Hidden);
        assert!(!listing.shown_enemies.contains(&3));
        listing.treat(&[1, 2, 3], Treatment::Usual);
        assert!(listing.hidden_enemies.is_empty());
    }

    #[test]
    fn each_mode_has_its_place() {
        for place in Place::ALL {
            assert_eq!(Place::of(place.mode()), place);
        }
    }
}
