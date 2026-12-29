//! The overlay and its settings.

pub struct Overlay {
    pub name: &'static str,
    pub tab: &'static str,
    pub detail: &'static str,
    #[cfg(target_os = "linux")]
    pub restart: &'static str,
    pub training: &'static str,
    pub training_detail: &'static str,
    pub log: &'static str,
    pub log_detail: &'static str,
    pub placement: &'static str,
    pub placement_detail: &'static str,
    pub placement_reset: &'static str,
    pub when_ready: &'static str,
    pub step_in: &'static str,
    pub step_late: &'static str,
    pub hold: &'static str,
}

pub(super) static ENGLISH: Overlay = Overlay {
    name: "Overlay on the game",
    tab: "Overlay and streaming",
    detail: "DPS, damage and team. The game must be windowed or borderless.",
    #[cfg(target_os = "linux")]
    restart: "On this desktop, it shows once Aaru has been closed and opened again, before Genshin.",
    training: "Next action in the overlay",
    training_detail: "During a training, with the rotation's team.",
    log: "Last actions in the overlay",
    log_detail: "Written as on KeqingMains: E, hE when held, Q, N3C…",
    placement: "Position on the screen",
    placement_detail: "Drag an element: it snaps to the edges, the center and the other ones. Hold Shift to place it freely.",
    placement_reset: "Reset",
    when_ready: "When you're ready",
    step_in: "In",
    step_late: "Late by",
    hold: "hold",
};

pub(super) static FRENCH: Overlay = Overlay {
    name: "Overlay sur le jeu",
    tab: "Overlay et streaming",
    detail: "DPS, dégâts et équipe. Le jeu doit être en fenêtré, avec ou sans bordure.",
    #[cfg(target_os = "linux")]
    restart: "Sur ce bureau, il s'affiche une fois Aaru fermé puis rouvert, avant Genshin.",
    training: "Prochaine action dans l'overlay",
    training_detail: "Pendant un entraînement, avec l'équipe de la rotation.",
    log: "Dernières actions dans l'overlay",
    log_detail: "Avec la notation de KeqingMains : E, hE si maintenu, Q, N3C…",
    placement: "Position à l'écran",
    placement_detail: "Fais glisser un élément : il s'aimante aux bords, au centre et aux autres éléments. Maintiens Maj pour le placer librement.",
    placement_reset: "Réinitialiser",
    when_ready: "Quand tu veux",
    step_in: "Dans",
    step_late: "Retard",
    hold: "maintenu",
};
