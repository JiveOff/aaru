//! What Discord shows, and the link to it.

use super::Text;
use crate::presence::{Picture, Piece};

pub struct Discord {
    pub presence: &'static str,
    pub connected: &'static str,
    pub searching: &'static str,
    pub off: &'static str,
    pub show_on_discord: &'static str,
    pub preview: &'static str,
    pub first_line: &'static str,
    pub second_line: &'static str,
    pub lines_detail: &'static str,
    pub large_image: &'static str,
    pub small_image: &'static str,
    pub favorite: &'static str,
    pub stage_picture: &'static str,
    pub stage_picture_detail: &'static str,
    pub play_time: &'static str,
    pub piece_place: &'static str,
    pub piece_area: &'static str,
    pub piece_character: &'static str,
    pub none: &'static str,
}

pub(super) static ENGLISH: Discord = Discord {
    presence: "Discord presence",
    connected: "Discord connected",
    searching: "Discord not found. Aaru connects as soon as it opens.",
    off: "Not shown on Discord",
    show_on_discord: "Show my game on Discord",
    preview: "Preview",
    first_line: "First line",
    second_line: "Second line",
    lines_detail: "Click to add or remove. Drag to reorder, or to move to the other line.",
    large_image: "Large image",
    small_image: "Small image",
    favorite: "Favorite character",
    stage_picture: "Cover of the Miliastra's stage",
    stage_picture_detail: "In a stage, instead of the picture of the mode.",
    play_time: "Play time",
    piece_place: "Region or mode",
    piece_area: "Area or boss",
    piece_character: "Character in play",
    none: "None",
};

pub(super) static FRENCH: Discord = Discord {
    presence: "Présence Discord",
    connected: "Discord connecté",
    searching: "Discord introuvable. Aaru se connecte dès qu'il s'ouvre.",
    off: "Rien n'est affiché sur Discord",
    show_on_discord: "Afficher mon jeu sur Discord",
    preview: "Aperçu",
    first_line: "Première ligne",
    second_line: "Deuxième ligne",
    lines_detail: "Clique pour ajouter ou retirer. Glisse pour réordonner, ou pour changer de ligne.",
    large_image: "Grande image",
    small_image: "Petite image",
    favorite: "Personnage préféré",
    stage_picture: "Couverture du stage du Miliastra",
    stage_picture_detail: "Dans un stage, à la place de l'image du mode.",
    play_time: "Temps de jeu",
    piece_place: "Région ou mode",
    piece_area: "Zone ou boss",
    piece_character: "Personnage joué",
    none: "Aucune",
};

impl Text {
    pub fn piece(&self, piece: Piece) -> &'static str {
        match piece {
            Piece::Place => self.discord.piece_place,
            Piece::Area => self.discord.piece_area,
            Piece::Exploration => self.menu.exploration,
            Piece::Character => self.discord.piece_character,
            Piece::Team => self.team,
            Piece::Dps => self.dps,
            Piece::Rank => self.adventure_rank,
            Piece::Server => self.server,
        }
    }

    pub fn picture(&self, picture: Picture) -> &'static str {
        match picture {
            Picture::None => self.discord.none,
            Picture::Place => self.discord.piece_place,
            Picture::Character => self.discord.piece_character,
            Picture::Favorite => self.discord.favorite,
        }
    }
}
