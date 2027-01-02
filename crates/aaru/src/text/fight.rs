//! One fight.

use aaru_core::combat::reactions::Reaction;
use aaru_core::combat::{Aura, Cause, Element, Special};
use aaru_core::lang::Lang;

use super::Text;

pub struct Fight {
    pub name: &'static str,
    pub new_fight: &'static str,
    pub coop: &'static str,
    pub totals_only: &'static str,
    pub first_to_last: &'static str,
    pub on_timer: &'static str,
    pub buffs: &'static str,
    pub unknown_buff: &'static str,
    /// About a hit.
    pub no_buff: &'static str,
    pub stats_on_impact: &'static str,
    pub partial_stat: &'static str,
    pub untold_stats: &'static str,
    pub at_most: &'static str,
    pub off_field: &'static str,
    pub on_cryo: &'static str,
    pub some_attacks: &'static str,
    pub some_enemies: &'static str,
    pub resistances: &'static str,
    pub self_inflicted: &'static str,
    pub healing: &'static str,
    pub food: &'static str,
    pub other_healing: &'static str,
    /// Columns of the healing: HP gained, HP given for nothing, how many times.
    pub hp_restored: &'static str,
    pub not_received: &'static str,
    pub heals: &'static str,
    pub absorbed: &'static str,
    pub on_shield: &'static str,
    pub in_dps: &'static str,
    pub not_in_dps: &'static str,
    pub reactions: &'static str,
    pub unknown_target: &'static str,
    pub hits: &'static str,
    pub hit: &'static str,
    pub click_hit: &'static str,
    pub recent: &'static str,
    pub biggest: &'static str,
    pub crit: &'static str,
    pub best_hit: &'static str,
    pub taken: &'static str,
    pub timeline: &'static str,
    pub on_field: &'static str,
    /// What the timeline shows: how to choose it, then how to go back.
    pub range: &'static str,
    pub zoom: &'static str,
    pub whole: &'static str,
    pub whole_short: &'static str,
    pub triggered: &'static str,
    pub energy: &'static str,
    pub auras: &'static str,
    pub health: &'static str,
    pub recharges: &'static str,
    pub ready: &'static str,
    pub reset: &'static str,
    pub rotation: &'static str,
    pub walk_cancels: &'static str,
    pub copy_gcsim: &'static str,
    pub copy_rotation: &'static str,
    pub export_fight: &'static str,
    pub with_gear: &'static str,
    pub gcsim_unknown: &'static str,
    pub dodges: &'static str,
    pub away: &'static str,
    pub no_hits_detail: &'static str,
}

pub(super) static ENGLISH: Fight = Fight {
    name: "Fight",
    new_fight: "New fight",
    coop: "co-op",
    totals_only: "Only the totals of this fight are left: its details were deleted, or it dates from before Aaru kept them.",
    first_to_last: "from first to last hit",
    on_timer: "on the stage's timer",
    buffs: "Buffs and debuffs",
    unknown_buff: "Unknown effect",
    no_buff: "Nothing active",
    stats_on_impact: "Stats when it landed",
    partial_stat: "Without a buff whose amount is unknown",
    untold_stats: "Includes 20% of base HP, ATK and DEF, given by the game without saying why",
    at_most: "(max)",
    off_field: "off field",
    on_cryo: "enemies with Cryo",
    some_attacks: "some attacks",
    some_enemies: "some enemies",
    resistances: "Resistances",
    self_inflicted: "Self-inflicted",
    healing: "Healing",
    food: "Food",
    other_healing: "Other",
    hp_restored: "HP restored",
    not_received: "Not received",
    heals: "Heals",
    absorbed: "Shields and locked HP",
    on_shield: "no HP",
    in_dps: "included in DPS",
    not_in_dps: "not in DPS",
    reactions: "Reactions and environment",
    unknown_target: "Unknown target",
    hits: "Hits",
    hit: "Hit",
    click_hit: "Click for the details",
    recent: "Recent",
    biggest: "Biggest",
    crit: "Crit",
    best_hit: "Best hit",
    taken: "Damage taken",
    timeline: "Timeline",
    on_field: "on the field",
    range: "Part of the fight shown",
    zoom: "Or on the timeline: Ctrl + wheel to zoom, drag to move.",
    whole: "Show the whole fight",
    whole_short: "Whole fight",
    triggered: "Reactions",
    energy: "Energy",
    auras: "Elements on the enemy",
    health: "HP",
    recharges: "Skill cooldowns",
    ready: "ready",
    reset: "Reset",
    rotation: "Rotation",
    walk_cancels: "Walk cancels",
    copy_gcsim: "Copy for gcsim",
    copy_rotation: "Copy rotation",
    export_fight: "Export",
    with_gear: "With gear",
    gcsim_unknown: "gcsim does not know yet:",
    dodges: "Dashes",
    away: "Away from enemies",
    no_hits_detail: "Statistics appear with your first hit.",
};

pub(super) static FRENCH: Fight = Fight {
    name: "Combat",
    new_fight: "Nouveau combat",
    coop: "coop",
    totals_only: "Il ne reste que les totaux de ce combat : son détail a été supprimé, ou il date d'avant qu'Aaru ne le garde.",
    first_to_last: "du premier au dernier coup",
    on_timer: "sur le chrono du stage",
    buffs: "Buffs et debuffs",
    unknown_buff: "Effet inconnu",
    no_buff: "Rien d'actif",
    stats_on_impact: "Stats à l'impact",
    partial_stat: "Sans un buff dont le montant est inconnu",
    untold_stats: "Dont 20 % des PV, de l'ATQ et de la DÉF de base, donnés par le jeu sans dire pourquoi",
    at_most: "(max.)",
    off_field: "hors terrain",
    on_cryo: "ennemis sous Cryo",
    some_attacks: "certaines attaques",
    some_enemies: "certains ennemis",
    resistances: "Résistances",
    self_inflicted: "Auto-infligés",
    healing: "Soins",
    food: "Nourriture",
    other_healing: "Autre",
    hp_restored: "PV rendus",
    not_received: "Non reçus",
    heals: "Nombre",
    absorbed: "Boucliers et PV bloqués",
    on_shield: "sans PV",
    in_dps: "comptés dans le DPS",
    not_in_dps: "hors DPS",
    reactions: "Réactions et environnement",
    unknown_target: "Cible inconnue",
    hits: "Coups",
    hit: "Coup",
    click_hit: "Cliquer pour le détail",
    recent: "Récents",
    biggest: "Plus gros",
    crit: "Critique",
    best_hit: "Meilleur coup",
    taken: "Dégâts subis",
    timeline: "Timeline",
    on_field: "sur le terrain",
    range: "Partie du combat affichée",
    zoom: "Ou sur la timeline : Ctrl + molette pour zoomer, glisser pour se déplacer.",
    whole: "Revoir tout le combat",
    whole_short: "Tout le combat",
    triggered: "Réactions",
    energy: "Énergie",
    auras: "Éléments sur l'ennemi",
    health: "PV",
    recharges: "Recharge des compétences",
    ready: "prête",
    reset: "Remise à zéro",
    rotation: "Rotation",
    walk_cancels: "Walk cancels",
    copy_gcsim: "Copier pour gcsim",
    copy_rotation: "Copier la rotation",
    export_fight: "Exporter",
    with_gear: "Avec le stuff",
    gcsim_unknown: "gcsim ne connaît pas encore :",
    dodges: "Esquives",
    away: "Loin des ennemis",
    no_hits_detail: "Les statistiques arrivent au premier coup porté.",
};

impl Text {
    pub fn counted(&self, timed: bool) -> &'static str {
        if timed {
            self.fight.on_timer
        } else {
            self.fight.first_to_last
        }
    }
}

impl Text {
    /// The game's own names for what replaces energy.
    pub fn special_energy(&self, special: Special) -> &'static str {
        match (special.key, self.lang) {
            ("fighting_spirit", Lang::English) => "Fighting Spirit",
            ("fighting_spirit", Lang::French) => "Ferveur guerrière",
            ("serpents_subtlety", Lang::English) => "Serpent's Subtlety",
            ("serpents_subtlety", Lang::French) => "Finesse serpentine",
            _ => self.fight.energy,
        }
    }

    pub fn aura(&self, aura: Aura) -> String {
        let element = match aura {
            Aura::Pyro => Element::Pyro,
            Aura::Hydro => Element::Hydro,
            Aura::Cryo => Element::Cryo,
            Aura::Electro => Element::Electro,
            Aura::Dendro => Element::Dendro,
            Aura::Quicken => return self.reaction(Reaction::Quicken),
            Aura::Frozen => return self.reaction(Reaction::Frozen),
            Aura::Burning => return self.reaction(Reaction::Burning),
            Aura::BurningFuel => {
                let name = match self.lang {
                    Lang::English => "Burning Dendro",
                    Lang::French => "Dendro en feu",
                };
                return name.into();
            }
        };
        self.element(element).into()
    }

    /// What is left of an element, before then after: "0.80 → 0.40 U".
    pub fn units(&self, left: &[f32]) -> String {
        let left: Vec<String> = left.iter().map(|left| format!("{left:.2}")).collect();
        let left = format!("{} U", left.join(" → "));
        match self.lang {
            Lang::English => left,
            Lang::French => left.replace('.', ","),
        }
    }

    pub fn still(&self, seconds: f32) -> String {
        let seconds = self.one_decimal(seconds);
        match self.lang {
            Lang::English => format!("{seconds} s left"),
            Lang::French => format!("encore {seconds} s"),
        }
    }

    pub fn burst_cooling(&self, seconds: f32) -> String {
        let left = self.still(seconds);
        match self.lang {
            Lang::English => format!("Burst cooldown: {left}"),
            Lang::French => format!("Recharge du déchaînement : {left}"),
        }
    }

    pub fn burst_back(&self, seconds: f32) -> String {
        let seconds = self.one_decimal(seconds);
        match self.lang {
            Lang::English => format!("Burst off cooldown for {seconds} s"),
            Lang::French => format!("Déchaînement rechargé depuis {seconds} s"),
        }
    }

    /// For a burst stronger with more: `full` is how long it stayed full, unused.
    pub fn burst_at(&self, amount: f32, max: f32, full: Option<f32>) -> String {
        let [amount, max] = [amount, max].map(|v| self.number(f64::from((v + 0.01).floor())));
        let mut words = match self.lang {
            Lang::English => format!("Burst used at {amount} / {max}"),
            Lang::French => format!("Déchaînement lancé à {amount} / {max}"),
        };
        if let Some(full) = full {
            let full = self.one_decimal(full);
            words += &match self.lang {
                Lang::English => format!(", ready and full for {full} s"),
                Lang::French => format!(", prêt et plein depuis {full} s"),
            };
        }
        words
    }

    /// `without`: the part of it that was spent without the energy.
    pub fn burst_late(&self, seconds: f32, without: f32) -> String {
        let late = self.one_decimal(seconds);
        let mut words = match self.lang {
            Lang::English => format!("Burst used {late} s after its cooldown"),
            Lang::French => format!("Déchaînement lancé {late} s après sa recharge"),
        };
        if without >= 0.05 {
            let without = self.one_decimal(without);
            words += &match self.lang {
                Lang::English => format!(", {without} s of it without the energy"),
                Lang::French => format!(", dont {without} s sans l'énergie"),
            };
        }
        words
    }

    /// When the start is worked out.
    pub fn still_about(&self, seconds: f32) -> String {
        let seconds = self.one_decimal(seconds);
        match self.lang {
            Lang::English => format!("about {seconds} s left"),
            Lang::French => format!("encore {seconds} s environ"),
        }
    }

    pub fn reset_by(&self, weapon: &str) -> String {
        match self.lang {
            Lang::English => format!("Reset: {weapon}"),
            Lang::French => format!("Remise à zéro : {weapon}"),
        }
    }

    /// "3 Cryo particles", "1 orb": without an element, it is clear.
    pub fn pickup(&self, cause: Cause, count: usize) -> String {
        let (orb, element) = match cause {
            Cause::Orb(element) => (true, element),
            Cause::Particle(element) => (false, element),
            _ => return self.fight.energy.into(),
        };
        let s = if count > 1 { "s" } else { "" };
        let name = |element: Element| self.element(element);
        let element = element.map(name);
        match self.lang {
            Lang::English => {
                let kind = if orb { "orb" } else { "particle" };
                let element = element.unwrap_or("clear");
                format!("{count} {element} {kind}{s}")
            }
            Lang::French => {
                let kind = if orb { "orbe" } else { "particule" };
                match element {
                    Some(element) => format!("{count} {kind}{s} {element}"),
                    None => format!("{count} {kind}{s} neutre{s}"),
                }
            }
        }
    }

    /// Too close on the chart to be told apart.
    pub fn hits_at_once(&self, count: usize) -> String {
        match self.lang {
            Lang::English => format!("{count} hits at once"),
            Lang::French => format!("{count} coups groupés"),
        }
    }

    pub fn more_hits(&self, count: usize) -> String {
        let s = if count > 1 { "s" } else { "" };
        match self.lang {
            Lang::English => format!("+ {count} more hit{s}"),
            Lang::French => format!("+ {count} autre{s} coup{s}"),
        }
    }

    /// Particles and orbs that a full gauge could not take.
    pub fn wasted(&self, count: usize) -> String {
        let s = if count > 1 { "s" } else { "" };
        match self.lang {
            Lang::English => format!("{count} wasted, already full"),
            Lang::French => format!("{count} perdue{s}, jauge déjà pleine"),
        }
    }
}
