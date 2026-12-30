//! Aaru without its window: the notification area, and opening with the computer.

pub struct Tray {
    pub open: &'static str,
    pub quit: &'static str,
    /// Under the mouse.
    pub fighting: &'static str,
    pub stay: &'static str,
    pub stay_detail: &'static str,
    /// The same on a desktop without a notification area.
    pub stay_without: &'static str,
    pub startup: &'static str,
    pub startup_detail: &'static str,
    pub startup_without: &'static str,
}

pub(super) static ENGLISH: Tray = Tray {
    open: "Open Aaru",
    quit: "Quit",
    fighting: "Fight going on",
    stay: "Keep running when closed",
    stay_detail: "Closing the window leaves Aaru in the notification area. Click its icon to open it again, right-click to quit.",
    stay_without: "Your desktop has no notification area: closing the window quits Aaru. GNOME needs the AppIndicator extension.",
    startup: "Open with the computer",
    startup_detail: "Aaru opens when you log in, straight in the notification area. It is then always ready before the game.",
    startup_without: "Aaru opens when you log in. Its window shows, since your desktop has no notification area.",
};

pub(super) static FRENCH: Tray = Tray {
    open: "Ouvrir Aaru",
    quit: "Quitter",
    fighting: "Combat en cours",
    stay: "Rester ouvert en arrière-plan",
    stay_detail: "Fermer la fenêtre laisse Aaru dans la zone de notification. Un clic sur son icône le rouvre, un clic droit permet de quitter.",
    stay_without: "Ton bureau n'a pas de zone de notification : fermer la fenêtre quitte Aaru. Sous GNOME, il faut l'extension AppIndicator.",
    startup: "Lancer avec l'ordinateur",
    startup_detail: "Aaru s'ouvre à ta connexion, directement dans la zone de notification. Il est ainsi toujours prêt avant le jeu.",
    startup_without: "Aaru s'ouvre à ta connexion. Sa fenêtre s'affiche, car ton bureau n'a pas de zone de notification.",
};
