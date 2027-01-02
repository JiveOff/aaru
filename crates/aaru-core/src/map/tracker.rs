//! Follows where the player is from the game's commands.

use std::collections::HashSet;

use crate::capture::decoder::Direction;
use crate::combat::endgame::{self, Endgame, TABLE};
use crate::map::zones::{UNKNOWN_REGION, Zones};
use crate::online::images;
use crate::protocol::tree::Message;
use crate::protocol::{self, Command, PROP_LEVEL};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub details: String,
    pub state: Option<String>,
    pub image: Option<Image>,
    /// Area of the open world the player is in, a key for `Account::explored`.
    pub area: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    /// https link, or name in the Discord application.
    pub key: String,
    pub text: String,
}

#[derive(Default)]
struct Position {
    scene: Option<u64>,
    in_dungeon: bool,
    entering_dungeon: bool,
    zone: Option<u64>,
    subzone: Option<u64>,
    endgame: Option<Endgame>,
    /// Where in the Miliastra Wonderland, if known.
    miliastra: Option<Miliastra>,
}

#[derive(Clone, Copy)]
enum Miliastra {
    Lobby,
    Stage(u64),
}

pub struct Tracker {
    zones: Zones,
    position: Position,
    reported: HashSet<String>,
    unknown: Vec<String>,
}

impl Tracker {
    pub fn new(zones: Zones) -> Self {
        Self {
            zones,
            position: Position::default(),
            reported: HashSet::new(),
            unknown: Vec::new(),
        }
    }

    /// Changes language without losing the position.
    pub fn set_zones(&mut self, zones: Zones) {
        self.zones = zones;
    }

    /// Call when the game is closed.
    pub fn reset(&mut self) {
        self.position = Position::default();
    }

    /// IDs missing from the table, each reported only once.
    pub fn take_unknown(&mut self) -> Vec<String> {
        std::mem::take(&mut self.unknown)
    }

    /// The Miliastra's stage where the player is.
    pub fn stage(&self) -> Option<u64> {
        match self.position.miliastra {
            Some(Miliastra::Stage(id)) => Some(id),
            _ => None,
        }
    }

    pub fn endgame(&self) -> Option<Endgame> {
        self.position.endgame
    }

    /// Batches are left alone: in the Wonderland, they hold the scenes of its lobby and
    /// stages, which would look like the way back.
    pub fn command(&mut self, dir: Direction, id: u16, message: &[u8]) {
        let p = protocol::current();
        let Some(command) = p.identify(id) else {
            return;
        };
        if matches!(command, Command::Appear | Command::Team)
            && matches!(self.position.endgame, Some(Endgame::Stygian(_)))
        {
            match Message::new(message) {
                Some(message) if command == Command::Appear => self.boss(message),
                // After a fight, the player returns alone to the waiting room, with no
                // scene change. The team, however, arrives before the boss.
                Some(message) if message.messages(p.team.member).count() == 1 => {
                    self.position.endgame = Some(Endgame::Stygian(None));
                }
                _ => {}
            }
            return;
        }
        if dir != Direction::Received
            || !matches!(
                command,
                Command::Area
                    | Command::Scene
                    | Command::Dungeon
                    | Command::Wonderland
                    | Command::Loading
            )
        {
            return;
        }
        let Some(message) = Message::new(message) else {
            return;
        };
        match command {
            Command::Area => {
                let (Some(kind), Some(area)) = (message.int(p.area.kind), message.int(p.area.id))
                else {
                    return;
                };
                self.area(kind, area);
            }
            Command::Scene => {
                if let Some(scene) = message.int(p.scene.id) {
                    self.scene(scene);
                }
            }
            Command::Wonderland => {
                if let Some(state) = message.int(p.wonderland.state) {
                    self.wonderland(state != p.wonderland.left);
                    // The loading screen gives the stage, before this or after.
                    if state == p.wonderland.lobby {
                        self.position.miliastra = Some(Miliastra::Lobby);
                    } else if matches!(self.position.miliastra, Some(Miliastra::Lobby)) {
                        self.position.miliastra = None;
                    }
                }
            }
            Command::Loading => {
                if let Some(stage) = p.loading.stage(message) {
                    self.wonderland(true);
                    self.position.miliastra = Some(Miliastra::Stage(stage));
                }
            }
            // On refusal, the server normally returns no ID.
            _ => {
                self.position.entering_dungeon = message.int(p.dungeon.id).is_some();
            }
        }
    }

    fn boss(&mut self, message: Message) {
        let p = protocol::current();
        let today = endgame::today();
        for entity in message.messages(p.appear.entity) {
            let monster = entity
                .message(p.entity.monster)
                .and_then(|m| m.int(p.entity.monster_id));
            let found = monster.and_then(|m| TABLE.stygian(m, level(entity), &today));
            if found.is_some() {
                self.position.endgame = Some(Endgame::Stygian(found));
            }
        }
    }

    fn area(&mut self, kind: u64, area: u64) {
        match kind {
            1 => {
                // The subzone is only sent when there is one.
                self.position.zone = Some(area);
                self.position.subzone = None;
                if self.zones.zone(area).is_none() {
                    self.report(format!("zone {area}"));
                }
            }
            2 => {
                self.position.subzone = Some(area);
                if self.zones.subzone(area).is_none() {
                    self.report(format!("subzone {area}"));
                }
            }
            _ => self.report(format!("area_type {kind}, area_id {area}")),
        }
    }

    fn scene(&mut self, scene: u64) {
        let entering = std::mem::take(&mut self.position.entering_dungeon);
        // Same scene: a simple teleport, or a restarted domain.
        if self.position.scene == Some(scene) {
            return;
        }
        self.position.scene = Some(scene);
        self.position.in_dungeon = entering;
        self.position.endgame = TABLE.scene(scene);
        self.position.miliastra = None;
        if self.position.endgame.is_some() {
            return;
        }
        if !entering
            && !protocol::current().scene.world.contains(&scene)
            && self.zones.scene(scene).is_none()
        {
            self.report(format!("scene {scene}"));
        }
    }

    fn wonderland(&mut self, inside: bool) {
        if inside {
            self.position.endgame = Some(Endgame::Wonderland);
            // The next scene counts, even if it is the one left on entering.
            self.position.scene = None;
        } else if self.position.endgame == Some(Endgame::Wonderland) {
            self.position.endgame = None;
            self.position.miliastra = None;
        }
    }

    fn report(&mut self, what: String) {
        if self.reported.insert(what.clone()) {
            self.unknown.push(what);
        }
    }

    fn image(&self, region: &str) -> Option<Image> {
        let key = self.zones.image(region)?.to_owned();
        Some(Image {
            key,
            text: region.to_owned(),
        })
    }

    /// `None` while the player's location is unknown.
    pub fn shown(&self) -> Option<Shown> {
        let p = &self.position;
        if let Some(name) = p.scene.and_then(|s| self.zones.scene(s)) {
            return Some(Shown {
                details: name.to_owned(),
                state: None,
                image: None,
                area: None,
            });
        }
        if let Some(at) = &p.endgame {
            let texts = endgame::texts(self.zones.lang);
            let image = match at {
                Endgame::Stygian(Some(stygian)) => TABLE.image(stygian.boss).map(|key| Image {
                    key,
                    text: texts.boss(stygian.boss).to_owned(),
                }),
                Endgame::Wonderland => Some(Image {
                    key: endgame::wonderland_image(),
                    text: texts.title(at),
                }),
                _ => at.emblem().and_then(|name| {
                    Some(Image {
                        key: images::address(&format!("{}/{name}", endgame::MODES))?,
                        text: texts.title(at),
                    })
                }),
            };
            return Some(Shown {
                details: texts.title(at),
                state: match at {
                    Endgame::Stygian(None) => texts.season(&endgame::today()).map(str::to_owned),
                    Endgame::Wonderland => match p.miliastra {
                        Some(Miliastra::Lobby) => Some(texts.lobby.clone()),
                        // Its name is asked to HoYoLAB: see `stages`.
                        _ => None,
                    },
                    _ => texts.detail(at),
                },
                image,
                area: None,
            });
        }
        let zone = p.zone.map(|id| self.zones.zone(id));
        if p.in_dungeon {
            return Some(Shown {
                details: self.zones.dungeon().to_owned(),
                state: zone.flatten().map(|z| z.region.clone()),
                image: zone.flatten().and_then(|z| self.image(&z.region)),
                area: None,
            });
        }
        let subzone = p.subzone.and_then(|id| self.zones.subzone(id));
        Some(match zone? {
            Some(zone) => Shown {
                details: zone.region.clone(),
                state: Some(subzone.unwrap_or(&zone.name).to_owned()),
                image: self.image(&zone.region),
                area: p.zone,
            },
            None => Shown {
                details: UNKNOWN_REGION.to_owned(),
                state: subzone.map(str::to_owned),
                image: None,
                area: None,
            },
        })
    }
}

pub(crate) fn level(entity: Message) -> Option<u64> {
    let p = protocol::current();
    entity
        .messages(p.entity.level)
        .find(|prop| prop.int(p.prop.id) == Some(PROP_LEVEL))
        .and_then(|prop| prop.message(p.prop.value)?.int(p.prop.value))
}
