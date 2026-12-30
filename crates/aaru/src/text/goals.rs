//! To do: the goals, and what they need.

use aaru_core::lang::Lang;

use super::Text;

pub struct Goals {
    pub empty: &'static str,
    pub empty_detail: &'static str,
    pub goal: &'static str,
    pub set_goal: &'static str,
    pub edit_goal: &'static str,
    pub remove_goal: &'static str,
    pub goal_reached: &'static str,
    pub can_be_raised: &'static str,
    pub move_up: &'static str,
    pub move_down: &'static str,
    pub talents: &'static str,
    pub character_exp: &'static str,
    pub weapon_exp: &'static str,
    pub add_character: &'static str,
}

pub(super) static ENGLISH: Goals = Goals {
    empty: "Nothing to do yet",
    empty_detail: "Add a character here, or set a goal on their page.",
    goal: "Goal",
    set_goal: "Set a goal",
    edit_goal: "Change the goal",
    remove_goal: "Remove the goal",
    goal_reached: "Reached",
    can_be_raised: "Ready to raise",
    move_up: "Higher priority",
    move_down: "Lower priority",
    talents: "Talents",
    character_exp: "Character EXP",
    weapon_exp: "Weapon EXP",
    add_character: "Add a character",
};

pub(super) static FRENCH: Goals = Goals {
    empty: "Rien à faire pour l'instant",
    empty_detail: "Ajoute un perso ici, ou fixe un objectif sur sa fiche.",
    goal: "Objectif",
    set_goal: "Fixer un objectif",
    edit_goal: "Modifier l'objectif",
    remove_goal: "Retirer l'objectif",
    goal_reached: "Atteint",
    can_be_raised: "Prêt à monter",
    move_up: "Plus prioritaire",
    move_down: "Moins prioritaire",
    talents: "Aptitudes",
    character_exp: "EXP de personnage",
    weapon_exp: "EXP d'arme",
    add_character: "Ajouter un perso",
};

impl Text {
    /// Materials a goal still needs.
    pub fn missing(&self, count: usize) -> String {
        match (self.lang, count) {
            (Lang::English, 1) => "1 material missing".into(),
            (Lang::French, 1) => "Il manque 1 matériau".into(),
            (Lang::English, _) => format!("{count} materials missing"),
            (Lang::French, _) => format!("Il manque {count} matériaux"),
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
}
