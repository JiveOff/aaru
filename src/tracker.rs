//! Suit l'endroit où se trouve le joueur à partir des commandes du jeu.

use std::collections::HashSet;

use crate::decoder::Direction;
use crate::proto::{Varint, varints};
use crate::protocol::*;
use crate::zones::{UNKNOWN_REGION, Zones};

/// Les deux lignes affichées sur Discord.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub details: String,
    pub state: Option<String>,
}

#[derive(Default)]
struct Position {
    scene: Option<u64>,
    in_dungeon: bool,
    entering_dungeon: bool,
    zone: Option<u64>,
    subzone: Option<u64>,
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

    /// À appeler quand le jeu est fermé.
    pub fn reset(&mut self) {
        self.position = Position::default();
    }

    /// ID absents de la table, signalés une seule fois chacun.
    pub fn take_unknown(&mut self) -> Vec<String> {
        std::mem::take(&mut self.unknown)
    }

    pub fn command(&mut self, dir: Direction, id: u16, message: &[u8]) {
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
        if !entering && !WORLD_SCENES.contains(&scene) && self.zones.scene(scene).is_none() {
            self.report(format!("scène {scene}"));
        }
    }

    fn report(&mut self, what: String) {
        if self.reported.insert(what.clone()) {
            self.unknown.push(what);
        }
    }

    /// `None` tant qu'on ne sait pas où est le joueur.
    pub fn shown(&self) -> Option<Shown> {
        let p = &self.position;
        if let Some(name) = p.scene.and_then(|s| self.zones.scene(s)) {
            return Some(Shown {
                details: name.to_owned(),
                state: None,
            });
        }
        let zone = p.zone.map(|id| self.zones.zone(id));
        if p.in_dungeon {
            return Some(Shown {
                details: "Donjon".to_owned(),
                state: zone.flatten().map(|z| z.region.clone()),
            });
        }
        let subzone = p.subzone.and_then(|id| self.zones.subzone(id));
        Some(match zone? {
            Some(zone) => Shown {
                details: zone.region.clone(),
                state: Some(subzone.unwrap_or(&zone.nom).to_owned()),
            },
            None => Shown {
                details: UNKNOWN_REGION.to_owned(),
                state: subzone.map(str::to_owned),
            },
        })
    }
}

fn get(fields: &[Varint], field: u32) -> Option<u64> {
    fields.iter().find(|f| f.path == [field]).map(|f| f.value)
}
