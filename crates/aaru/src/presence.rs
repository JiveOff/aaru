//! What Discord shows, composed in the settings.

use aaru_core::account::Realm;
use aaru_core::account::gear;
use aaru_core::combat::Fight;
use aaru_core::combat::endgame::{Endgame, WONDERLAND_KEY};
use aaru_core::local::discord::Status;
use aaru_core::map::tracker::Image;
use serde::{Deserialize, Serialize};

use crate::engine::Model;
use crate::text::Text;

const MAX_CHARS: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Piece {
    Place,
    Area,
    /// How much of the area is explored. Only in the open world.
    Exploration,
    Character,
    Team,
    Dps,
    Rank,
    Server,
}

impl Piece {
    pub const ALL: [Self; 8] = [
        Self::Place,
        Self::Area,
        Self::Exploration,
        Self::Character,
        Self::Team,
        Self::Dps,
        Self::Rank,
        Self::Server,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    First,
    Second,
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
    pub time: bool,
}

impl Default for Presence {
    fn default() -> Self {
        Self {
            first: vec![Piece::Place],
            second: vec![Piece::Area, Piece::Rank, Piece::Server],
            large: Picture::Place,
            small: Picture::Character,
            favorite: None,
            time: true,
        }
    }
}

impl Presence {
    pub fn line(&self, line: Line) -> &[Piece] {
        match line {
            Line::First => &self.first,
            Line::Second => &self.second,
        }
    }

    fn line_mut(&mut self, line: Line) -> &mut Vec<Piece> {
        match line {
            Line::First => &mut self.first,
            Line::Second => &mut self.second,
        }
    }

    pub fn toggle(&mut self, line: Line, piece: Piece) {
        let pieces = self.line_mut(line);
        if pieces.contains(&piece) {
            pieces.retain(|p| *p != piece);
        } else {
            pieces.push(piece);
        }
    }

    /// Moves a piece to the place held by `target`, or to the end of the line
    /// when `target` is not on it.
    pub fn move_piece(&mut self, piece: Piece, from: Line, to: Line, target: Option<Piece>) {
        // Found before the removal: moving right lands after the target.
        let place = self.line(to).iter().position(|p| Some(*p) == target);
        self.line_mut(from).retain(|p| *p != piece);
        let pieces = self.line_mut(to);
        pieces.retain(|p| *p != piece);
        let place = place.unwrap_or(pieces.len()).min(pieces.len());
        pieces.insert(place, piece);
    }
}

/// An image, and the same file in the application for the preview.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Visual {
    pub image: Image,
    pub folder: &'static str,
    pub file: String,
}

/// The result, shared by Discord and the preview.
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
            // Discord refuses a single-character line.
            (line.chars().count() >= 2).then_some(line)
        };
        let (mut first, mut second) = (line(&wanted.first), line(&with_dps(wanted, model)));
        if first.is_none() {
            first = second.take();
        }
        let mut large = visual(wanted.large, model);
        let mut small = visual(wanted.small, model);
        // Discord only shows the small image on top of the large one.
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

    /// `since`: start of the play session, in Unix seconds.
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

/// The second line, with the DPS after the stage in the Miliastra Wonderland, where
/// players come to test it.
fn with_dps(wanted: &Presence, model: &Model) -> Vec<Piece> {
    let mut second = wanted.second.clone();
    if model.combat.endgame == Some(Endgame::Wonderland)
        && !wanted.first.contains(&Piece::Dps)
        && !second.contains(&Piece::Dps)
    {
        let area = second.iter().position(|piece| *piece == Piece::Area);
        second.insert(area.map_or(0, |at| at + 1), Piece::Dps);
    }
    second
}

/// The fight going on. In a DPS test, its result stays until the next one.
fn measured(model: &Model) -> Option<&Fight> {
    model.live_fight().or_else(|| {
        let last = model.combat.fights.back()?;
        last.last_at()?;
        let here = last.stage.is_some() && last.stage == model.combat.stage();
        (here && model.place.is_some()).then_some(last)
    })
}

fn describe(piece: Piece, model: &Model, text: &Text) -> Option<String> {
    let name = |avatar: u64| model.names.avatar(avatar);
    match piece {
        Piece::Place => Some(model.place.as_ref()?.details.clone()),
        Piece::Area => model.place.as_ref()?.state.clone(),
        Piece::Exploration => {
            let area = model.place.as_ref()?.area?;
            Some(text.area_explored(model.account.explored(area)?))
        }
        Piece::Character => Some(name(model.combat.on_field?)),
        Piece::Team => {
            let team = model.combat.team_avatars();
            let names: Vec<String> = team.into_iter().map(name).collect();
            (!names.is_empty()).then(|| names.join(", "))
        }
        Piece::Dps => {
            let fight = measured(model)?;
            // Rounded: Discord limits the number of updates.
            let thousands = (fight.tally(model.count).dps() / 1000.0).round();
            Some(format!("{}k {}", text.number(thousands), text.dps))
        }
        Piece::Rank => {
            let rank = model.account.profile.as_ref()?.rank;
            Some(format!("{} {rank}", text.adventure_rank))
        }
        Piece::Server => Some(text.realm(Realm::of(model.uid?)?).to_owned()),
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
                Some(Endgame::Wonderland) => ("materials", WONDERLAND_KEY.to_string()),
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

#[cfg(test)]
mod tests {
    use super::*;
    use Piece::{Area, Character, Dps, Place, Team};

    fn presence() -> Presence {
        Presence {
            first: vec![Place, Area, Team],
            second: vec![Character, Area],
            ..Presence::default()
        }
    }

    fn moved(piece: Piece, from: Line, to: Line, target: Option<Piece>) -> [Vec<Piece>; 2] {
        let mut presence = presence();
        presence.move_piece(piece, from, to, target);
        [presence.first, presence.second]
    }

    #[test]
    fn the_server_follows_the_rank_unless_the_lines_were_chosen() {
        use crate::settings::Settings;
        let mut model = Model::new(&Settings::default()).unwrap();
        model.uid = Some(700_000_001);
        model.account = serde_json::from_value(serde_json::json!({
            "profile": { "nickname": "", "rank": 60, "signature": "", "card": 1, "picture": 1 },
            "achievements": {},
        }))
        .unwrap();
        let text = Text::of(aaru_core::lang::Lang::English);
        let shown = |model: &Model| Card::new(model, text).first;
        assert_eq!(shown(&model).unwrap(), "Adventure Rank 60 · Europe");
        model.uid = None;
        assert_eq!(shown(&model).unwrap(), "Adventure Rank 60");
        // Kept from before the server existed.
        let saved = r#"{"first":["place"],"second":["area"]}"#;
        let saved: Presence = serde_json::from_str(saved).unwrap();
        assert_eq!(saved.second, [Area]);
    }

    #[test]
    fn the_dps_follows_the_stage_in_the_miliastra() {
        use crate::settings::Settings;
        let mut model = Model::new(&Settings::default()).unwrap();
        let mut presence = Presence::default();
        assert_eq!(with_dps(&presence, &model), presence.second);
        model.combat.endgame = Some(Endgame::Wonderland);
        let second = [Area, Dps, Piece::Rank, Piece::Server];
        assert_eq!(with_dps(&presence, &model), second);
        presence.second = vec![Piece::Rank];
        assert_eq!(with_dps(&presence, &model), [Dps, Piece::Rank]);
        // Already chosen.
        presence.first.push(Dps);
        assert_eq!(with_dps(&presence, &model), [Piece::Rank]);
    }

    #[test]
    fn reorders_a_line() {
        use Line::First;
        let second = presence().second;
        for (piece, target, first) in [
            (Place, Some(Team), [Area, Team, Place]),
            (Place, Some(Area), [Area, Place, Team]),
            (Team, Some(Place), [Team, Place, Area]),
            (Area, Some(Area), [Place, Area, Team]),
            (Place, None, [Area, Team, Place]),
        ] {
            assert_eq!(
                moved(piece, First, First, target),
                [first.to_vec(), second.clone()]
            );
        }
    }

    #[test]
    fn moves_a_piece_to_the_other_line() {
        use Line::{First, Second};
        assert_eq!(
            moved(Team, First, Second, Some(Character)),
            [vec![Place, Area], vec![Team, Character, Area]]
        );
        // Already there: never twice on a line.
        assert_eq!(
            moved(Area, First, Second, Some(Character)),
            [vec![Place, Team], vec![Area, Character]]
        );
        // Not used yet, dropped on another unused one.
        assert_eq!(
            moved(Dps, First, Second, Some(Piece::Rank)),
            [vec![Place, Area, Team], vec![Character, Area, Dps]]
        );
    }
}
