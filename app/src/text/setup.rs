//! The window that installs Aaru, or removes it.

const LINUX: bool = cfg!(target_os = "linux");

pub struct Setup {
    pub install: &'static str,
    pub install_known: &'static str,
    pub install_known_detail: &'static str,
    /// Before the version that is installed.
    pub replace: &'static str,
    pub replace_action: &'static str,
    pub installed: &'static str,
    pub installed_detail: &'static str,
    pub open: &'static str,
    /// The same version again.
    pub put_back: &'static str,
    pub change_folder: &'static str,
    pub other_folder: &'static str,
    pub desktop: &'static str,
    pub without: &'static str,
    pub installing: &'static str,
    pub remove: &'static str,
    pub remove_detail: &'static str,
    pub remove_action: &'static str,
    pub cancel: &'static str,
    pub remove_data: &'static str,
    pub sure: &'static str,
    pub sure_detail: &'static str,
    pub sure_action: &'static str,
    pub removing: &'static str,
    pub removed: &'static str,
    pub still_open: &'static str,
    pub not_empty: &'static str,
    pub failed: &'static str,
    pub megabytes: &'static str,
    /// In the settings, for an Aaru that is not installed.
    pub setting: &'static str,
    pub setting_detail: &'static str,
    pub remove_setting: &'static str,
    pub remove_setting_detail: &'static str,
    /// Linux: what the password is for.
    pub password: &'static str,
    pub asking_password: &'static str,
    /// In the settings, for one installed elsewhere than in the usual folder.
    pub startup_elsewhere: &'static str,
    pub game_open: &'static str,
}

pub(super) static ENGLISH: Setup = Setup {
    install: "Install",
    install_known: "Install Aaru on this PC?",
    install_known_detail: if LINUX {
        "It will open from the applications menu. Your fights, wishes and settings stay where they are."
    } else {
        "It will open from the Start menu. Your fights, wishes and settings stay where they are."
    },
    replace: "Installed on this PC:",
    replace_action: "Update",
    installed: "Aaru is already installed",
    installed_detail: "The version on this PC is just as recent.",
    open: "Open Aaru",
    put_back: "Replace it with this one",
    change_folder: "Change",
    other_folder: "Outside Program Files, Aaru cannot open with the computer.",
    desktop: "Shortcut on the desktop",
    without: "Open without installing",
    installing: "Installing…",
    remove: "Uninstall Aaru?",
    remove_detail: "Your fights and wishes stay on this PC, in case you come back.",
    remove_action: "Uninstall",
    cancel: "Cancel",
    remove_data: "Delete my data too",
    sure: "Delete your data too?",
    sure_detail: "Fights, settings and wishes will be gone for good, even the wishes that the game no longer keeps.",
    sure_action: "Delete everything",
    removing: "Uninstalling…",
    removed: "Aaru is uninstalled",
    still_open: "Aaru is still open. Quit it, from its icon near the clock if its window is closed, then try again.",
    not_empty: "This folder already holds an “Aaru” folder with something else inside. Choose another one.",
    failed: "It did not work:",
    megabytes: "MB",
    setting: "Install Aaru",
    setting_detail: if LINUX {
        "In a folder of its own, away from your downloads, and in the applications menu."
    } else {
        "In Program Files or another folder, with a shortcut in the Start menu. Once in Program Files, Aaru can open with the computer."
    },
    remove_setting: "Uninstall Aaru",
    remove_setting_detail: "Your fights and wishes stay on this PC, unless you ask otherwise.",
    password: "Your system will ask for your password: Aaru needs it to read the network.",
    asking_password: "Waiting for your password…",
    startup_elsewhere: "Only when Aaru is installed in Program Files. To move it there, uninstall it, then install it again: your data stays.",
    game_open: "Close Genshin first: Aaru has to restart.",
};

pub(super) static FRENCH: Setup = Setup {
    install: "Installer",
    install_known: "Installer Aaru sur ce PC ?",
    install_known_detail: if LINUX {
        "Il s'ouvrira depuis le menu des applications. Tes combats, tes vœux et tes réglages restent en place."
    } else {
        "Il s'ouvrira depuis le menu Démarrer. Tes combats, tes vœux et tes réglages restent en place."
    },
    replace: "Installé sur ce PC :",
    replace_action: "Mettre à jour",
    installed: "Aaru est déjà installé",
    installed_detail: "La version de ce PC est au moins aussi récente.",
    open: "Ouvrir Aaru",
    put_back: "Le remplacer par celui-ci",
    change_folder: "Changer",
    other_folder: "Hors de Program Files, Aaru ne pourra pas s'ouvrir avec l'ordinateur.",
    desktop: "Raccourci sur le bureau",
    without: "Ouvrir sans installer",
    installing: "Installation…",
    remove: "Désinstaller Aaru ?",
    remove_detail: "Tes combats et tes vœux restent sur ce PC, au cas où tu reviendrais.",
    remove_action: "Désinstaller",
    cancel: "Annuler",
    remove_data: "Supprimer aussi mes données",
    sure: "Supprimer aussi tes données ?",
    sure_detail: "Combats, réglages et vœux seront perdus pour de bon, même les vœux que le jeu ne garde plus.",
    sure_action: "Tout supprimer",
    removing: "Désinstallation…",
    removed: "Aaru est désinstallé",
    still_open: "Aaru est encore ouvert. Quitte-le, depuis son icône près de l'horloge si sa fenêtre est fermée, puis réessaie.",
    not_empty: "Il y a déjà un dossier « Aaru » à cet endroit, avec autre chose dedans. Choisis-en un autre.",
    failed: "Ça n'a pas marché :",
    megabytes: "Mo",
    setting: "Installer Aaru",
    setting_detail: if LINUX {
        "Dans un dossier à lui, loin de tes téléchargements, et dans le menu des applications."
    } else {
        "Dans Program Files ou un autre dossier, avec un raccourci dans le menu Démarrer. Une fois dans Program Files, Aaru peut s'ouvrir avec l'ordinateur."
    },
    remove_setting: "Désinstaller Aaru",
    remove_setting_detail: "Tes combats et tes vœux restent sur ce PC, sauf si tu demandes le contraire.",
    password: "Ton système te demandera ton mot de passe : Aaru en a besoin pour lire le réseau.",
    asking_password: "En attente de ton mot de passe…",
    startup_elsewhere: "Seulement quand Aaru est installé dans Program Files. Pour l'y mettre, désinstalle-le, puis réinstalle-le : tes données restent.",
    game_open: "Ferme d'abord Genshin : Aaru doit redémarrer.",
};
