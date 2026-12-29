//! Updates of Aaru, their notes, and announcements.

pub struct Updates {
    /// Followed by a version.
    pub ready: &'static str,
    pub updating: &'static str,
    pub updating_detail: &'static str,
    pub done: &'static str,
    pub done_detail: &'static str,
    pub failed: &'static str,
    pub failed_detail: &'static str,
    pub refused: &'static str,
    pub refused_detail: &'static str,
    /// Of the versions installed by an update.
    pub whats_new: &'static str,
    pub release_notes: &'static str,
    pub read_more: &'static str,
    pub hide_notice: &'static str,
    pub show_notice: &'static str,
}

pub(super) static ENGLISH: Updates = Updates {
    ready: "Click to install version",
    updating: "Updating…",
    updating_detail: "Downloads the new version and checks its signature.",
    done: "Restart to update",
    done_detail: "Close Genshin, then click. Otherwise, the new version is used the next time Aaru starts.",
    failed: "Update failed",
    failed_detail: "The new version could not be downloaded, checked or installed. Click to open its page.",
    refused: "Update refused",
    refused_detail: "Nothing proves that this version comes from Aaru's author, so it was not installed. Do not install it by hand either.",
    whats_new: "What's new in Aaru",
    release_notes: "Release notes",
    read_more: "Read more",
    hide_notice: "Hide the announcement",
    show_notice: "Show the announcement",
};

pub(super) static FRENCH: Updates = Updates {
    ready: "Clique pour installer la version",
    updating: "Mise à jour…",
    updating_detail: "Télécharge la nouvelle version et vérifie sa signature.",
    done: "Redémarrer Aaru",
    done_detail: "Ferme Genshin, puis clique. Sinon, la nouvelle version servira au prochain lancement d'Aaru.",
    failed: "Mise à jour ratée",
    failed_detail: "La nouvelle version n'a pas pu être téléchargée, vérifiée ou installée. Clique pour ouvrir sa page.",
    refused: "Mise à jour refusée",
    refused_detail: "Rien ne prouve que cette version vient de l'auteur d'Aaru, elle n'a donc pas été installée. Ne l'installe pas à la main non plus.",
    whats_new: "Les nouveautés d'Aaru",
    release_notes: "Notes de version",
    read_more: "Lire la suite",
    hide_notice: "Masquer l'annonce",
    show_notice: "Afficher l'annonce",
};
