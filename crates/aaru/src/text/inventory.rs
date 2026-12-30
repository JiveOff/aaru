//! The bag.

use aaru_core::account::materials::Kind;
use aaru_core::lang::Lang;

use super::Text;

pub struct Inventory {
    pub empty: &'static str,
    pub all_items: &'static str,
    pub search_items: &'static str,
    pub ascension: &'static str,
    pub bag: &'static str,
}

pub(super) static ENGLISH: Inventory = Inventory {
    empty: "Nothing in the bag yet",
    all_items: "Everything",
    search_items: "Search items",
    ascension: "Ascension",
    bag: "Bag",
};

pub(super) static FRENCH: Inventory = Inventory {
    empty: "Rien dans le sac pour l'instant",
    all_items: "Tout l'inventaire",
    search_items: "Chercher un objet",
    ascension: "Élévation",
    bag: "Sac",
};

impl Text {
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
}
