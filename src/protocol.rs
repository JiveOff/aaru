//! Command IDs and field numbers, found with `analyze` on 7.3.
//! They change with every game version.

/// Server reply to a zone change (presumably `EnterWorldAreaRsp`).
pub const AREA_RSP: u16 = 20808;
pub const AREA_RSP_TYPE: u32 = 12;
pub const AREA_RSP_ID: u32 = 3;

/// Received on every loading screen, with the destination scene.
pub const SCENE: u16 = 9390;
pub const SCENE_ID: u32 = 8;

/// Server reply to entering a domain, just before `SCENE`.
pub const DUNGEON_ENTER_RSP: u16 = 24530;
pub const DUNGEON_ENTER_RSP_ID: u32 = 2;

/// Open-world scenes, where the zone is reliable.
pub const WORLD_SCENES: [u64; 12] = [3, 4, 5, 6, 7, 9, 10, 11, 100, 101, 102, 103];

/// Batch of commands grouped by the game: 10 = { 1 = body, 10 = ID }.
pub const UNION: u16 = 4746;
pub const UNION_ITEM: u32 = 10;
pub const UNION_ITEM_BODY: u32 = 1;
pub const UNION_ITEM_ID: u32 = 10;

/// Combat actions (presumably `CombatInvocationsNotify`).
pub const COMBAT: u16 = 4369;
pub const COMBAT_ENTRY: u32 = 11;
pub const COMBAT_ENTRY_DATA: u32 = 4;
pub const COMBAT_ENTRY_KIND: u32 = 5;
pub const COMBAT_KIND_HIT: u64 = 1;
pub const COMBAT_KIND_MOTION: u64 = 7;
/// In movement data: 1 = entity, 2 = { 1 = position, 4 = state }.
pub const MOTION_ENTITY: u32 = 1;
pub const MOTION_INFO: u32 = 2;
pub const MOTION_POSITION: u32 = 1;
pub const MOTION_STATE: u32 = 4;
pub const MOTION_JUMP: u64 = 11;
/// Start of a dash; the sprint that follows is state 6.
pub const MOTION_DASH: u64 = 41;
/// In hit data: the attack result.
pub const HIT_RESULT: u32 = 10;
pub const HIT_ELEMENT: u32 = 2;
pub const HIT_CRIT: u32 = 6;
pub const HIT_TARGET: u32 = 9;
/// Effect behind the hit: 5 = entity that cast it, 9 = its number on that entity.
pub const HIT_ABILITY: u32 = 10;
pub const HIT_ABILITY_CASTER: u32 = 5;
pub const HIT_ABILITY_NUMBER: u32 = 9;
/// Which step of the effect dealt the hit, see `steps::ability`.
pub const HIT_ABILITY_PLACE: u32 = 15;
/// Hash of the animation name, for a hit dealt by the weapon itself.
pub const HIT_EVENT: u32 = 948;
pub const HIT_ATTACKER: u32 = 12;
pub const HIT_DAMAGE: u32 = 14;
/// The server sends each hit back with `HIT_DAMAGE` recomputed, sometimes off by
/// the last digit. These three fields stay identical in both copies.
pub const HIT_SENT_DAMAGE: u32 = 1687;
pub const HIT_SERIAL: u32 = 838;
pub const HIT_STAMP: u32 = 1799;

/// Entities appearing within range.
pub const APPEAR: u16 = 23648;
pub const APPEAR_ENTITY: u32 = 7;
pub const ENTITY_ID: u32 = 2;
pub const ENTITY_PROP: u32 = 6;
pub const ENTITY_LEVEL: u32 = 5;
pub const ENTITY_AVATAR: u32 = 10;
pub const ENTITY_AVATAR_ID: u32 = 2;
pub const ENTITY_MONSTER: u32 = 11;
pub const ENTITY_MONSTER_ID: u32 = 1;
pub const ENTITY_GADGET: u32 = 13;
pub const ENTITY_GADGET_OWNER: u32 = 4;
/// Effects already in place: 21 = { 1 = { 3 = effect, repeated } }.
pub const ENTITY_ABILITIES: u32 = 21;
pub const ENTITY_ABILITIES_STATE: u32 = 1;
pub const ENTITY_ABILITY: u32 = 3;

/// An effect: 1 = { 2 = hash of its name }, 4 = number on its caster.
pub const ABILITY_NAME: u32 = 1;
pub const ABILITY_NAME_HASH: u32 = 2;
pub const ABILITY_NUMBER: u32 = 4;

/// Effects added during play: 1 = { 12 = entity, 14 = { 2 = effect } }.
pub const ABILITIES: u16 = 27029;
pub const ABILITIES_ENTRY: u32 = 1;
pub const ABILITIES_ENTRY_ENTITY: u32 = 12;
pub const ABILITIES_ENTRY_DATA: u32 = 14;
pub const ABILITIES_ENTRY_ADDED: u32 = 2;

/// Visible gear, in `ENTITY_AVATAR`: weapon (4 = GUID), artifacts (2 = GUID).
pub const ENTITY_AVATAR_WEAPON: u32 = 8;
pub const ENTITY_AVATAR_WEAPON_GUID: u32 = 4;
pub const ENTITY_AVATAR_ARTIFACT: u32 = 9;
pub const ENTITY_AVATAR_ARTIFACT_GUID: u32 = 2;

/// All characters and the whole inventory, received at login. Their content is
/// decoded by auto-artifactarium.
pub const AVATARS: u16 = 3249;
pub const ITEMS: u16 = 28546;

/// A piece of gear changes; without an item GUID, it is removed.
pub const EQUIP: u16 = 29234;
pub const EQUIP_ITEM_GUID: u32 = 5;
pub const EQUIP_AVATAR_GUID: u32 = 14;
/// 1 to 5: flower to circlet; 6: weapon.
pub const EQUIP_SLOT: u32 = 15;

/// A character's recomputed stats, combat buffs included.
pub const STATS: u16 = 2799;
pub const STATS_AVATAR_GUID: u32 = 10;
pub const STATS_ENTRY: u32 = 12;
pub const STATS_ENTRY_ID: u32 = 1;
pub const STATS_ENTRY_VALUE: u32 = 2;

/// Object created by the game itself (projectile, summon): the server does not
/// announce it in `APPEAR`.
pub const LOCAL_GADGET: u16 = 20129;
pub const LOCAL_GADGET_ID: u32 = 11;
/// Entity that created it, sometimes another object.
pub const LOCAL_GADGET_OWNER: u32 = 2;
/// Object type, see `[gadgets]` in `data/origins.toml`.
pub const LOCAL_GADGET_TYPE: u32 = 12;
/// Effect that created it: 2 = hash of its name.
pub const LOCAL_GADGET_ABILITY: u32 = 639;

/// Attack, skill or burst used by the player, on every press.
pub const CAST: u16 = 20286;
pub const CAST_SKILL: u32 = 5;

/// Exploration, at login: two lists of the same length.
pub const EXPLORATION: u16 = 4480;
pub const EXPLORATION_AREAS: u32 = 15;
pub const EXPLORATION_POINTS: u32 = 13;

/// Team: 10 = { 1 = entity, 5 = entity description }.
pub const TEAM: u16 = 6295;
pub const TEAM_MEMBER: u32 = 10;
pub const TEAM_MEMBER_ENTITY: u32 = 5;

/// Entity properties that change: 6 = { 1 = property, 2 = value }.
pub const PROPS: u16 = 6587;
pub const PROPS_ENTITY: u32 = 10;
pub const PROPS_PROP: u32 = 6;
pub const PROP_ID: u32 = 1;
pub const PROP_VALUE: u32 = 2;
pub const PROP_HP: u64 = 1010;
pub const PROP_MAX_HP: u64 = 2000;
pub const PROP_LEVEL: u64 = 4001;

/// The player's profile, at login; also that of another player being viewed.
pub const PROFILE: u16 = 2548;
pub const PROFILE_DETAIL: u32 = 4;
pub const PROFILE_UID: u32 = 1;
pub const PROFILE_NICKNAME: u32 = 2;
pub const PROFILE_RANK: u32 = 3;
pub const PROFILE_CARD: u32 = 9;
pub const PROFILE_SIGNATURE: u32 = 11;
/// 12 = { 3 = profile picture }.
pub const PROFILE_PICTURE: u32 = 12;
pub const PROFILE_PICTURE_ID: u32 = 3;

/// All achievements, at login, then those that progress during play.
pub const ACHIEVEMENTS: u16 = 23781;
pub const ACHIEVEMENTS_ENTRY: u32 = 10;
pub const ACHIEVEMENTS_UPDATE: u16 = 24189;
pub const ACHIEVEMENTS_UPDATE_ENTRY: u32 = 4;
pub const ACHIEVEMENT_ID: u32 = 11;
/// 1 = to do, 2 = done, 3 = done and reward claimed.
pub const ACHIEVEMENT_STATUS: u32 = 6;
pub const ACHIEVEMENT_DATE: u32 = 8;
pub const ACHIEVEMENT_PROGRESS: u32 = 12;
