//! Ce qu'on montre sur Discord, composé dans les réglages.

use aaru_core::discord::Status;
use aaru_core::endgame::Endgame;
use aaru_core::gear;
use aaru_core::tracker::Image;
use chrono::Local;
use serde::{Deserialize, Serialize};

use crate::engine::Model;
use crate::text::Text;

/// Longueur maximale d'une ligne, fixée par Discord.
const MAX_CHARS: usize = 128;

/// Un morceau de ligne.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Piece {
    /// Région ou mode de jeu.
    Place,
    /// Zone précise, ou boss.
    Area,
    Character,
    Team,
    /// Seulement en combat.
    Dps,
    Rank,
}

impl Piece {
    pub const ALL: [Self; 6] = [
        Self::Place,
        Self::Area,
        Self::Character,
        Self::Team,
        Self::Dps,
        Self::Rank,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Picture {
    None,
    Place,
    Character,
    Favorite,
}

impl Picture {
    pub const ALL: [Self; 4] = [Self::Place, Self::Character, Self::Favorite, Self::None];
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Presence {
    pub first: Vec<Piece>,
    pub second: Vec<Piece>,
    pub large: Picture,
    pub small: Picture,
    pub favorite: Option<u64>,
    /// Temps de jeu.
    pub time: bool,
}

impl Default for Presence {
    fn default() -> Self {
        Self {
            first: vec![Piece::Place],
            second: vec![Piece::Area],
            large: Picture::Place,
            small: Picture::Character,
            favorite: None,
            time: true,
        }
    }
}

/// Une image, et le même fichier dans l'application pour l'aperçu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Visual {
    pub image: Image,
    pub folder: &'static str,
    pub file: String,
}

/// Le résultat, commun à Discord et à l'aperçu.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Card {
    pub first: Option<String>,
    pub second: Option<String>,
    pub large: Option<Visual>,
    pub small: Option<Visual>,
}

impl Card {
    pub fn new(model: &Model, text: &Text) -> Self {
        let wanted = &model.presence;
        let line = |pieces: &[Piece]| {
            let parts: Vec<String> = pieces
                .iter()
                .filter_map(|piece| describe(*piece, model, text))
                .collect();
            let line: String = parts.join(" · ").chars().take(MAX_CHARS).collect();
            // Discord refuse une ligne d'un seul caractère.
            (line.chars().count() >= 2).then_some(line)
        };
        let (mut first, mut second) = (line(&wanted.first), line(&wanted.second));
        if first.is_none() {
            first = second.take();
        }
        let mut large = visual(wanted.large, model);
        let mut small = visual(wanted.small, model);
        // Discord ne montre la petite image que sur la grande.
        if large.is_none() {
            large = small.take();
        }
        if large == small {
            small = None;
        }
        Self {
            first,
            second,
            large,
            small,
        }
    }

    /// `since` : début de la session de jeu, en secondes Unix.
    pub fn status(self, since: Option<i64>) -> Status {
        Status {
            details: self.first,
            state: self.second,
            large: self.large.map(|v| v.image),
            small: self.small.map(|v| v.image),
            since,
        }
    }
}

fn describe(piece: Piece, model: &Model, text: &Text) -> Option<String> {
    let name = |avatar: u64| model.names.avatar(avatar);
    match piece {
        Piece::Place => Some(model.place.as_ref()?.details.clone()),
        Piece::Area => model.place.as_ref()?.state.clone(),
        Piece::Character => Some(name(model.combat.on_field?)),
        Piece::Team => {
            let team = model.combat.team_avatars();
            let names: Vec<String> = team.into_iter().map(name).collect();
            (!names.is_empty()).then(|| names.join(", "))
        }
        Piece::Dps => {
            let fight = model.live_fight(Local::now().timestamp_millis())?;
            // Arrondi : Discord limite le nombre de mises à jour.
            let thousands = (fight.dps() / 1000.0).round();
            Some(format!("{}k {}", text.number(thousands), text.dps))
        }
        Piece::Rank => {
            let rank = model.account.profile.as_ref()?.rank;
            Some(format!("{} {rank}", text.adventure_rank))
        }
    }
}

fn visual(picture: Picture, model: &Model) -> Option<Visual> {
    let avatar = |id: u64| {
        Some(Visual {
            image: Image {
                key: gear::avatar_image(id)?,
                text: model.names.avatar(id),
            },
            folder: "avatars",
            file: id.to_string(),
        })
    };
    match picture {
        Picture::None => None,
        Picture::Character => avatar(model.combat.on_field?),
        Picture::Favorite => avatar(model.presence.favorite?),
        Picture::Place => {
            let image = model.place.as_ref()?.image.clone()?;
            let (folder, file) = match model.combat.endgame {
                Some(Endgame::Stygian(Some(at))) => ("bosses", at.boss.to_string()),
                _ => {
                    let file = image.key.rsplit('/').next()?;
                    ("regions", file.trim_end_matches(".png").to_owned())
                }
            };
            Some(Visual {
                image,
                folder,
                file,
            })
        }
    }
}
