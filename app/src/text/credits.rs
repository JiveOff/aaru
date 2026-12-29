//! Credits.

pub struct Credits {
    pub detail: &'static str,
    pub game: &'static str,
    pub data: &'static str,
    pub tools: &'static str,
    pub libraries: &'static str,
    pub more: &'static str,
}

pub(super) static ENGLISH: Credits = Credits {
    detail: "Aaru stands on these projects and the people behind them. Thank you! None of them is a partner of Aaru or endorses it.",
    game: "Reading the game",
    data: "Data and images",
    tools: "Tools and formats",
    libraries: "Building the application",
    more: "And all the libraries that these ones rely on.",
};

pub(super) static FRENCH: Credits = Credits {
    detail: "Aaru repose sur le travail de ces projets et des gens qui les font vivre. Merci à eux ! Aucun n'est partenaire d'Aaru ni ne le cautionne.",
    game: "Lire le jeu",
    data: "Données et images",
    tools: "Outils et formats",
    libraries: "Construire l'application",
    more: "Et toutes les bibliothèques sur lesquelles celles-ci s'appuient.",
};
