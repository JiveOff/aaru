//! Connection to the game, and the screen shown until it is there.

use aaru_core::account::Realm;
use aaru_core::lang::Lang;

use super::Text;

pub struct Status {
    pub starting: &'static str,
    pub starting_detail: &'static str,
    pub ready: &'static str,
    pub ready_detail: &'static str,
    pub waiting: &'static str,
    pub opened: &'static str,
    pub opened_detail: &'static str,
    pub connecting: &'static str,
    pub connecting_detail: &'static str,
    pub login_missed: &'static str,
    pub login_missed_detail: &'static str,
    pub key_lost: &'static str,
    pub key_lost_detail: &'static str,
    pub restart_game: &'static str,
    pub restart_steps: [&'static str; 3],
    pub incomplete: &'static str,
    pub incomplete_detail: &'static str,
    pub login_again: &'static str,
    pub login_steps: [&'static str; 3],
    pub failed: &'static str,
    pub failed_detail: &'static str,
    pub playing: &'static str,
    pub replay: &'static str,
    pub browse_saved: &'static str,
    pub which_account: &'static str,
    pub older_data: &'static str,
    pub other_accounts: &'static str,
    pub loading_profile: &'static str,
    pub copy_command: &'static str,
    pub missing_right: &'static str,
    pub allow_title: &'static str,
    pub allow_detail: &'static str,
    pub allow: &'static str,
    pub allowing: &'static str,
    pub copy_diagnostics: &'static str,
    /// A build that does not come from the release workflow.
    pub unofficial: &'static str,
    pub welcome: &'static str,
    pub first_welcome: &'static str,
}

pub(super) static ENGLISH: Status = Status {
    starting: "Starting",
    starting_detail: "Opening the capture…",
    ready: "Ready",
    ready_detail: "Start the game now: the capture has to be running before it.",
    waiting: "Waiting for the game",
    opened: "Genshin is open",
    opened_detail: "Go through the door to enter the game. If you are already playing, close Genshin and start it again.",
    connecting: "Connecting",
    connecting_detail: "The game is connecting…",
    login_missed: "Genshin was already running",
    login_missed_detail: "Aaru has to be open before you go through the door.",
    key_lost: "Session unreadable",
    key_lost_detail: "Aaru cannot decrypt this game session. It happens now and then.",
    restart_game: "Restart the game",
    restart_steps: [
        "Close Genshin completely",
        "Keep Aaru open",
        "Start Genshin again and go through the door",
    ],
    incomplete: "Aaru missed something",
    incomplete_detail: "A part of the game's data did not reach Aaru: it no longer knows your team, nor where you are. Fights are not counted until you log in again.",
    login_again: "Log in again",
    login_steps: [
        "Go back to the game's login screen",
        "Keep Aaru open",
        "Go through the door again",
    ],
    failed: "Capture unavailable",
    failed_detail: if cfg!(target_os = "linux") {
        "Follow the message below, open Aaru again, then start the game."
    } else {
        "Open Aaru again, accept the administrator rights, then start the game."
    },
    playing: "Game connected",
    replay: "Recording",
    browse_saved: "Browse saved data",
    which_account: "Which account?",
    older_data: "Saved before accounts were separate",
    other_accounts: "Close the game to see another account.",
    loading_profile: "Loading your profile",
    copy_command: "Copy the command",
    missing_right: "Your system could not ask for the password. Run this in a terminal, then open Aaru again:",
    allow_title: "One permission to give",
    allow_detail: "Aaru needs the right to read the network, to be given once for each version. Linux asks for your password, then Aaru opens again.",
    allow: "Allow",
    allowing: "Waiting for your password…",
    copy_diagnostics: "Copy the diagnostic information",
    unofficial: "Unofficial build",
    welcome: "Welcome back",
    first_welcome: "Welcome",
};

pub(super) static FRENCH: Status = Status {
    starting: "Démarrage",
    starting_detail: "Ouverture de la capture…",
    ready: "Prêt",
    ready_detail: "Lance le jeu maintenant : la capture doit démarrer avant lui.",
    waiting: "En attente du jeu",
    opened: "Genshin est ouvert",
    opened_detail: "Passe la porte pour entrer dans le jeu. Si tu es déjà en train de jouer, ferme Genshin et relance-le.",
    connecting: "Connexion",
    connecting_detail: "Le jeu se connecte…",
    login_missed: "Genshin tournait déjà",
    login_missed_detail: "Pour lire la partie, Aaru doit être ouvert avant que tu passes la porte.",
    key_lost: "Session illisible",
    key_lost_detail: "Aaru n'arrive pas à déchiffrer cette session de jeu. Ça arrive de temps en temps.",
    restart_game: "Relance le jeu",
    restart_steps: [
        "Ferme complètement Genshin",
        "Laisse Aaru ouvert",
        "Relance Genshin et passe la porte",
    ],
    incomplete: "Aaru a perdu le fil",
    incomplete_detail: "Une partie des données du jeu n'est pas arrivée jusqu'à Aaru : il ne connaît plus ton équipe, ni l'endroit où tu es. Les combats ne comptent plus jusqu'à ta prochaine connexion.",
    login_again: "Reconnecte-toi",
    login_steps: [
        "Retourne à l'écran de connexion du jeu",
        "Laisse Aaru ouvert",
        "Passe de nouveau la porte",
    ],
    failed: "Capture impossible",
    failed_detail: if cfg!(target_os = "linux") {
        "Suis le message ci-dessous, rouvre Aaru, puis lance le jeu."
    } else {
        "Rouvre Aaru, accepte les droits administrateur, puis lance le jeu."
    },
    playing: "Jeu connecté",
    replay: "Relecture",
    browse_saved: "Voir mes données enregistrées",
    which_account: "Quel compte ?",
    older_data: "D'avant la séparation par compte",
    other_accounts: "Ferme le jeu pour voir un autre compte.",
    loading_profile: "Chargement de ton profil",
    copy_command: "Copier la commande",
    missing_right: "Ton système n'a pas pu demander le mot de passe. Lance ceci dans un terminal, puis rouvre Aaru :",
    allow_title: "Une autorisation à donner",
    allow_detail: "Aaru a besoin du droit de lire le réseau, à donner une fois par version. Linux te demande ton mot de passe, puis Aaru se rouvre.",
    allow: "Autoriser",
    allowing: "En attente du mot de passe…",
    copy_diagnostics: "Copier les informations de diagnostic",
    unofficial: "Version non officielle",
    welcome: "Bon retour",
    first_welcome: "Bienvenue",
};

impl Text {
    /// The server, as the game names it.
    pub fn realm(&self, realm: Realm) -> &'static str {
        let french = self.lang == Lang::French;
        match realm {
            Realm::America if french => "Amérique",
            Realm::America => "America",
            Realm::Europe => "Europe",
            Realm::Asia if french => "Asie",
            Realm::Asia => "Asia",
            Realm::TwHkMo => "TW, HK, MO",
            Realm::China if french => "Chine",
            Realm::China => "China",
        }
    }
}
