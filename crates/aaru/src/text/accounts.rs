//! The accounts that Aaru knows, in the settings, and deleting one.

use aaru_core::lang::Lang;

use super::Text;
use crate::accounts::Holding;

pub struct Accounts {
    pub title: &'static str,
    pub detail: &'static str,
    pub none: &'static str,
    pub shown: &'static str,
    pub playing: &'static str,
    pub delete: &'static str,
    pub for_good: &'static str,
    pub not_the_game: &'static str,
    pub not_deleted: &'static str,
}

pub(super) static ENGLISH: Accounts = Accounts {
    title: "Accounts",
    detail: "Those Aaru has data for, on this computer.",
    none: "No account yet. It appears here once you log in with Aaru open.",
    shown: "On display",
    playing: "Being played. Close the game to delete it.",
    delete: "Delete",
    for_good: "This cannot be undone. The game forgets wishes after a year, and Primogems, crystals and resin after six months: Aaru cannot read older ones again. Export them first if you want to keep them.",
    not_the_game: "Your Genshin Impact account is not affected. If you play with it again, Aaru starts over.",
    not_deleted: "The account could not be deleted, and nothing was lost. Try again in a moment.",
};

pub(super) static FRENCH: Accounts = Accounts {
    title: "Comptes",
    detail: "Ceux dont Aaru garde des données, sur cet ordinateur.",
    none: "Aucun compte pour l'instant. Il apparaîtra ici quand tu te connecteras avec Aaru ouvert.",
    shown: "Affiché",
    playing: "En cours de jeu. Ferme le jeu pour le supprimer.",
    delete: "Supprimer",
    for_good: "C'est définitif. Le jeu oublie les vœux au bout d'un an, et les primo-gemmes, cristaux et résine au bout de six mois : Aaru ne pourra pas relire les plus anciens. Exporte-les d'abord si tu veux les garder.",
    not_the_game: "Ton compte Genshin Impact n'est pas touché. Si tu y rejoues, Aaru repartira de zéro.",
    not_deleted: "Le compte n'a pas pu être supprimé, et rien n'a été perdu. Réessaie dans un instant.",
};

impl Text {
    pub fn delete_account(&self, name: &str) -> String {
        match self.lang {
            Lang::English => format!("Delete {name}?"),
            Lang::French => format!("Supprimer {name} ?"),
        }
    }

    pub fn deleted_with_account(&self, held: Holding) -> String {
        let number = |count: usize| self.number(count as f64);
        let (wishes, fights) = (number(held.wishes), number(held.fights));
        let plural = |count| if count > 1 { "s" } else { "" };
        let s = plural(held.fights);
        match self.lang {
            Lang::English => {
                let es = if held.wishes == 1 { "" } else { "es" };
                let s = if held.fights == 1 { "" } else { "s" };
                format!(
                    "Everything Aaru keeps about this account will be deleted: {wishes} wish{es}, {fights} fight{s}, characters, play sessions, goals, trails and marks on the map."
                )
            }
            Lang::French => format!(
                "Tout ce qu'Aaru garde de ce compte sera supprimé : {wishes} vœu{x}, {fights} combat{s}, personnages, sessions de jeu, objectifs, trajets et repères sur la carte.",
                x = if held.wishes > 1 { "x" } else { "" },
            ),
        }
    }
}
