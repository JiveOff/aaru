//! The WebSocket and HTTP, for other tools.

use aaru_core::lang::Lang;

use super::Text;
use crate::tools::Request;

pub struct Tools {
    pub open_to_tools: &'static str,
    pub open_to_tools_detail: &'static str,
    pub address: &'static str,
    pub address_detail: &'static str,
    pub copy_address: &'static str,
    pub new_key: &'static str,
    pub confirm_key: &'static str,
    pub cancel: &'static str,
    pub events: &'static str,
    pub events_detail: &'static str,
    pub events_fight: &'static str,
    pub events_game: &'static str,
    pub live_events: &'static str,
    pub buff_over: &'static str,
    pub copy_event: &'static str,
    pub pause: &'static str,
    pub resume: &'static str,
    pub no_event_yet: &'static str,
    pub no_event_chosen: &'static str,
    pub example: &'static str,
    pub documentation: &'static str,
    pub follow: &'static str,
    pub ask: &'static str,
    pub requests: &'static str,
    pub answer: &'static str,
    pub ask_again: &'static str,
    pub no_answer: &'static str,
    pub schema: &'static str,
    pub example_page: &'static str,
    pub danger_zone: &'static str,
    pub change_key: &'static str,
    pub change_key_detail: &'static str,
    pub keyless: &'static str,
    pub keyless_detail: &'static str,
    pub packets: &'static str,
    pub packets_detail: &'static str,
    pub failed: &'static str,
}

pub(super) static ENGLISH: Tools = Tools {
    open_to_tools: "Open Aaru to other tools",
    open_to_tools_detail: "Overlays, web sites and scripts can ask to read your game. None of them gets anything before you accept.",
    address: "Addresses",
    address_detail: "WebSocket to follow what happens, HTTP to ask for what is already there. A tool that has one of them can read your fights and your account: characters, items, wishes, achievements, exploration. Your UID and nickname never go out.",
    copy_address: "Copy",
    new_key: "New key",
    confirm_key: "Disconnect and change",
    cancel: "Cancel",
    events: "Events",
    events_detail: "Tick what you want to follow live: the example adapts. Tools choose their own.",
    events_fight: "Fight",
    events_game: "Game",
    live_events: "Live",
    buff_over: "over",
    copy_event: "Copy it whole",
    pause: "Pause",
    resume: "Resume",
    no_event_yet: "Nothing yet: events appear here as you play.",
    no_event_chosen: "Tick at least one event.",
    example: "Example",
    documentation: "Documentation",
    follow: "Follow live (WebSocket)",
    ask: "Ask (HTTP)",
    requests: "Requests",
    answer: "Answer",
    ask_again: "Ask again",
    no_answer: "404: nothing there yet.",
    schema: "Protobuf (optional)",
    example_page: "Example page",
    danger_zone: "Danger zone",
    change_key: "Change the key",
    change_key_detail: "Disconnects every tool: they will need the new address.",
    keyless: "Do without the key",
    keyless_detail: "Any program on this PC will be able to follow your game and read your account. Web pages still need the key.",
    packets: "Debug mode",
    packets_detail: "Also gives the game's packets, with your account's data. Turn it off when you are done.",
    failed: "The WebSocket could not start",
};

pub(super) static FRENCH: Tools = Tools {
    open_to_tools: "Ouvrir Aaru aux autres outils",
    open_to_tools_detail: "Overlays, sites web et scripts peuvent demander à lire ta partie. Aucun n'obtient rien avant ton accord.",
    address: "Adresses",
    address_detail: "WebSocket pour suivre en direct, HTTP pour demander ce qui est déjà là. Un outil qui a l'une des deux peut lire tes combats et ton compte : persos, objets, vœux, succès, exploration. Ton UID et ton pseudo ne sortent jamais.",
    copy_address: "Copier",
    new_key: "Nouvelle clé",
    confirm_key: "Débrancher et changer",
    cancel: "Annuler",
    events: "Événements",
    events_detail: "Coche ce que tu veux suivre en direct : l'exemple s'adapte. Chaque outil choisit les siens.",
    events_fight: "Combat",
    events_game: "Partie",
    live_events: "En direct",
    buff_over: "terminé",
    copy_event: "Tout copier",
    pause: "Pause",
    resume: "Reprendre",
    no_event_yet: "Rien pour l'instant : les événements s'affichent ici quand tu joues.",
    no_event_chosen: "Coche au moins un événement.",
    example: "Exemple",
    documentation: "Documentation",
    follow: "Suivre en direct (WebSocket)",
    ask: "Demander (HTTP)",
    requests: "Requêtes",
    answer: "Réponse",
    ask_again: "Redemander",
    no_answer: "404 : rien à cet endroit pour l'instant.",
    schema: "Protobuf (facultatif)",
    example_page: "Page d'exemple",
    danger_zone: "Danger zone",
    change_key: "Changer de clé",
    change_key_detail: "Débranche tous les outils : il faudra leur donner la nouvelle adresse.",
    keyless: "Se passer de clé",
    keyless_detail: "N'importe quel programme de ce PC pourra suivre ta partie et lire ton compte. Les pages web ont toujours besoin de la clé.",
    packets: "Mode debug",
    packets_detail: "Donne aussi les paquets du jeu, avec les données de ton compte. À couper quand tu as fini.",
    failed: "Le WebSocket n'a pas pu démarrer",
};

impl Text {
    pub fn request(&self, request: Request) -> &'static str {
        match (self.lang, request) {
            (Lang::English, Request::Fights) => "The last fights, with their totals",
            (Lang::English, Request::Whole) => "A whole fight, hit by hit",
            (Lang::English, Request::Fight) => "The fight going on, or the last one",
            (Lang::English, Request::State) => "Place, team and character on the field",
            (Lang::English, Request::Characters) => {
                "Your characters, with their weapon and artifacts"
            }
            (Lang::English, Request::Items) => "Materials and currencies, with how many",
            (Lang::English, Request::Wishes) => "The last wishes, with their pity",
            (Lang::English, Request::Achievements) => "Every achievement, done or not",
            (Lang::English, Request::Exploration) => "How much of each area is explored",
            (Lang::English, Request::About) => "Versions of Aaru and of the game",
            (Lang::French, Request::Fights) => "Les derniers combats, avec leurs totaux",
            (Lang::French, Request::Whole) => "Un combat complet, coup par coup",
            (Lang::French, Request::Fight) => "Le combat en cours, ou le dernier",
            (Lang::French, Request::State) => "Lieu, équipe et perso actif",
            (Lang::French, Request::Characters) => "Tes persos, avec leur arme et leurs artéfacts",
            (Lang::French, Request::Items) => "Matériaux et monnaies, avec leur nombre",
            (Lang::French, Request::Wishes) => "Les derniers vœux, avec leur pity",
            (Lang::French, Request::Achievements) => "Tous les succès, faits ou non",
            (Lang::French, Request::Exploration) => "Le pourcentage d'exploration de chaque zone",
            (Lang::French, Request::About) => "Versions d'Aaru et du jeu",
        }
    }

    pub fn event(&self, event: &str) -> (&'static str, &'static str) {
        match self.lang {
            Lang::English => match event {
                "state" => (
                    "Place and team",
                    "Region, area, team and character on the field",
                ),
                "fight" => (
                    "Fight summary",
                    "DPS, damage by character, enemies' HP and resistances",
                ),
                "fight_end" => ("Fight over", "The whole fight, in the export format"),
                "hit" => ("Hits", "Character, enemy, damage, critical hit and element"),
                "action" => ("Actions", "Attacks, skill, burst, dash, with held skills"),
                "reaction" => ("Reactions", "Who triggers it, and on which enemy"),
                "application" => (
                    "Applied elements",
                    "Who applies which element, and on which enemy",
                ),
                "buff" => (
                    "Buffs",
                    "Who gives it, to whom, what it changes, start and end",
                ),
                "exploration" => ("Exploration", "An area's progress, when it goes up"),
                "wish" => ("Wishes", "Item, stars, banner and pity"),
                "achievement" => ("Achievements", "The one just completed, and its Primogems"),
                "item" => ("Items gained", "Materials gained, and how many you have"),
                "character" => (
                    "Characters raised",
                    "Level, talents or constellation going up",
                ),
                "gear" => (
                    "Weapons and artifacts",
                    "What a character wears, when it changes or goes up",
                ),
                _ => ("", ""),
            },
            Lang::French => match event {
                "state" => ("Lieu et équipe", "Région, zone, équipe et perso actif"),
                "fight" => (
                    "Résumé du combat",
                    "DPS, dégâts par perso, PV et résistances des ennemis",
                ),
                "fight_end" => ("Combat terminé", "Le combat complet, au format d'export"),
                "hit" => ("Coups", "Perso, ennemi, dégâts, critique et élément"),
                "action" => (
                    "Actions",
                    "Attaques, compétence, déchaînement, dash, avec les E maintenus",
                ),
                "reaction" => ("Réactions", "Qui la déclenche, et sur quel ennemi"),
                "application" => (
                    "Applications d'élément",
                    "Quel perso pose quel élément, et sur quel ennemi",
                ),
                "buff" => (
                    "Buffs",
                    "Qui le donne, à qui, ce qu'il change, début et fin",
                ),
                "exploration" => ("Exploration", "Le pourcentage d'une zone, quand il monte"),
                "wish" => ("Vœux", "Objet obtenu, étoiles, bannière et pity"),
                "achievement" => ("Succès", "Le succès terminé et ses primo-gemmes"),
                "item" => ("Objets obtenus", "Matériaux gagnés et quantité totale"),
                "character" => (
                    "Progression des persos",
                    "Niveau, aptitudes ou constellation qui montent",
                ),
                "gear" => (
                    "Armes et artéfacts",
                    "L'équipement d'un perso quand il change ou monte",
                ),
                _ => ("", ""),
            },
        }
    }

    pub fn connected_tools(&self, count: usize) -> String {
        match (self.lang, count) {
            (Lang::English, 0) => "No tool connected".into(),
            (Lang::English, 1) => "1 tool connected".into(),
            (Lang::English, _) => format!("{count} tools connected"),
            (Lang::French, 0) => "Aucun outil connecté".into(),
            (Lang::French, 1) => "1 outil connecté".into(),
            (Lang::French, _) => format!("{count} outils connectés"),
        }
    }
}
