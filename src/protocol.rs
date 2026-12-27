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
