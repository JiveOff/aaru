//! Tools that ask for access, and those that have it.

use aaru_core::lang::Lang;

use super::Text;

pub struct Access {
    pub unverified: &'static str,
    pub code: &'static str,
    pub code_detail: &'static str,
    pub origin: &'static str,
    pub site: &'static str,
    pub program: &'static str,
    pub reads: &'static str,
    pub reads_detail: &'static str,
    pub can_leave: &'static str,
    pub can_take_back: &'static str,
    pub allow: &'static str,
    pub refuse: &'static str,
    pub block_site: &'static str,
    pub waiting: &'static str,
    pub see: &'static str,
    pub allowed: &'static str,
    pub none_allowed: &'static str,
    pub connected: &'static str,
    pub take_back: &'static str,
    pub blocked: &'static str,
    pub unblock: &'static str,
    pub notification: &'static str,
}

pub(super) static ENGLISH: Access = Access {
    unverified: "This name and this description are its own words: Aaru cannot check them.",
    code: "Code",
    code_detail: "The tool must show the same one.",
    origin: "From",
    site: "Web site",
    program: "Program on this PC",
    reads: "What it will read",
    reads_detail: "Your characters and their gear, your inventory, wishes, achievements and exploration, your fights, past and live, your team and where you are. Not your UID nor your nickname.",
    can_leave: "It can then send them over the Internet.",
    can_take_back: "You can take the access back in Settings, Tools.",
    allow: "Allow",
    refuse: "Refuse",
    block_site: "Block this site",
    waiting: "Waiting for your answer",
    see: "See the request",
    allowed: "Allowed tools",
    none_allowed: "None yet. A tool made for it asks by itself: Aaru then shows you who is asking.",
    connected: "Connected",
    take_back: "Take back",
    blocked: "Blocked sites",
    unblock: "Unblock",
    notification: "A tool asks for access to Aaru",
};

pub(super) static FRENCH: Access = Access {
    unverified: "Le nom et la description viennent de l'outil : Aaru ne peut pas les vérifier.",
    code: "Code",
    code_detail: "L'outil doit afficher le même.",
    origin: "Origine",
    site: "Site web",
    program: "Programme de ce PC",
    reads: "Ce qu'il pourra lire",
    reads_detail: "Tes persos et leur équipement, ton inventaire, tes vœux, tes succès et ton exploration, tes combats, passés et en direct, ton équipe et le lieu où tu es. Pas ton UID ni ton pseudo.",
    can_leave: "Il pourra ensuite les envoyer sur Internet.",
    can_take_back: "Tu pourras retirer l'accès dans Réglages, Outils.",
    allow: "Autoriser",
    refuse: "Refuser",
    block_site: "Bloquer ce site",
    waiting: "En attente de ta réponse",
    see: "Voir la demande",
    allowed: "Outils autorisés",
    none_allowed: "Aucun pour l'instant. Un outil prévu pour ça demande tout seul : Aaru te montre alors qui demande.",
    connected: "Connecté",
    take_back: "Retirer",
    blocked: "Sites bloqués",
    unblock: "Débloquer",
    notification: "Un outil demande l'accès à Aaru",
};

impl Text {
    /// `site`: its address, which is known, unlike the name of a program.
    pub fn asks_access(&self, name: &str, site: Option<&str>) -> String {
        match (self.lang, site) {
            (Lang::English, Some(site)) => format!("The site {site} asks for access to Aaru"),
            (Lang::English, None) => format!("“{name}” asks for access to Aaru"),
            (Lang::French, Some(site)) => format!("Le site {site} demande l'accès à Aaru"),
            (Lang::French, None) => format!("« {name} » demande l'accès à Aaru"),
        }
    }

    pub fn access_since(&self, day: &str) -> String {
        match self.lang {
            Lang::English => format!("allowed on {day}"),
            Lang::French => format!("autorisé le {day}"),
        }
    }

    pub fn last_seen(&self, day: &str) -> String {
        match self.lang {
            Lang::English => format!("Last seen on {day}"),
            Lang::French => format!("Vu le {day}"),
        }
    }

    pub fn answer_in_aaru(&self, who: &str) -> String {
        match self.lang {
            Lang::English => format!("{who}. Open Aaru to answer."),
            Lang::French => format!("{who}. Ouvre Aaru pour répondre."),
        }
    }
}
