//! The game's stats, elements and buffs.

use aaru_core::account::gear::Stat;
use aaru_core::combat::Element;
use aaru_core::combat::buffs;
use aaru_core::combat::origins::Origin;
use aaru_core::combat::reactions::Reaction;
use aaru_core::lang::Lang;

use super::Text;

pub struct Stats {
    pub artifact_set: &'static str,
    pub all_elements: &'static str,
    pub resistance: &'static str,
    pub ignored_def: &'static str,
    pub attack_speed: &'static str,
    pub unknown_reaction: &'static str,
    pub attack: &'static str,
    pub skill: &'static str,
    pub burst: &'static str,
    pub passive: &'static str,
    pub other: &'static str,
    pub physical: &'static str,
    pub electro: &'static str,
    pub anemo: &'static str,
    pub geo: &'static str,
    pub hp: &'static str,
    pub atk: &'static str,
    pub def: &'static str,
    pub mastery: &'static str,
    pub crit_rate: &'static str,
    pub crit_damage: &'static str,
    pub recharge: &'static str,
    pub healing: &'static str,
    pub bonus: &'static str,
    pub reaction_short: &'static str,
    pub mastery_short: &'static str,
    pub recharge_short: &'static str,
    pub healing_short: &'static str,
    pub healing_received: &'static str,
    pub flat_damage: &'static str,
    /// Normal, charged, plunging, skill, burst.
    pub attacks: [&'static str; 5],
}

pub(super) static ENGLISH: Stats = Stats {
    artifact_set: "Set",
    all_elements: "Elemental DMG",
    resistance: "RES",
    ignored_def: "DEF ignored",
    attack_speed: "ATK SPD",
    unknown_reaction: "Unknown reaction",
    attack: "Attack",
    skill: "Skill",
    burst: "Burst",
    passive: "Passive",
    other: "Other",
    physical: "Physical",
    electro: "Electro",
    anemo: "Anemo",
    geo: "Geo",
    hp: "HP",
    atk: "ATK",
    def: "DEF",
    mastery: "Elemental Mastery",
    crit_rate: "CRIT Rate",
    crit_damage: "CRIT DMG",
    recharge: "Energy Recharge",
    healing: "Healing Bonus",
    bonus: "DMG",
    reaction_short: "React. DMG",
    mastery_short: "Mastery",
    recharge_short: "Recharge",
    healing_short: "Healing",
    healing_received: "Healing received",
    flat_damage: "Flat DMG",
    attacks: ["Normal", "Charged", "Plunging", "Skill", "Burst"],
};

pub(super) static FRENCH: Stats = Stats {
    artifact_set: "Set",
    all_elements: "DGT élémentaires",
    resistance: "RÉS",
    ignored_def: "DÉF ignorée",
    attack_speed: "Vitesse d'ATQ",
    unknown_reaction: "Réaction inconnue",
    attack: "Attaque",
    skill: "Compétence",
    burst: "Déchaînement",
    passive: "Passif",
    other: "Autre",
    physical: "Physique",
    electro: "Électro",
    anemo: "Anémo",
    geo: "Géo",
    hp: "PV",
    atk: "ATQ",
    def: "DÉF",
    mastery: "Maîtrise élémentaire",
    crit_rate: "Taux CRIT",
    crit_damage: "DGT CRIT",
    recharge: "Recharge d'énergie",
    healing: "Bonus de soins",
    bonus: "DGT",
    reaction_short: "DGT réac.",
    mastery_short: "Maîtrise",
    recharge_short: "Recharge",
    healing_short: "Soins",
    healing_received: "Soins reçus",
    flat_damage: "Dégâts plats",
    attacks: [
        "Normales",
        "Chargées",
        "Plongeantes",
        "Compétence",
        "Déchaînement",
    ],
};

impl Text {
    pub fn origin(&self, origin: Origin) -> &'static str {
        match origin {
            Origin::Attack => self.stats.attack,
            Origin::Skill => self.stats.skill,
            Origin::Burst => self.stats.burst,
            Origin::Passive => self.stats.passive,
            Origin::Other => self.stats.other,
        }
    }

    /// Where a buff comes from, beside its name. Reactions have theirs in the name.
    pub fn buff_origin(&self, origin: buffs::Origin) -> Option<String> {
        use buffs::Origin;
        let known = match origin {
            Origin::Attack => self.stats.attack,
            Origin::Skill => self.stats.skill,
            Origin::Burst => self.stats.burst,
            Origin::Passive => self.stats.passive,
            Origin::Constellation(rank) => return Some(format!("C{rank}")),
            Origin::Weapon(_) => self.weapon,
            Origin::Set(_) => self.stats.artifact_set,
            Origin::Resonance
            | Origin::Reaction
            | Origin::Moonsign
            | Origin::LeyLine
            | Origin::Benediction(_) => {
                return None;
            }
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
        self.stats_or(stats, "")
    }

    /// The same for the sum of several buffs: "CRIT DMG ?" when one amount is unknown.
    pub fn buff_total(&self, stats: &buffs::Stats) -> String {
        self.stats_or(stats, " ?")
    }

    fn stats_or(&self, stats: &buffs::Stats, unknown: &str) -> String {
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
                return format!("{label}{unknown}");
            };
            format!("{label} {}", self.buff_amount(stats[0], value))
        });
        parts.collect::<Vec<_>>().join(" · ")
    }

    /// "+45%"
    pub fn buff_amount(&self, stat: buffs::Stat, value: f32) -> String {
        if let buffs::Stat::ReactionMultiplier(_) = stat {
            let times = format!("×{}", (value * 100.0).round() / 100.0);
            return match self.lang {
                Lang::English => times,
                Lang::French => times.replace('.', ","),
            };
        }
        let sign = if value < 0.0 { '−' } else { '+' };
        let size = f64::from(value.abs());
        let amount = if stat.is_flat() {
            self.number(size)
        } else {
            self.short_percent(size)
        };
        format!("{sign}{amount}")
    }

    /// "2,797" and "+400", the second only if the fight changed it.
    pub fn figure(&self, figure: &buffs::Figure) -> (String, Option<String>) {
        let (value, seen) = if figure.stat.is_flat() {
            (self.number(figure.value.into()), 0.5)
        } else {
            (self.precise(figure.value), 0.0005)
        };
        let added =
            (figure.added.abs() >= seen).then(|| self.buff_amount(figure.stat, figure.added));
        (value, added)
    }

    /// What it changes, where the room is short: not for which attacks or which reaction.
    pub fn buff_label(&self, stat: buffs::Stat) -> String {
        match stat.parts().0 {
            buffs::Stat::ReactionDamage(_) => self.stats.reaction_short.into(),
            stat => self.buff_stat(&[stat]),
        }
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
                self.stats.all_elements
            }
            Stat::ElementResist(_) if stats.len() == 8 => self.stats.resistance,
            Stat::ElementDamage(_) | Stat::ElementResist(_) => {
                let what = match stats[0] {
                    Stat::ElementDamage(_) => self.stats.bonus,
                    _ => self.stats.resistance,
                };
                return match self.lang {
                    Lang::English => format!("{names} {what}"),
                    Lang::French => format!("{what} {names}"),
                };
            }
            Stat::ReactionDamage(reaction) => {
                let reaction = self.reaction(reaction);
                return match self.lang {
                    Lang::English => format!("{reaction} {}", self.stats.bonus),
                    Lang::French => format!("{} {reaction}", self.stats.bonus),
                };
            }
            Stat::ReactionMultiplier(reaction) => return self.reaction(reaction),
            // The game's own word.
            Stat::ReactionElevation(reaction) => {
                let reaction = self.reaction(reaction);
                return match self.lang {
                    Lang::English => format!("Elevated {reaction}"),
                    Lang::French => format!("Élévation {reaction}"),
                };
            }
            Stat::Atk | Stat::AtkRatio => self.stats.atk,
            Stat::Hp | Stat::HpRatio => self.stats.hp,
            Stat::Def | Stat::DefRatio => self.stats.def,
            Stat::IgnoredDef => self.stats.ignored_def,
            Stat::Mastery => self.stats.mastery_short,
            Stat::CritRate => self.stats.crit_rate,
            Stat::CritDamage => self.stats.crit_damage,
            Stat::Recharge => self.stats.recharge_short,
            Stat::Healing => self.stats.healing_short,
            Stat::HealingReceived => self.stats.healing_received,
            Stat::AttackSpeed => self.stats.attack_speed,
            Stat::Damage => self.stats.bonus,
            Stat::FlatDamage => self.stats.flat_damage,
            Stat::Limited(bonus, scope) => {
                let elements = scope.elements().map(|e| self.element(e));
                let elements: Vec<_> = elements.collect();
                let attacks = scope.attacks().map(|a| self.attack_kind(a));
                let attacks: Vec<_> = attacks.collect();
                // All five is what a character does itself: no need to list them.
                let attacks = attacks.join(", ");
                let every = scope.attacks().count() == self.stats.attacks.len();
                let reactions = scope.reactions().map(|r| self.reaction(r));
                let hits = [
                    reactions.collect::<Vec<_>>().join(", "),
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
            Stat::Resist => self.stats.resistance,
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
            Attack::Other => return self.stats.other,
        };
        self.stats.attacks[place]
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

    pub fn buff_against(&self, talent: &str) -> String {
        match self.lang {
            Lang::English => format!("enemies under {talent}"),
            Lang::French => format!("ennemis sous « {talent} »"),
        }
    }

    pub fn buff_level(&self, count: u32) -> String {
        let plural = if count == 1 { "" } else { "s" };
        match self.lang {
            Lang::English => format!("{count} stack{plural}"),
            Lang::French if count == 0 => "0 cumul".into(),
            Lang::French => format!("{count} cumul{plural}"),
        }
    }

    pub fn element(&self, element: Element) -> &'static str {
        match element {
            Element::Physical => self.stats.physical,
            Element::Pyro => "Pyro",
            Element::Hydro => "Hydro",
            Element::Dendro => "Dendro",
            Element::Electro => self.stats.electro,
            Element::Cryo => "Cryo",
            Element::Anemo => self.stats.anemo,
            Element::Geo => self.stats.geo,
            Element::Other(_) => self.stats.other,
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
            Reaction::Unknown(id) => return format!("{} {id}", self.stats.unknown_reaction),
        };
        match self.lang {
            Lang::English => english,
            Lang::French => french,
        }
        .into()
    }

    pub fn stat_name(&self, stat: Stat) -> String {
        if let Some(element) = stat.element() {
            return self.element_bonus(element);
        }
        match stat {
            Stat::Hp | Stat::HpPercent => self.stats.hp,
            Stat::BaseAttack | Stat::Attack | Stat::AttackPercent => self.stats.atk,
            Stat::Defense | Stat::DefensePercent => self.stats.def,
            Stat::ElementMastery => self.stats.mastery_short,
            Stat::ChargeEfficiency => self.stats.recharge_short,
            Stat::Critical => self.stats.crit_rate,
            Stat::CriticalHurt => self.stats.crit_damage,
            Stat::HealAdd => self.stats.healing_short,
            _ => self.stats.other,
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

    pub fn element_bonus(&self, element: Element) -> String {
        match self.lang {
            Lang::English => format!("{} {}", self.element(element), self.stats.bonus),
            Lang::French => format!("{} {}", self.stats.bonus, self.element(element)),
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
}
