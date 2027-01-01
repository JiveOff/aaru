//! Skirk. In Seven-Phase Flash, her normal and charged attacks deal Cryo.

use super::scene::{Scene, Strike};
use super::stats::Sheet;
use super::{Attack, Recipe};
use crate::file::{Blow, What, hash};
use crate::tables::Tables;

const KEY: &str = "Skirk";
const FINALE: &str = "FinaleOfTheDeepGalleries";
/// The crystal blades of her first constellation.
const BLADES: [u64; 2] = [2_632_632_086, 1_189_238_326];
const BLADE: f64 = 5.0;
/// Her second constellation gives ATK with Havoc: Extinction, the burst of the stance. It is
/// the only trace of it: below, the hits it raises are not worked out.
const EXTINCTION: &str = "Avatar_SkirkNew_ElementalBurst";
const EXTINCTION_SKILL: u64 = 11_147;
const EXTINCTION_MS: i64 = 15_000;

/// Time for a blade to land, and for a charged attack to hit.
const FLIGHT: i64 = 1500;
/// Between two slashes of Havoc: Ruin.
const SLASH_GAP: i64 = 1500;
const FINALE_MS: i64 = 6000;
const CROSSING_MS: i64 = 20_000;
/// By how many of the others dealt Hydro or Cryo.
const CROSSING_NORMAL: [f64; 4] = [1.0, 1.1, 1.2, 1.7];
const CROSSING_BURST: [f64; 4] = [1.0, 1.05, 1.15, 1.6];

pub(super) struct Rules<'s, 'a> {
    scene: &'s Scene<'a>,
    name: &'a str,
    sheet: &'s Sheet<'a>,
    auto: &'s [f64],
    skill: &'s [f64],
    burst: &'s [f64],
    /// When ATK and CRIT DMG of blades are read, by cast.
    casts: Vec<Cast>,
}

struct Cast {
    at: i64,
    charged: bool,
    read: i64,
}

impl<'s, 'a> Rules<'s, 'a> {
    pub fn new(scene: &'s Scene<'a>, tables: &'s Tables) -> Option<Self> {
        let team = &scene.file.team;
        let name = team.iter().find(|m| m.key.as_deref() == Some(KEY))?;
        let sheet = scene.sheet(&name.name)?;
        let element = |element: &str| {
            let of = |m: &crate::file::Member| {
                let kind = tables.characters.get(m.key.as_deref()?)?;
                kind.element.clone()
            };
            team.iter()
                .filter(|m| of(m).as_deref() == Some(element))
                .count()
        };
        let (hydro, cryo) = (element("hydro"), element("cryo"));
        let together = hydro > 0 && cryo > 0 && hydro + cryo == team.len();
        let character = sheet.character;
        let up = |needed: u32| {
            if character.constellation >= needed {
                3
            } else {
                0
            }
        };
        let levels = &character.talent;
        let skill = levels.skill + up(5) + u32::from(together);
        let mut rules = Self {
            scene,
            name: &name.name,
            sheet,
            auto: tables.talent(KEY, "auto", levels.auto)?,
            skill: tables.talent(KEY, "skill", skill)?,
            burst: tables.talent(KEY, "burst", levels.burst + up(3))?,
            casts: Vec::new(),
        };
        rules.casts = rules.casts();
        Some(rules)
    }

    pub fn owns(&self, blow: &Blow) -> bool {
        blow.from.as_deref() == Some(self.name)
    }

    fn casts(&self) -> Vec<Cast> {
        let events = self.scene.file.events.iter();
        let casts = events.filter_map(|event| {
            let charged = match &event.what {
                What::Move { by, action } if by == self.name && action == "charged" => true,
                What::Press { by, action, .. }
                    if by == self.name && (action == "skill" || action == "burst") =>
                {
                    false
                }
                _ => return None,
            };
            let lands = |strike: &&Strike| {
                strike.t >= event.t && strike.blow.action.as_deref() == Some("charged")
            };
            let first = self.own().find(lands).filter(|_| charged);
            Some(Cast {
                at: event.t,
                charged,
                read: first.map_or(event.t + 1, |strike| strike.t),
            })
        });
        casts.collect()
    }

    fn own(&self) -> impl DoubleEndedIterator<Item = &'s Strike<'a>> {
        self.scene.strikes.iter().filter(|s| self.owns(s.blow))
    }

    pub fn recipe(&self, place: usize) -> Option<Recipe> {
        let strike = self.scene.strikes.get(place)?;
        let blow = strike.blow;
        if is_blade(blow) {
            return Some(Recipe {
                attack: Attack::Charged,
                multiplier: BLADE,
                bonus: 0.0,
                launched: self.launch(strike.t, |_| true).map_or(strike.t, |c| c.read),
            });
        }
        if blow.origin.as_deref() == Some("burst") {
            return self.ruin(place, strike);
        }
        let flash = blow.element.as_deref() == Some("cryo");
        match blow.action.as_deref()? {
            "normal" => self.normal(place, strike, flash),
            "charged" => Some(Recipe {
                attack: Attack::Charged,
                multiplier: *if flash {
                    self.skill.get(7)
                } else {
                    self.auto.get(6)
                }?,
                bonus: 0.0,
                launched: self
                    .launch(strike.t, |c| c.charged)
                    .map_or(strike.t, |c| c.at),
            }),
            _ => None,
        }
    }

    fn launch(&self, t: i64, kind: impl Fn(&Cast) -> bool) -> Option<&Cast> {
        let recent = |cast: &&Cast| cast.at <= t && t - cast.at <= FLIGHT && kind(cast);
        self.casts.iter().rev().find(recent)
    }

    fn normal(&self, place: usize, strike: &Strike, flash: bool) -> Option<Recipe> {
        let step = strike.blow.step?.checked_sub(1)?;
        let (talent, params) = if flash {
            (self.skill, [0, 1, 2, 4, 6])
        } else {
            (self.auto, [0, 1, 2, 4, 5])
        };
        let mut multiplier = *talent.get(*params.get(step)?)?;
        let mut bonus = self.finale(place, strike.t, is_burst);
        if flash {
            multiplier *= CROSSING_NORMAL[self.crossing(place, strike.t)];
            bonus += self.extinction(place, strike.t)?;
        }
        Some(Recipe {
            attack: Attack::Normal,
            multiplier,
            bonus,
            launched: strike.t,
        })
    }

    /// Havoc: Ruin, five slashes and a last one.
    fn ruin(&self, place: usize, strike: &Strike) -> Option<Recipe> {
        let mut first = strike.t;
        let mut slash = 0;
        let before = self.scene.strikes.iter().take(place).rev();
        for earlier in before.filter(|s| self.owns(s.blow) && is_burst(s.blow)) {
            if first - earlier.t > SLASH_GAP {
                break;
            }
            first = earlier.t;
            slash += usize::from(earlier.blow.to == strike.blow.to);
        }
        let own = match slash {
            0..5 => self.burst.first()?,
            5 => self.burst.get(1)?,
            _ => return None,
        };
        let most = if self.sheet.character.constellation >= 2 {
            22.0
        } else {
            12.0
        };
        let points = (self.spent(first)? - 50.0).clamp(0.0, most);
        let multiplier = own + points * self.burst.get(2)?;
        Some(Recipe {
            attack: Attack::Burst,
            multiplier: multiplier * CROSSING_BURST[self.crossing(place, strike.t)],
            bonus: self.finale(place, strike.t, |blow| {
                blow.action.as_deref() == Some("normal")
            }),
            launched: strike.t,
        })
    }

    /// The Serpent's Subtlety that the burst took.
    fn spent(&self, first: i64) -> Option<f64> {
        let events = self.scene.file.events.iter().rev();
        let mut around = events.filter(|e| (first - 4000..=first + 300).contains(&e.t));
        around.find_map(|event| match &event.what {
            What::SpecialEnergy(level) if level.of == self.name => level
                .change
                .filter(|change| *change < 0.0)
                .map(|change| -change),
            _ => None,
        })
    }

    /// Four pieces of Finale of the Deep Galleries: she never has Energy. Normal attacks and
    /// bursts each stop the bonus of the other.
    fn finale(&self, place: usize, t: i64, stops: impl Fn(&Blow) -> bool) -> f64 {
        let stopped = self
            .since(place, t - FINALE_MS)
            .any(|s| self.owns(s.blow) && stops(s.blow));
        if self.sheet.wears(FINALE, 4) && !stopped {
            0.6
        } else {
            0.0
        }
    }

    /// The hits before this one, back to a time.
    fn since(&self, place: usize, from: i64) -> impl Iterator<Item = &Strike<'a>> {
        let before = self.scene.strikes.iter().take(place).rev();
        before.take_while(move |strike| strike.t >= from)
    }

    /// Stacks of Death's Crossing.
    fn crossing(&self, place: usize, t: i64) -> usize {
        let others = self.since(place, t - CROSSING_MS).filter(|strike| {
            !self.owns(strike.blow)
                && matches!(strike.blow.element.as_deref(), Some("hydro" | "cryo"))
        });
        let names: std::collections::HashSet<_> = others.map(|s| &s.blow.from).collect();
        names.len().min(3)
    }

    /// What Havoc: Extinction adds to the first ten normal hits in the stance. `None` if it
    /// was maybe used.
    fn extinction(&self, place: usize, t: i64) -> Option<f64> {
        let mut unsure = false;
        let mut given = None;
        for event in &self.scene.file.events {
            match &event.what {
                What::Buff(buff)
                    if buff.to == self.name
                        && buff.ability.hash() == Some(hash(EXTINCTION))
                        && event.t < t
                        && buff.until.is_none_or(|until| t <= until) =>
                {
                    given = Some(event.t);
                }
                What::Press { by, skill, .. } if by == self.name => {
                    unsure |= *skill == Some(EXTINCTION_SKILL)
                        && (0..EXTINCTION_MS).contains(&(t - event.t));
                }
                _ => {}
            }
        }
        let Some(at) = given else {
            let told = self.sheet.character.constellation >= 2;
            return (told || !unsure).then_some(0.0);
        };
        let raised = self.since(place, at).filter(|strike| {
            self.owns(strike.blow)
                && strike.blow.action.as_deref() == Some("normal")
                && strike.blow.element.as_deref() == Some("cryo")
        });
        if raised.count() >= 10 {
            return Some(0.0);
        }
        let absorbed = self
            .own()
            .filter(|s| is_blade(s.blow) && (s.t - at).abs() <= 900);
        self.burst.get(3 + absorbed.count().min(3)).copied()
    }
}

fn is_blade(blow: &Blow) -> bool {
    blow.ability
        .hash()
        .is_some_and(|hash| BLADES.contains(&hash))
}

fn is_burst(blow: &Blow) -> bool {
    blow.origin.as_deref() == Some("burst")
}
