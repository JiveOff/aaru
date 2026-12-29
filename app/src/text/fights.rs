//! All fights.

pub struct Fights {
    pub all_fights: &'static str,
    pub search_fights: &'static str,
    pub all_characters: &'static str,
    pub everywhere: &'static str,
    pub elsewhere: &'static str,
    pub pinned_fights: &'static str,
    pub deleted_fights: &'static str,
    pub pin: &'static str,
    pub unpin: &'static str,
    pub delete: &'static str,
    pub restore: &'static str,
    pub undo: &'static str,
    pub fight_deleted: &'static str,
    pub fight_deleted_detail: &'static str,
}

pub(super) static ENGLISH: Fights = Fights {
    all_fights: "All fights",
    search_fights: "Search enemies or characters",
    all_characters: "All characters",
    everywhere: "Everywhere",
    elsewhere: "Open world and others",
    pinned_fights: "Pinned",
    deleted_fights: "Deleted",
    pin: "Pin: its details are never cleaned up",
    unpin: "Unpin",
    delete: "Delete",
    restore: "Restore",
    undo: "Undo",
    fight_deleted: "Fight deleted",
    fight_deleted_detail: "It can be restored for 30 days.",
};

pub(super) static FRENCH: Fights = Fights {
    all_fights: "Tous les combats",
    search_fights: "Chercher ennemis ou persos",
    all_characters: "Tous les persos",
    everywhere: "Partout",
    elsewhere: "Monde ouvert et autres",
    pinned_fights: "Épinglés",
    deleted_fights: "Supprimés",
    pin: "Épingler : son détail ne sera jamais effacé",
    unpin: "Désépingler",
    delete: "Supprimer",
    restore: "Restaurer",
    undo: "Annuler",
    fight_deleted: "Combat supprimé",
    fight_deleted_detail: "Tu peux le restaurer pendant 30 jours.",
};
