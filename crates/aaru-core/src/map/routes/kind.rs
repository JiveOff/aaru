//! The kinds of points where a route starts.

/// The other places to teleport to that the site knows, by its number for them, with their icon.
/// They come with a quest: nothing must show them before.
const SPECIALS: [(u64, &str); 18] = [
    // Nod-Krai Meeting Point.
    (
        693,
        "labels/w-20260715-999b164dfe2839f138df178fb5327423_4211484202869230753",
    ),
    // The Alcor.
    (
        319,
        "labels/w-20240726-4a0f9e1667273d98ebe66fdfb99b331d_4041655545632778907",
    ),
    // Jade Chamber.
    (
        338,
        "labels/w-20240726-5f447e0aa6631d19cddaa725ac504871_8968142801522331020",
    ),
    // Fortress of Meropide.
    (
        761,
        "labels/w-20250908-b46f02fac298898fddb44a5f9852ea58_1420051285049065026",
    ),
    // Palais Mermonia.
    (
        517,
        "labels/w-20241017-fab55fb8ec3cca5cc6341d7cc4cf0377_4822961574418951602",
    ),
    // Tonatiuh.
    (
        658,
        "labels/w-20241122-34a1f0dae64d2cf3da9d4a0e299eafe0_7164719585206860417",
    ),
    // Obsidian Totem Pole.
    (
        659,
        "labels/w-20241122-bf19b26f8ab7d68d46cb3410088ac88b_2431260076850028149",
    ),
    // Canotila.
    (
        685,
        "labels/w-20250421-434886db91cc8ae7cb5f203e26355fb9_6564090287739206640",
    ),
    // Narzissenkreuz Ordo.
    (
        686,
        "labels/w-20250425-434886db91cc8ae7cb5f203e26355fb9_8807361944943701473",
    ),
    // Memory Core.
    (
        790,
        "labels/w-20260309-b3064cd8fb67848222d8db10406cc199_1500099385836242654",
    ),
    // Snezhnaya Meeting Point.
    (
        518,
        "labels/w-20260715-b66cc814ca8ad14429821888a4494d32_1961356929106993092",
    ),
    // High-Speed Transit Station.
    (
        821,
        "labels/w-20260602-8c9123c2d9f6f72527325f0564890161_7126515557255377979",
    ),
    // Space Lifeform Capture Station.
    (
        822,
        "labels/w-20260602-ff32dd4ac0045be44c9eff42290c9282_7993926288901368598",
    ),
    // Hidden Dwelling.
    (
        831,
        "labels/w-20260707-589ba4b65bf2c554863a8b012ea5f180_3004371925445343510",
    ),
    // Special Recruitment Project.
    (
        192,
        "labels/w-20260715-bb6b48a4636228e836995740bfc773b1_138319309918598142",
    ),
    // Zapolyarny Palace.
    (
        830,
        "labels/w-20261009-2446e7e7eca735a183ecee5b1207d969_1208059173427126120",
    ),
    // Novokitezhgrad.
    (
        832,
        "labels/w-20261105-c7b7396e22852977fe1cd06a6b3e8237_2146215123755941050",
    ),
    // Palace of Glacial Reflections.
    (
        887,
        "labels/w-20261105-04923ce94c6dfa1c8bebbbb190389dc2_138827448140308918",
    ),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Statue,
    Waypoint,
    Domain,
    /// One of `SPECIALS`, by its number on the site.
    Special(u64),
}

impl Kind {
    pub const COMMON: [Self; 3] = [Self::Statue, Self::Waypoint, Self::Domain];

    /// Its icon on the official map, for `images`.
    pub fn image(self) -> &'static str {
        match self {
            Self::Statue => "labels/w-20240726-c59585d1fabc9c22ad3fcf94e1622aa8_357413506633071859",
            Self::Waypoint => {
                "labels/w-20240726-7d650757c10b70cb42189f7fca0c9778_7547860493386240880"
            }
            Self::Domain => {
                "labels/w-20240726-3a8e4a03a49bae0a6cbab041c69fa282_5293688420901461881"
            }
            Self::Special(label) => {
                let special = SPECIALS.iter().find(|(known, _)| *known == label);
                special.map_or(Self::Waypoint.image(), |(_, image)| image)
            }
        }
    }

    /// From the number of a kind of points on the site.
    pub fn of_label(label: u64) -> Option<Self> {
        Some(match label {
            2 => Self::Statue,
            3 => Self::Waypoint,
            154 => Self::Domain,
            _ if SPECIALS.iter().any(|(known, _)| *known == label) => Self::Special(label),
            _ => return None,
        })
    }

    pub fn is_special(self) -> bool {
        matches!(self, Self::Special(_))
    }
}
