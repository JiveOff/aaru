//! ID de commandes et numéros de champs, relevés avec `analyze` sur la 7.3.
//! Ils changent à chaque version du jeu.

/// Réponse du serveur au changement de zone (`EnterWorldAreaRsp` supposé).
pub const AREA_RSP: u16 = 20808;
pub const AREA_RSP_TYPE: u32 = 12;
pub const AREA_RSP_ID: u32 = 3;

/// Reçue à chaque chargement, avec la scène d'arrivée.
pub const SCENE: u16 = 9390;
pub const SCENE_ID: u32 = 8;

/// Réponse du serveur à l'entrée en donjon, juste avant `SCENE`.
pub const DUNGEON_ENTER_RSP: u16 = 24530;
pub const DUNGEON_ENTER_RSP_ID: u32 = 2;

/// Scènes de monde ouvert, où la zone fait foi.
pub const WORLD_SCENES: [u64; 12] = [3, 4, 5, 6, 7, 9, 10, 11, 100, 101, 102, 103];

/// Lot de commandes groupées par le jeu : 10 = { 1 = corps, 10 = ID }.
pub const UNION: u16 = 4746;
pub const UNION_ITEM: u32 = 10;
pub const UNION_ITEM_BODY: u32 = 1;
pub const UNION_ITEM_ID: u32 = 10;

/// Actions de combat (`CombatInvocationsNotify` supposé).
pub const COMBAT: u16 = 4369;
pub const COMBAT_ENTRY: u32 = 11;
pub const COMBAT_ENTRY_DATA: u32 = 4;
pub const COMBAT_ENTRY_KIND: u32 = 5;
pub const COMBAT_KIND_HIT: u64 = 1;
pub const COMBAT_KIND_MOTION: u64 = 7;
/// Dans les données d'un déplacement : 1 = entité, 2 = { 1 = position, 4 = état }.
pub const MOTION_ENTITY: u32 = 1;
pub const MOTION_INFO: u32 = 2;
pub const MOTION_POSITION: u32 = 1;
pub const MOTION_STATE: u32 = 4;
pub const MOTION_JUMP: u64 = 11;
/// Départ d'une esquive ; la course qui suit est l'état 6.
pub const MOTION_DASH: u64 = 41;
/// Dans les données d'un coup : le résultat de l'attaque.
pub const HIT_RESULT: u32 = 10;
pub const HIT_ELEMENT: u32 = 2;
pub const HIT_CRIT: u32 = 6;
pub const HIT_TARGET: u32 = 9;
/// Effet à l'origine du coup : 5 = entité qui l'a lancé, 9 = son numéro chez elle.
pub const HIT_ABILITY: u32 = 10;
pub const HIT_ABILITY_CASTER: u32 = 5;
pub const HIT_ABILITY_NUMBER: u32 = 9;
/// Quelle étape de l'effet a porté le coup, voir `steps::ability`.
pub const HIT_ABILITY_PLACE: u32 = 15;
/// Empreinte du nom de l'animation, pour un coup porté par l'arme elle-même.
pub const HIT_EVENT: u32 = 948;
pub const HIT_ATTACKER: u32 = 12;
pub const HIT_DAMAGE: u32 = 14;
/// Le serveur renvoie chaque coup en recalculant `HIT_DAMAGE`, parfois différent
/// au dernier chiffre. Ces trois champs restent identiques dans les deux copies.
pub const HIT_SENT_DAMAGE: u32 = 1687;
pub const HIT_SERIAL: u32 = 838;
pub const HIT_STAMP: u32 = 1799;

/// Apparition d'entités à portée.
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
/// Effets déjà en place : 21 = { 1 = { 3 = effet, répété } }.
pub const ENTITY_ABILITIES: u32 = 21;
pub const ENTITY_ABILITIES_STATE: u32 = 1;
pub const ENTITY_ABILITY: u32 = 3;

/// Un effet : 1 = { 2 = empreinte de son nom }, 4 = numéro chez son lanceur.
pub const ABILITY_NAME: u32 = 1;
pub const ABILITY_NAME_HASH: u32 = 2;
pub const ABILITY_NUMBER: u32 = 4;

/// Effets ajoutés en cours de jeu : 1 = { 12 = entité, 14 = { 2 = effet } }.
pub const ABILITIES: u16 = 27029;
pub const ABILITIES_ENTRY: u32 = 1;
pub const ABILITIES_ENTRY_ENTITY: u32 = 12;
pub const ABILITIES_ENTRY_DATA: u32 = 14;
pub const ABILITIES_ENTRY_ADDED: u32 = 2;

/// Équipement visible, dans `ENTITY_AVATAR` : arme (4 = GUID), artefacts (2 = GUID).
pub const ENTITY_AVATAR_WEAPON: u32 = 8;
pub const ENTITY_AVATAR_WEAPON_GUID: u32 = 4;
pub const ENTITY_AVATAR_ARTIFACT: u32 = 9;
pub const ENTITY_AVATAR_ARTIFACT_GUID: u32 = 2;

/// Tous les personnages et tout l'inventaire, reçus à la connexion. Leur
/// contenu est décodé par auto-artifactarium.
pub const AVATARS: u16 = 3249;
pub const ITEMS: u16 = 28546;

/// Une pièce d'équipement change ; sans GUID d'objet, elle est retirée.
pub const EQUIP: u16 = 29234;
pub const EQUIP_ITEM_GUID: u32 = 5;
pub const EQUIP_AVATAR_GUID: u32 = 14;
/// 1 à 5 : fleur à couronne ; 6 : arme.
pub const EQUIP_SLOT: u32 = 15;

/// Statistiques recalculées d'un personnage, buffs de combat compris.
pub const STATS: u16 = 2799;
pub const STATS_AVATAR_GUID: u32 = 10;
pub const STATS_ENTRY: u32 = 12;
pub const STATS_ENTRY_ID: u32 = 1;
pub const STATS_ENTRY_VALUE: u32 = 2;

/// Objet créé par le jeu lui-même (projectile, invocation) : le serveur ne
/// l'annonce pas dans `APPEAR`.
pub const LOCAL_GADGET: u16 = 20129;
pub const LOCAL_GADGET_ID: u32 = 11;
/// Entité qui l'a créé, parfois un autre objet.
pub const LOCAL_GADGET_OWNER: u32 = 2;
/// Type d'objet, voir `[gadgets]` dans `data/origins.toml`.
pub const LOCAL_GADGET_TYPE: u32 = 12;
/// Effet qui l'a créé : 2 = empreinte de son nom.
pub const LOCAL_GADGET_ABILITY: u32 = 639;

/// Attaque, compétence ou déchaînement lancé par le joueur, à chaque appui.
pub const CAST: u16 = 20286;
pub const CAST_SKILL: u32 = 5;

/// Exploration, à la connexion : deux listes de même longueur.
pub const EXPLORATION: u16 = 4480;
pub const EXPLORATION_AREAS: u32 = 15;
pub const EXPLORATION_POINTS: u32 = 13;

/// Équipe : 10 = { 1 = entité, 5 = description d'entité }.
pub const TEAM: u16 = 6295;
pub const TEAM_MEMBER: u32 = 10;
pub const TEAM_MEMBER_ENTITY: u32 = 5;

/// Propriétés d'une entité qui changent : 6 = { 1 = propriété, 2 = valeur }.
pub const PROPS: u16 = 6587;
pub const PROPS_ENTITY: u32 = 10;
pub const PROPS_PROP: u32 = 6;
pub const PROP_ID: u32 = 1;
pub const PROP_VALUE: u32 = 2;
pub const PROP_HP: u64 = 1010;
pub const PROP_MAX_HP: u64 = 2000;
pub const PROP_LEVEL: u64 = 4001;

/// Profil du joueur, à la connexion ; aussi celui d'un autre joueur qu'on consulte.
pub const PROFILE: u16 = 2548;
pub const PROFILE_DETAIL: u32 = 4;
pub const PROFILE_UID: u32 = 1;
pub const PROFILE_NICKNAME: u32 = 2;
pub const PROFILE_RANK: u32 = 3;
pub const PROFILE_CARD: u32 = 9;
pub const PROFILE_SIGNATURE: u32 = 11;
/// 12 = { 3 = photo de profil }.
pub const PROFILE_PICTURE: u32 = 12;
pub const PROFILE_PICTURE_ID: u32 = 3;

/// Tous les succès, à la connexion, puis ceux qui avancent en cours de jeu.
pub const ACHIEVEMENTS: u16 = 23781;
pub const ACHIEVEMENTS_ENTRY: u32 = 10;
pub const ACHIEVEMENTS_UPDATE: u16 = 24189;
pub const ACHIEVEMENTS_UPDATE_ENTRY: u32 = 4;
pub const ACHIEVEMENT_ID: u32 = 11;
/// 1 = à faire, 2 = fini, 3 = fini et récompense prise.
pub const ACHIEVEMENT_STATUS: u32 = 6;
pub const ACHIEVEMENT_DATE: u32 = 8;
pub const ACHIEVEMENT_PROGRESS: u32 = 12;
