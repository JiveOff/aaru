//! Export of the account.

pub struct Export {
    pub account: &'static str,
    pub export_account: &'static str,
    pub export_detail: &'static str,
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
}

pub(super) static ENGLISH: Export = Export {
    account: "Account",
    export_account: "Export the account",
    export_detail: "In the GOOD format, for Genshin Optimizer and similar tools.",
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
};

pub(super) static FRENCH: Export = Export {
    account: "Compte",
    export_account: "Exporter le compte",
    export_detail: "Au format GOOD, pour Genshin Optimizer et les outils similaires.",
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
};
