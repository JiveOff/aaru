use super::*;
use crate::lang::Lang;

pub const UID: u64 = 700_000_001;

fn guid(n: u64) -> u64 {
    UID << 32 | n
}

/// A made-up account: Neuvillette with a weapon, a Hydro Traveler, and a spare artifact.
pub fn roster() -> Roster {
    let character = |avatar: u64, n, depot, equipped: &[u64]| {
        json!({
            "avatar": avatar, "guid": guid(n), "level": 80, "experience": 12,
            "ascension": 6, "constellations": 1, "friendship": 7, "depot": depot,
            "talents": [6, 9, 9], "base_talents": [6, 9, 9], "stats": {},
            "equipped": equipped,
        })
    };
    let hydro = (700..710).find(|depot| {
        let element =
            crate::account::gear::depot(*depot).and_then(crate::account::gear::Depot::element);
        element == Some(crate::combat::Element::Hydro)
    });
    serde_json::from_value(json!({
        "characters": [
            character(10000087, 1, json!(8701), &[guid(3)]),
            character(10000007, 2, json!(hydro.unwrap()), &[]),
        ],
        "items": {
            guid(3).to_string(): { "Weapon": {
                "id": 14511, "level": 90, "experience": 0, "ascension": 6,
                "refinement": 1, "locked": true,
            } },
            guid(4).to_string(): { "Artifact": {
                "id": 23684, "level": 1, "main": 10001, "subs": [501_221, 501_201],
                "inactive_subs": [], "locked": false,
            } },
        },
        "stacks": { "5": { "id": 104003, "count": 5 } },
        "wallet": { "202": 1000 },
    }))
    .unwrap()
}

pub fn account() -> Account {
    serde_json::from_value(json!({
        "profile": {
            "nickname": "Lumine", "rank": 58, "signature": "Ad astra",
            "card": 210001, "picture": 7101,
        },
        "achievements": {
            "80001": { "done": true, "at": 1_700_000_000, "current": 1 },
            "80002": { "done": true, "at": null, "current": 1 },
            "80003": { "done": false, "at": null, "current": 3 },
        },
        "exploration": { "1": 250 },
    }))
    .unwrap()
}

pub fn shared(roster: &Roster, account: &Account, parts: &[Part]) -> Shared {
    let names = Names::load(Lang::English).unwrap();
    Shared::new(
        UID,
        roster,
        account,
        &names,
        parts,
        &HiddenRarities::default(),
    )
}

#[test]
fn a_file_is_good_with_more() {
    let shared = shared(&roster(), &account(), &Part::ALL);
    let file = shared.file(Reason::Login, "session-of-a-login", 0, 1_800_000_000_000);
    assert_eq!(
        (&file["format"], &file["source"]),
        (&json!("GOOD"), &json!("Aaru"))
    );
    assert_eq!(file["leyline"], 1);
    assert_eq!(file["characters"][1]["key"], "TravelerHydro");
    assert_eq!(file["gi_characters"]["Neuvillette"]["friendship"], 7);
    // The game has no friendship for the Traveler.
    assert_eq!(file["gi_characters"]["TravelerHydro"], json!({ "exp": 12 }));
    assert_eq!(file["weapons"][0]["gi_guid"], guid(3).to_string());
    assert_eq!(file["weapons"][0]["location"], "Neuvillette");
    assert_eq!(file["artifacts"][0]["totalRolls"], 2);
    assert_eq!(file["gi_player"]["uid"], UID);
    assert_eq!(file["gi_player"]["ar"], 58);
    assert_eq!(file["gi_achievements"], json!([80001, 80002]));
    let times = json!({ "80001": 1_700_000_000 });
    assert_eq!(file["gi_achievement_times"], times);
    assert_eq!(file["gi_exploration"], json!({ "explore": { "1": 250 } }));
    assert_eq!(file["gi_off"], json!([]));
    assert_eq!(file["gi_capture"]["reason"], "login");
}

#[test]
fn what_is_not_shared_is_nowhere() {
    let file =
        |parts: &[Part]| shared(&roster(), &account(), parts).file(Reason::Login, "session", 0, 0);
    let nothing = file(&[]);
    let text = nothing.to_string();
    for secret in [
        "Lumine",
        "Ad astra",
        "Neuvillette",
        "HerosWit",
        "80001",
        "250",
    ] {
        assert!(!text.contains(secret), "{secret}");
    }
    assert_eq!(nothing["gi_player"], json!({ "uid": UID }));
    assert_eq!(nothing["gi_off"].as_array().unwrap().len(), Part::ALL.len());
    assert!(nothing.get("artifacts").is_none());
    let weapons = file(&[Part::Weapons]);
    assert!(weapons.get("characters").is_none() && weapons.get("weapons").is_some());
}

#[test]
fn a_delta_only_has_what_changed() {
    let (roster, account) = (roster(), account());
    let before = shared(&roster, &account, &Part::ALL);
    assert!(before.changes(&before).is_empty());

    let mut json = serde_json::to_value(&roster).unwrap();
    json["characters"][0]["base_talents"] = json!([6, 10, 9]);
    json["characters"][0]["equipped"] = json!([]);
    json["wallet"]["202"] = json!(400);
    json["items"]
        .as_object_mut()
        .unwrap()
        .remove(&guid(4).to_string());
    let mut later = account.clone();
    later.achievements.get_mut(&80003).unwrap().done = true;
    let after = shared(&serde_json::from_value(json).unwrap(), &later, &Part::ALL);

    let changes = after.changes(&before);
    let (weapon, artifact) = (guid(3).to_string(), guid(4).to_string());
    for change in [
        json!(["set", ["characters", "Neuvillette", "talent", "skill"], 10]),
        json!(["set", ["weapons", weapon, "location"], ""]),
        json!(["set", ["materials", "Mora"], 400]),
        json!(["set", ["achievements", "80003"], 0]),
        json!(["del", ["artifacts", artifact]]),
    ] {
        assert!(changes.contains(&change), "{change} not in {changes:?}");
    }
    assert_eq!(changes.len(), 5);
    let delta = after.delta(&changes, "session", "abc", 1, 2);
    assert_eq!((&delta["seq"], &delta["base"]), (&json!(1), &json!("abc")));
    assert_eq!(delta["sum"]["mora"], 400);
    assert_eq!(delta["sum"]["artifacts"], 0);
    let back = before.changes(&after);
    assert!(
        back.iter()
            .any(|c| c[0] == "add" && c[2]["setKey"].is_string())
    );
}

#[test]
fn a_rarity_hidden_later_leaves_the_site() {
    let names = Names::load(Lang::English).unwrap();
    let (roster, account) = (roster(), account());
    let with =
        |hidden: &HiddenRarities| Shared::new(UID, &roster, &account, &names, &Part::ALL, hidden);
    let mut hidden = HiddenRarities::default();
    let before = with(&hidden);
    assert_eq!(before.list("artifacts").len(), 1);
    hidden.turn(before.list("artifacts")[0]["rarity"].as_u64().unwrap());
    let changes = with(&hidden).changes(&before);
    assert_eq!(
        changes,
        [json!(["del", ["artifacts", guid(4).to_string()]])]
    );
}
