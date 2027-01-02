//! Command IDs and field numbers, from `config/protocol.toml`, where each one is
//! described. They change with every game version.

pub mod proto;
pub mod tree;

use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::sync::OnceLock;

use anyhow::{Context, Result, anyhow, bail};
use serde::Deserialize;

use crate::protocol::tree::Message;

/// Properties, in `Prop::id`: part of the game data, the same in every version.
pub const PROP_HP: u64 = 1010;
pub const PROP_MAX_HP: u64 = 2000;
pub const PROP_LEVEL: u64 = 4001;
/// Resistances of an entity, in `gear::RESISTS` order. 0.1 is 10%.
pub const PROP_RESISTS: [u64; 8] = [29, 50, 52, 53, 51, 56, 54, 55];

static CURRENT: OnceLock<Protocol> = OnceLock::new();

/// The properties of an entity, such as its HP.
pub fn props(message: tree::Message<'_>, field: u32) -> impl Iterator<Item = (u64, f32)> {
    let p = &current().prop;
    let prop = |prop: tree::Message| {
        // A zero value may be omitted.
        Some((prop.int(p.id)?, prop.float(p.value).unwrap_or_default()))
    };
    message.messages(field).filter_map(prop)
}

/// The numbers in use: those given to `load`, otherwise the embedded ones.
pub fn current() -> &'static Protocol {
    CURRENT.get_or_init(embedded)
}

/// The project's file, for the command-line tools: editing it needs no rebuild.
pub fn load_project() -> Result<()> {
    load(Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../config/protocol.toml"
    )))
}

/// Uses the numbers of this file, unless it is missing or made for an older game
/// version than the embedded ones. Call before anything reads a packet.
pub fn load(path: &Path) -> Result<()> {
    let text = match fs::read_to_string(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        text => text.with_context(|| path.display().to_string())?,
    };
    let protocol = Protocol::parse(&text).with_context(|| path.display().to_string())?;
    if protocol.game < embedded().game {
        return Ok(());
    }
    CURRENT
        .set(protocol)
        .map_err(|_| anyhow!("packet numbers are already in use"))
}

fn embedded() -> Protocol {
    Protocol::parse(include_str!("../../../config/protocol.toml")).expect("config/protocol.toml")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Area,
    Scene,
    Dungeon,
    Wonderland,
    Stage,
    Loading,
    StageTimer,
    Union,
    Combat,
    Engaged,
    DomainEnd,
    Appear,
    ObjectState,
    Challenge,
    ChestOpened,
    Disappear,
    TalkStart,
    TalkEnd,
    LoadingEnd,
    Menu,
    Heartbeat,
    Pings,
    FirstEffects,
    Abilities,
    Reaction,
    Avatars,
    Items,
    Equip,
    TalentSet,
    Constellation,
    Stats,
    Change,
    LocalGadget,
    Cast,
    Exploration,
    Unlocked,
    NewlyUnlocked,
    Quests,
    QuestUpdate,
    QuestSteps,
    QuestStepUpdate,
    Team,
    Props,
    Profile,
    NewPicture,
    NewCard,
    NewSignature,
    Achievements,
    AchievementsUpdate,
    Wish,
    WishScreen,
    WishList,
    GivenCharacter,
    GainedItems,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Protocol {
    /// Game version, such as (7, 3).
    pub game: (u32, u32),
    pub area: Area,
    pub scene: Scene,
    pub dungeon: Dungeon,
    pub wonderland: Wonderland,
    pub stage: Stage,
    pub loading: Loading,
    pub stage_timer: StageTimer,
    pub union: Union,
    pub combat: Combat,
    pub engaged: Engaged,
    pub domain_end: DomainEnd,
    pub motion: Motion,
    pub talk: Talk,
    pub menu: Menu,
    pub heartbeat: Heartbeat,
    pub pings: Pings,
    pub hit: Hit,
    pub heal: Heal,
    pub appear: Appear,
    pub entity: Entity,
    pub object_state: ObjectState,
    pub challenge: Challenge,
    pub seelie: Seelie,
    pub rocks: Rocks,
    pub disappear: Disappear,
    pub particle: Particle,
    pub chest_opened: ChestOpened,
    pub ability: Ability,
    pub first_effects: FirstEffects,
    pub abilities: Abilities,
    pub effect: Effect,
    pub reaction: Reaction,
    pub avatars: Avatars,
    pub items: Items,
    pub equip: Equip,
    pub talent_set: TalentSet,
    pub constellation: Constellation,
    pub stats: Stats,
    pub change: Change,
    pub local_gadget: LocalGadget,
    pub cast: Cast,
    pub exploration: Exploration,
    pub unlocked: Unlocked,
    pub newly_unlocked: Unlocked,
    pub quests: Quests,
    pub quest_update: Quests,
    pub quest: Quest,
    pub quest_steps: Quests,
    pub quest_step_update: Quests,
    pub quest_step: QuestStep,
    pub team: Team,
    pub props: Props,
    pub prop: Prop,
    pub profile: Profile,
    pub new_picture: NewPicture,
    pub new_card: NewCard,
    pub new_signature: NewSignature,
    pub wish: Wish,
    pub gain: Gain,
    pub web_key: WebKeys,
    pub achievements: Achievements,
    pub achievements_update: AchievementsUpdate,
    pub achievement: Achievement,
}

impl Protocol {
    fn parse(text: &str) -> Result<Self> {
        let protocol: Self = toml::from_str(text)?;
        let commands = protocol.commands();
        for (i, (id, command)) in commands.iter().enumerate() {
            if let Some((_, other)) = commands[..i].iter().find(|(other, _)| other == id) {
                bail!("{other:?} and {command:?} have the same ID, {id}");
            }
        }
        Ok(protocol)
    }

    pub fn identify(&self, id: u16) -> Option<Command> {
        let mut commands = self.commands().into_iter();
        commands.find(|(known, _)| *known == id).map(|(_, c)| c)
    }

    /// The commands of a batch, or the command itself.
    pub fn open<'a>(&self, id: u16, message: &'a [u8]) -> Vec<(u16, &'a [u8])> {
        if id != self.union.command {
            return vec![(id, message)];
        }
        let Some(message) = Message::new(message) else {
            return Vec::new();
        };
        let items = message.messages(self.union.item).filter_map(|item| {
            let id = u16::try_from(item.int(self.union.id)?).ok()?;
            Some((id, item.message(self.union.body)?.bytes()))
        });
        items.filter(|(id, _)| *id != self.union.command).collect()
    }

    fn commands(&self) -> [(u16, Command); 54] {
        [
            (self.area.command, Command::Area),
            (self.scene.command, Command::Scene),
            (self.dungeon.command, Command::Dungeon),
            (self.wonderland.command, Command::Wonderland),
            (self.stage.command, Command::Stage),
            (self.loading.command, Command::Loading),
            (self.stage_timer.command, Command::StageTimer),
            (self.union.command, Command::Union),
            (self.combat.command, Command::Combat),
            (self.engaged.command, Command::Engaged),
            (self.domain_end.command, Command::DomainEnd),
            (self.appear.command, Command::Appear),
            (self.object_state.command, Command::ObjectState),
            (self.challenge.command, Command::Challenge),
            (self.chest_opened.command, Command::ChestOpened),
            (self.disappear.command, Command::Disappear),
            (self.talk.start, Command::TalkStart),
            (self.talk.end, Command::TalkEnd),
            (self.loading.end, Command::LoadingEnd),
            (self.menu.command, Command::Menu),
            (self.heartbeat.command, Command::Heartbeat),
            (self.pings.command, Command::Pings),
            (self.first_effects.command, Command::FirstEffects),
            (self.abilities.command, Command::Abilities),
            (self.reaction.command, Command::Reaction),
            (self.avatars.command, Command::Avatars),
            (self.items.command, Command::Items),
            (self.equip.command, Command::Equip),
            (self.talent_set.command, Command::TalentSet),
            (self.constellation.command, Command::Constellation),
            (self.stats.command, Command::Stats),
            (self.change.command, Command::Change),
            (self.local_gadget.command, Command::LocalGadget),
            (self.cast.command, Command::Cast),
            (self.exploration.command, Command::Exploration),
            (self.unlocked.command, Command::Unlocked),
            (self.newly_unlocked.command, Command::NewlyUnlocked),
            (self.quests.command, Command::Quests),
            (self.quest_update.command, Command::QuestUpdate),
            (self.quest_steps.command, Command::QuestSteps),
            (self.quest_step_update.command, Command::QuestStepUpdate),
            (self.team.command, Command::Team),
            (self.props.command, Command::Props),
            (self.profile.command, Command::Profile),
            (self.new_picture.command, Command::NewPicture),
            (self.new_card.command, Command::NewCard),
            (self.new_signature.command, Command::NewSignature),
            (self.achievements.command, Command::Achievements),
            (
                self.achievements_update.command,
                Command::AchievementsUpdate,
            ),
            (self.wish.command, Command::Wish),
            (self.wish.screen, Command::WishScreen),
            (self.wish.list, Command::WishList),
            (self.gain.character, Command::GivenCharacter),
            (self.gain.items, Command::GainedItems),
        ]
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Area {
    pub command: u16,
    pub kind: u32,
    pub id: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    pub command: u16,
    pub id: u32,
    pub player: u32,
    pub host: u32,
    pub world: Vec<u64>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dungeon {
    pub command: u16,
    pub id: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wonderland {
    pub command: u16,
    pub state: u32,
    pub lobby: u64,
    pub left: u64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stage {
    pub command: u16,
    pub info: u32,
    pub id: u32,
    pub dps_tests: Vec<DpsTest>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DpsTest {
    pub id: u64,
    /// The first hit starts the timer, and counts.
    #[serde(default)]
    pub on_hit: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Loading {
    pub command: u16,
    pub end: u16,
    pub stage: u32,
    pub info: u32,
    pub id: u32,
}

impl Loading {
    pub fn stage(&self, message: Message) -> Option<u64> {
        message
            .message(self.stage)?
            .message(self.info)?
            .int(self.id)
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StageTimer {
    pub command: u16,
    pub timer: u32,
    pub elapsed: u32,
    pub state: u32,
    pub key: u32,
    pub key_id: u32,
    pub owner: u32,
    pub stage: u64,
    pub started: u64,
    pub stopped: u64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Union {
    pub command: u16,
    pub item: u32,
    pub body: u32,
    pub id: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Engaged {
    pub command: u16,
    pub monster: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DomainEnd {
    pub command: u16,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Combat {
    pub command: u16,
    pub entry: u32,
    pub data: u32,
    pub kind: u32,
    pub hit: u64,
    pub motion: u64,
    pub heal: u64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Heal {
    pub source: u32,
    pub target: u32,
    pub amount: u32,
    pub gained: u32,
    pub tag: u32,
    pub food: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Motion {
    pub entity: u32,
    pub info: u32,
    pub position: u32,
    pub rotation: u32,
    pub state: u32,
    pub jump: u64,
    pub dash: u64,
    pub still: u64,
    pub walk: u64,
    pub run: u64,
    pub sprint: u64,
    pub busy: u64,
    pub paused: u64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Talk {
    pub start: u16,
    pub end: u16,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Menu {
    pub command: u16,
    pub open: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Heartbeat {
    pub command: u16,
    pub fps: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pings {
    pub command: u16,
    pub player: u32,
    pub ping: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hit {
    pub result: u32,
    pub element: u32,
    pub crit: u32,
    pub target: u32,
    pub attacker: u32,
    pub damage: u32,
    pub event: u32,
    pub sent_damage: u32,
    pub absorbed: u32,
    pub serial: u32,
    pub refused: u64,
    pub stamp: u32,
    pub ability: u32,
    pub ability_caster: u32,
    pub ability_number: u32,
    pub ability_place: u32,
    pub collision: u32,
    pub point: u32,
    pub amplified: u32,
    pub added: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Appear {
    pub command: u16,
    pub entity: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entity {
    pub id: u32,
    pub motion: u32,
    pub prop: u32,
    pub level: u32,
    pub avatar: u32,
    pub avatar_id: u32,
    pub weapon: u32,
    pub weapon_guid: u32,
    pub artifact: u32,
    pub artifact_guid: u32,
    pub monster: u32,
    pub monster_id: u32,
    pub monster_group: u32,
    pub monster_config: u32,
    pub monster_affix: u32,
    pub gadget: u32,
    pub gadget_owner: u32,
    pub gadget_kind: u32,
    pub gadget_group: u32,
    pub gadget_config: u32,
    pub gadget_state: u32,
    pub gadget_gather: u32,
    pub gather_item: u32,
    pub abilities: u32,
    pub abilities_state: u32,
    pub ability: u32,
    pub shared_param: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObjectState {
    pub command: u16,
    pub entity: u32,
    pub state: u32,
    pub opened: u64,
    pub brambles: u64,
    pub frozen: u64,
    pub rock: u64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Challenge {
    pub command: u16,
    pub group: u32,
    pub starters: Vec<u64>,
    pub running: u64,
    pub done: u64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Unlocked {
    pub command: u16,
    pub scene: u32,
    pub points: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Quests {
    pub command: u16,
    pub entry: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Quest {
    pub id: u32,
    pub finished: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuestStep {
    pub id: u32,
    pub state: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rocks {
    pub gadget: u64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Disappear {
    pub command: u16,
    pub entities: u32,
    pub reason: u32,
    pub taken: u64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Particle {
    pub made: u64,
    pub position: u32,
    pub ball: u32,
    pub info: u32,
    pub item: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Seelie {
    pub guide: u64,
    pub courts: Vec<u64>,
    pub arrived: u64,
    pub done: u64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChestOpened {
    pub command: u16,
    pub group: u32,
    pub config: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ability {
    pub name: u32,
    pub name_hash: u32,
    pub number: u32,
    pub param: u32,
    pub param_name: u32,
    pub param_value: u32,
    pub changed_param: u64,
    pub all_params: u64,
    pub all_params_list: u32,
    pub shared_param: u64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FirstEffects {
    pub command: u16,
    pub entry: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Abilities {
    pub command: u16,
    pub entry: u32,
    pub entity: u32,
    pub data: u32,
    pub added: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Effect {
    pub kind: u64,
    pub head: u32,
    pub step: u32,
    pub instance: u32,
    pub number: u32,
    pub caster: u32,
    pub server: u32,
    pub ended: u32,
    pub effect: u32,
    pub effect_hash: u32,
    pub data_caster: u32,
    pub property: u32,
    pub property_value: u32,
    pub property_name: u32,
    pub timer: u64,
    pub left: u32,
    pub rate: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reaction {
    pub command: u16,
    pub entry: u32,
    pub target: u32,
    pub data: u32,
    pub kind: u32,
    pub triggered: u64,
    pub trigger: u32,
    pub id: u32,
    pub before: u32,
    pub after: u32,
    pub owned: u64,
    pub owner: u32,
    pub owned_id: u32,
    pub swirls: Vec<u64>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Avatars {
    pub command: u16,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Items {
    pub command: u16,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Equip {
    pub command: u16,
    pub item_guid: u32,
    pub avatar_guid: u32,
    pub slot: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WebKeys {
    pub wishes: String,
    pub feedback: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TalentSet {
    pub command: u16,
    pub avatar_guid: u32,
    pub id: u32,
    pub level: u32,
    pub extra_level: u32,
    pub constellation: u32,
    pub key: u32,
    pub value: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Constellation {
    pub command: u16,
    pub avatar_guid: u32,
    pub talent: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stats {
    pub command: u16,
    pub avatar_guid: u32,
    pub entry: u32,
    pub id: u32,
    pub value: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    pub command: u16,
    pub entity: u32,
    pub prop: u32,
    pub amount: u32,
    pub hp_reason: u32,
    pub fallen: u64,
    pub drained: u64,
    pub healed: u64,
    pub statue: u64,
    pub bond_reason: u32,
    pub bond_given: u64,
    pub bond_taken: u64,
    pub bond_paid: u64,
    pub energy_reason: u32,
    pub burst: u64,
    pub picked: u64,
    pub talent: u64,
    pub items: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LocalGadget {
    pub command: u16,
    pub id: u32,
    pub owner: u32,
    pub kind: u32,
    pub ability: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cast {
    pub command: u16,
    pub skill: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Exploration {
    pub command: u16,
    pub areas: u32,
    pub points: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Team {
    pub command: u16,
    pub member: u32,
    pub entity: u32,
    pub avatar_guid: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Props {
    pub command: u16,
    pub entity: u32,
    pub prop: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Prop {
    pub id: u32,
    pub value: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub command: u16,
    pub detail: u32,
    pub uid: u32,
    pub nickname: u32,
    pub rank: u32,
    pub card: u32,
    pub signature: u32,
    pub picture: u32,
    pub picture_id: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewPicture {
    pub command: u16,
    pub picture: u32,
    pub id: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewCard {
    pub command: u16,
    pub id: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewSignature {
    pub command: u16,
    pub text: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wish {
    pub command: u16,
    pub screen: u16,
    pub list: u16,
    pub banner: u32,
    pub entry: u32,
    pub item: u32,
    pub id: u32,
    pub radiance: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gain {
    pub character: u16,
    pub character_reason: u32,
    pub avatar: u32,
    pub is_converted: u32,
    pub converted: u32,
    pub converted_id: u32,
    pub converted_count: u32,
    pub items: u16,
    pub items_reason: u32,
    pub item: u32,
    pub id: u32,
    pub count: u32,
    pub quest: Vec<u64>,
    pub shop: Vec<u64>,
    pub event: Vec<u64>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Achievements {
    pub command: u16,
    pub entry: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AchievementsUpdate {
    pub command: u16,
    pub entry: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Achievement {
    pub id: u32,
    pub status: u32,
    pub date: u32,
    pub progress: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = include_str!("../../../config/protocol.toml");

    #[test]
    fn identifies_the_embedded_commands() {
        let protocol = embedded();
        assert_eq!(protocol.identify(9390), Some(Command::Scene));
        assert_eq!(protocol.identify(1), None);
    }

    #[test]
    fn refuses_a_file_that_would_read_nonsense() {
        let refused = |from: &str, to: &str| {
            assert!(TEXT.contains(from));
            let error = Protocol::parse(&TEXT.replace(from, to)).unwrap_err();
            format!("{error:#}")
        };
        let twice = refused("command = 9390", "command = 20808");
        assert_eq!(twice, "Area and Scene have the same ID, 20808");
        assert!(refused("stamp = 1799", "").contains("missing field `stamp`"));
        assert!(refused("stamp = 1799", "stanp = 1799").contains("unknown field `stanp`"));
    }
}
