//! Export of the account.

use aaru_core::account::rarities::HiddenRarities;

pub struct Export {
    pub account: &'static str,
    pub export_account: &'static str,
    pub gear: &'static str,
    pub for_good: &'static str,
    pub for_uiaf: &'static str,
    pub for_stardb: &'static str,
    pub for_uigf: &'static str,
    pub for_csv: &'static str,
    pub currencies: &'static str,
    pub for_ledger: &'static str,
    pub materials: &'static str,
    pub copy_good: &'static str,
    pub save_good: &'static str,
    pub save_as_file: &'static str,
    pub whole_account: &'static str,
    pub only_characters: &'static str,
    pub only_artifacts: &'static str,
    pub only_inventory: &'static str,
    pub copied: &'static str,
    pub export_failed: &'static str,
    pub exported: &'static str,
    /// Around the rarities, then between the last two.
    pub without: [&'static str; 3],
}

impl Export {
    /// The artifacts that no export has, for no one to take it for whole.
    pub fn left_out(&self, hidden: &HiddenRarities) -> Option<String> {
        let [before, after, and] = self.without;
        let mut stars: Vec<String> = hidden.iter().map(|stars| format!("{stars}★")).collect();
        let last = stars.pop()?;
        let list = if stars.is_empty() {
            last
        } else {
            format!("{}{and}{last}", stars.join(", "))
        };
        Some(format!("{before}{list}{after}"))
    }
}

pub(super) static ENGLISH: Export = Export {
    account: "Account",
    export_account: "Export the account",
    gear: "Characters and inventory",
    for_good: "Genshin Optimizer and similar tools",
    for_uiaf: "Snap Hutao, TeyvatGuide",
    for_stardb: "To paste into stardb.gg",
    for_uigf: "StarDB and most wish trackers",
    for_csv: "Spreadsheets, paimon.moe",
    currencies: "Primogems, crystals and resin",
    for_ledger: "Spreadsheets, or to import again into Aaru",
    materials: "Materials",
    copy_good: "Copy as GOOD",
    save_good: "Save as GOOD",
    save_as_file: "Save as a file",
    whole_account: "Whole account",
    only_characters: "Characters only",
    only_artifacts: "Artifacts only",
    only_inventory: "Weapons and materials only",
    copied: "Copied",
    export_failed: "Export failed",
    exported: "Exported",
    without: ["Without the spare ", " artifacts", " and "],
};

pub(super) static FRENCH: Export = Export {
    account: "Compte",
    export_account: "Exporter le compte",
    gear: "Persos et inventaire",
    for_good: "Genshin Optimizer et outils similaires",
    for_uiaf: "Snap Hutao, TeyvatGuide",
    for_stardb: "À coller sur stardb.gg",
    for_uigf: "StarDB et la plupart des suivis de vœux",
    for_csv: "Tableurs, paimon.moe",
    currencies: "Primo-gemmes, cristaux et résine",
    for_ledger: "Tableurs, ou à réimporter dans Aaru",
    materials: "Matériaux",
    copy_good: "Copier en GOOD",
    save_good: "Enregistrer en GOOD",
    save_as_file: "Enregistrer un fichier",
    whole_account: "Tout le compte",
    only_characters: "Seulement les persos",
    only_artifacts: "Seulement les artéfacts",
    only_inventory: "Seulement les armes et matériaux",
    copied: "Copié",
    export_failed: "Échec de l’export",
    exported: "Exporté",
    without: ["Sans les artéfacts ", " non équipés", " et "],
};
