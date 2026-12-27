//! Suit l'endroit où se trouve le joueur à partir des commandes du jeu.

use std::collections::HashSet;

use crate::decoder::Direction;
use crate::endgame::{self, Endgame, TABLE};
use crate::proto::{Varint, varints};
use crate::protocol::*;
use crate::tree::Message;
use crate::zones::{UNKNOWN_REGION, Zones};

/// Ce qui est affiché sur Discord.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub details: String,
    pub state: Option<String>,
    pub image: Option<Image>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    /// Lien https, ou nom dans l'application Discord.
    pub key: String,
    /// Texte au survol.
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

    /// Change de langue sans perdre la position.
    pub fn set_zones(&mut self, zones: Zones) {
        self.zones = zones;
    }

    /// À appeler quand le jeu est fermé.
    pub fn reset(&mut self) {
        self.position = Position::default();
    }

    /// ID absents de la table, signalés une seule fois chacun.
    pub fn take_unknown(&mut self) -> Vec<String> {
        std::mem::take(&mut self.unknown)
    }

    pub fn endgame(&self) -> Option<Endgame> {
        self.position.endgame
    }

    pub fn command(&mut self, dir: Direction, id: u16, message: &[u8]) {
        if [APPEAR, TEAM].contains(&id)
            && matches!(self.position.endgame, Some(Endgame::Stygian(_)))
        {
            match Message::new(message) {
                Some(message) if id == APPEAR => self.boss(message),
                // Après un combat, on revient seul dans la salle d'attente, sans
                // changer de scène. L'équipe, elle, arrive avant le boss.
                Some(message) if message.messages(TEAM_MEMBER).count() == 1 => {
                    self.position.endgame = Some(Endgame::Stygian(None));
                }
                _ => {}
            }
            return;
        }
        if dir != Direction::Received || ![AREA_RSP, SCENE, DUNGEON_ENTER_RSP].contains(&id) {
            return;
        }
        let Some(fields) = varints(message) else {
            return;
        };
        match id {
            AREA_RSP => {
                let (Some(kind), Some(area)) =
                    (get(&fields, AREA_RSP_TYPE), get(&fields, AREA_RSP_ID))
                else {
                    return;
                };
                self.area(kind, area);
            }
            SCENE => {
                if let Some(scene) = get(&fields, SCENE_ID) {
                    self.scene(scene);
                }
            }
            // En cas de refus, le serveur ne renvoie normalement pas d'ID.
            _ => {
                self.position.entering_dungeon = get(&fields, DUNGEON_ENTER_RSP_ID).is_some();
            }
        }
    }

    /// Le boss donne le combat, et son niveau la difficulté.
    fn boss(&mut self, message: Message) {
        let today = endgame::today();
        for entity in message.messages(APPEAR_ENTITY) {
            let monster = entity
                .message(ENTITY_MONSTER)
                .and_then(|m| m.int(ENTITY_MONSTER_ID));
            let found = monster.and_then(|m| TABLE.stygian(m, level(entity), &today));
            if found.is_some() {
                self.position.endgame = Some(Endgame::Stygian(found));
            }
        }
    }

    fn area(&mut self, kind: u64, area: u64) {
        match kind {
            1 => {
                // La sous-zone n'est renvoyée que s'il y en a une.
                self.position.zone = Some(area);
                self.position.subzone = None;
                if self.zones.zone(area).is_none() {
                    self.report(format!("zone {area}"));
                }
            }
            2 => {
                self.position.subzone = Some(area);
                if self.zones.subzone(area).is_none() {
                    self.report(format!("sous-zone {area}"));
                }
            }
            _ => self.report(format!("area_type {kind}, area_id {area}")),
        }
    }

    fn scene(&mut self, scene: u64) {
        let entering = std::mem::take(&mut self.position.entering_dungeon);
        // Même scène : simple téléportation, ou donjon recommencé.
        if self.position.scene == Some(scene) {
            return;
        }
        self.position.scene = Some(scene);
        self.position.in_dungeon = entering;
        self.position.endgame = TABLE.scene(scene);
        if self.position.endgame.is_some() {
            return;
        }
        if !entering && !WORLD_SCENES.contains(&scene) && self.zones.scene(scene).is_none() {
            self.report(format!("scène {scene}"));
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

    /// `None` tant qu'on ne sait pas où est le joueur.
    pub fn shown(&self) -> Option<Shown> {
        let p = &self.position;
        if let Some(name) = p.scene.and_then(|s| self.zones.scene(s)) {
            return Some(Shown {
                details: name.to_owned(),
                state: None,
                image: None,
            });
        }
        if let Some(at) = &p.endgame {
            let texts = endgame::texts(self.zones.lang);
            let image = match at {
                Endgame::Stygian(Some(stygian)) => {
                    TABLE.image(stygian.boss).map(|key| (key, stygian.boss))
                }
                _ => None,
            };
            return Some(Shown {
                details: texts.title(at),
                state: match at {
                    Endgame::Stygian(None) => texts.season(&endgame::today()).map(str::to_owned),
                    _ => texts.detail(at),
                },
                image: image.map(|(key, boss)| Image {
                    key,
                    text: texts.boss(boss).to_owned(),
                }),
            });
        }
        let zone = p.zone.map(|id| self.zones.zone(id));
        if p.in_dungeon {
            return Some(Shown {
                details: self.zones.dungeon().to_owned(),
                state: zone.flatten().map(|z| z.region.clone()),
                image: zone.flatten().and_then(|z| self.image(&z.region)),
            });
        }
        let subzone = p.subzone.and_then(|id| self.zones.subzone(id));
        Some(match zone? {
            Some(zone) => Shown {
                details: zone.region.clone(),
                state: Some(subzone.unwrap_or(&zone.nom).to_owned()),
                image: self.image(&zone.region),
            },
            None => Shown {
                details: UNKNOWN_REGION.to_owned(),
                state: subzone.map(str::to_owned),
                image: None,
            },
        })
    }
}

/// Niveau d'une entité qui apparaît.
pub(crate) fn level(entity: Message) -> Option<u64> {
    entity
        .messages(ENTITY_LEVEL)
        .find(|p| p.int(PROP_ID) == Some(PROP_LEVEL))
        .and_then(|p| p.message(PROP_VALUE)?.int(PROP_VALUE))
}

fn get(fields: &[Varint], field: u32) -> Option<u64> {
    fields.iter().find(|f| f.path == [field]).map(|f| f.value)
}
