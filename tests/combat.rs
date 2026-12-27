//! Replays the cases seen on 7.3, with rebuilt messages.

use aaru_core::combat::{Combat, Element, Move, Source};
use aaru_core::origins::{Origin, hash};
use aaru_core::protocol::*;

const ODETTE: u64 = 134226701;
const DANICA: u64 = 134226699;
const SLIME: u64 = 268445847;
const WORLD: u64 = 2551185409;

fn varint(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push(v as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

fn int(field: u32, value: u64) -> Vec<u8> {
    let mut out = Vec::new();
    varint(&mut out, u64::from(field) << 3);
    varint(&mut out, value);
    out
}

fn float(field: u32, value: f32) -> Vec<u8> {
    let mut out = Vec::new();
    varint(&mut out, u64::from(field) << 3 | 5);
    out.extend(value.to_le_bytes());
    out
}

fn group(field: u32, parts: &[Vec<u8>]) -> Vec<u8> {
    let content = parts.concat();
    let mut out = Vec::new();
    varint(&mut out, u64::from(field) << 3 | 2);
    varint(&mut out, content.len() as u64);
    out.extend(content);
    out
}

fn avatar(entity: u64, id: u64) -> Vec<Vec<u8>> {
    vec![
        int(ENTITY_ID, entity),
        group(ENTITY_AVATAR, &[int(ENTITY_AVATAR_ID, id)]),
    ]
}

fn hit(attacker: u64, target: u64, damage: f32, stamp: u64, extra: &[Vec<u8>]) -> Vec<u8> {
    let mut result = vec![
        int(HIT_ATTACKER, attacker),
        int(HIT_TARGET, target),
        float(HIT_DAMAGE, damage),
        int(HIT_STAMP, stamp),
    ];
    result.extend_from_slice(extra);
    let data = group(COMBAT_ENTRY_DATA, &[group(HIT_RESULT, &result)]);
    group(
        COMBAT_ENTRY,
        &[data, int(COMBAT_ENTRY_KIND, COMBAT_KIND_HIT)],
    )
}

fn combat() -> Combat {
    let mut combat = Combat::default();
    let member = |e, id| group(TEAM_MEMBER, &[group(TEAM_MEMBER_ENTITY, &avatar(e, id))]);
    let team = [member(DANICA, 10000147), member(ODETTE, 10000150)].concat();
    combat.command(0, TEAM, &team);
    let slime = group(
        APPEAR_ENTITY,
        &[
            int(ENTITY_ID, SLIME),
            group(ENTITY_MONSTER, &[int(ENTITY_MONSTER_ID, 20011001)]),
            group(
                ENTITY_PROP,
                &[int(PROP_ID, PROP_HP), float(PROP_VALUE, 30106.85)],
            ),
        ],
    );
    combat.command(0, APPEAR, &slime);
    combat
}

fn odette() -> Source {
    Source::Avatar {
        entity: ODETTE,
        avatar: 10000150,
        team: true,
    }
}

#[test]
fn credits_the_character_and_reads_crit_and_element() {
    let mut combat = combat();
    let crit = [int(HIT_CRIT, 1), int(HIT_ELEMENT, 5)];
    combat.command(1000, COMBAT, &hit(ODETTE, SLIME, 6224.93, 1, &crit));
    let hit = &combat.fights[0].hits[0];
    assert_eq!(hit.source, odette());
    assert!(hit.crit && !hit.indirect);
    assert_eq!(hit.element, Element::Cryo);
}

#[test]
fn counts_once_a_hit_sent_in_a_batch_then_echoed() {
    let mut combat = combat();
    let body = hit(ODETTE, SLIME, 100.0, 1, &[]);
    let item = [
        group(UNION_ITEM_BODY, std::slice::from_ref(&body)),
        int(UNION_ITEM_ID, u64::from(COMBAT)),
    ];
    combat.command(1000, UNION, &group(UNION_ITEM, &item));
    combat.command(1020, COMBAT, &body);
    // Same amount, but a different hit.
    combat.command(1500, COMBAT, &hit(ODETTE, SLIME, 100.0, 2, &[]));
    assert_eq!(combat.fights[0].hits.len(), 2);
    assert_eq!(combat.fights[0].total(), 200.0);
}

#[test]
fn ignores_an_echo_rounded_differently_by_the_server() {
    let mut combat = combat();
    let sent = [float(HIT_SENT_DAMAGE, 220998.69)];
    combat.command(0, COMBAT, &hit(ODETTE, SLIME, 220998.69, 1, &sent));
    combat.command(15, COMBAT, &hit(ODETTE, SLIME, 220998.66, 1, &sent));
    assert_eq!(combat.fights[0].hits.len(), 1);
}

#[test]
fn credits_summons_to_their_owner() {
    let mut combat = combat();
    let summon = group(
        APPEAR_ENTITY,
        &[
            int(ENTITY_ID, 536881449),
            group(ENTITY_GADGET, &[int(ENTITY_GADGET_OWNER, ODETTE)]),
        ],
    );
    combat.command(500, APPEAR, &summon);
    combat.command(1000, COMBAT, &hit(536881449, SLIME, 50.0, 1, &[]));
    let hit = &combat.fights[0].hits[0];
    assert_eq!(hit.source, odette());
    assert!(hit.indirect);
}

#[test]
fn credits_projectiles_created_by_the_game_itself() {
    let mut combat = combat();
    let create = |id, owner| {
        let ids = [int(LOCAL_GADGET_OWNER, owner), int(LOCAL_GADGET_ID, id)];
        ids.concat()
    };
    combat.command(500, LOCAL_GADGET, &create(2687501584, ODETTE));
    // An object created by the first one.
    combat.command(600, LOCAL_GADGET, &create(2687501585, 2687501584));
    combat.command(1000, COMBAT, &hit(2687501585, SLIME, 802237.0, 1, &[]));
    assert_eq!(combat.fights[0].hits[0].source, odette());
}

#[test]
fn claims_hits_received_before_the_team() {
    let mut combat = Combat::default();
    let appear = group(APPEAR_ENTITY, &avatar(ODETTE, 10000150));
    combat.command(0, APPEAR, &appear);
    combat.command(10, COMBAT, &hit(ODETTE, SLIME, 100.0, 1, &[]));
    let member = group(TEAM_MEMBER_ENTITY, &avatar(ODETTE, 10000150));
    combat.command(20, TEAM, &group(TEAM_MEMBER, &[member]));
    combat.command(30, COMBAT, &hit(ODETTE, SLIME, 100.0, 2, &[]));
    let shares = combat.fights[0].shares();
    assert_eq!(shares.len(), 1);
    assert_eq!(shares[0].source, odette());
}

#[test]
fn does_not_guess_who_caused_a_reaction() {
    let mut combat = combat();
    combat.command(1000, COMBAT, &hit(WORLD, SLIME, 5729.0, 1, &[]));
    combat.command(1000, COMBAT, &hit(SLIME, SLIME, 3653.0, 1, &[]));
    let shares = combat.fights[0].shares();
    assert_eq!(shares.len(), 1);
    assert_eq!(shares[0].source, Source::Unattributed);
}

#[test]
fn keeps_self_inflicted_damage_out_of_the_team_total() {
    let mut combat = combat();
    let cast_by = |entity| [group(HIT_ABILITY, &[int(HIT_ABILITY_CASTER, entity)])];
    combat.command(0, COMBAT, &hit(ODETTE, SLIME, 100.0, 1, &cast_by(ODETTE)));
    combat.command(
        1000,
        COMBAT,
        &hit(SLIME, SLIME, 912622.0, 2, &cast_by(SLIME)),
    );
    // A reaction: same attacker, but cast by the world.
    combat.command(2000, COMBAT, &hit(SLIME, SLIME, 3653.0, 3, &cast_by(WORLD)));
    let fight = &combat.fights[0];
    assert_eq!(fight.total(), 3753.0);
    assert_eq!(fight.total_self_inflicted(), 912622.0);
    assert_eq!(fight.self_inflicted[0].source, Source::SelfInflicted);
}

#[test]
fn keeps_damage_taken_apart() {
    let mut combat = combat();
    combat.command(1000, COMBAT, &hit(SLIME, ODETTE, 980.0, 1, &[]));
    assert_eq!(combat.fights[0].total(), 0.0);
    assert_eq!(combat.fights[0].total_taken(), 980.0);
    assert_eq!(combat.fights[0].taken[0].source, Source::Monster(20011001));
}

#[test]
fn updates_enemy_hp() {
    let mut combat = combat();
    combat.command(1000, COMBAT, &hit(ODETTE, SLIME, 100.0, 1, &[]));
    let prop = [int(PROP_ID, PROP_HP), float(PROP_VALUE, 30006.85)];
    let update = [group(PROPS_PROP, &prop), int(PROPS_ENTITY, SLIME)].concat();
    combat.command(1010, PROPS, &update);
    assert_eq!(combat.fights[0].enemies[&SLIME].hp, Some(30006.85));
}

#[test]
fn splits_fights_after_a_pause() {
    let mut combat = combat();
    combat.command(0, COMBAT, &hit(ODETTE, SLIME, 100.0, 1, &[]));
    combat.command(4000, COMBAT, &hit(ODETTE, SLIME, 300.0, 2, &[]));
    combat.command(60_000, COMBAT, &hit(ODETTE, SLIME, 100.0, 3, &[]));
    assert_eq!(combat.fights.len(), 2);
    assert_eq!(combat.fights[0].dps(), 100.0);
    assert_eq!(
        combat.fights[0].timeline(1000),
        [100.0, 0.0, 0.0, 0.0, 300.0]
    );
}

fn ability(name: &str, number: u64) -> [Vec<u8>; 2] {
    let name = group(ABILITY_NAME, &[int(ABILITY_NAME_HASH, hash(name))]);
    [name, int(ABILITY_NUMBER, number)]
}

fn cast(caster: u64, number: u64) -> [Vec<u8>; 1] {
    let ids = [
        int(HIT_ABILITY_CASTER, caster),
        int(HIT_ABILITY_NUMBER, number),
    ];
    [group(HIT_ABILITY, &ids)]
}

#[test]
fn tells_skill_from_burst_on_direct_hits() {
    let mut combat = combat();
    // Declared when the character appears…
    let known = ability("Avatar_Odette_ElementalArt", 263);
    let state = group(ENTITY_ABILITIES_STATE, &[group(ENTITY_ABILITY, &known)]);
    let mut appearing = avatar(ODETTE, 10000150);
    appearing.push(group(ENTITY_ABILITIES, &[state]));
    combat.command(0, APPEAR, &group(APPEAR_ENTITY, &appearing));
    // … or during play.
    let added = ability("Avatar_Odette_ElementalBurst", 264);
    let entry = [
        int(ABILITIES_ENTRY_ENTITY, ODETTE),
        group(
            ABILITIES_ENTRY_DATA,
            &[group(ABILITIES_ENTRY_ADDED, &added)],
        ),
    ];
    combat.command(0, ABILITIES, &group(ABILITIES_ENTRY, &entry));

    for (i, number) in [263, 264, 264, 999].into_iter().enumerate() {
        let body = hit(ODETTE, SLIME, 100.0, i as u64, &cast(ODETTE, number));
        combat.command(1000, COMBAT, &body);
    }
    assert_eq!(
        combat.fights[0].shares()[0].origins,
        [
            (Origin::Burst, 200.0),
            (Origin::Skill, 100.0),
            (Origin::Other, 100.0)
        ]
    );
}

#[test]
fn summons_keep_the_origin_of_what_created_them() {
    let mut combat = combat();
    let create = |id, owner, ability: &str| {
        let made_by = group(
            LOCAL_GADGET_ABILITY,
            &[int(ABILITY_NAME_HASH, hash(ability))],
        );
        let ids = [int(LOCAL_GADGET_OWNER, owner), int(LOCAL_GADGET_ID, id)];
        [ids.concat(), made_by].concat()
    };
    let summon = create(2687501584, ODETTE, "Avatar_Odette_ElementalArt");
    combat.command(0, LOCAL_GADGET, &summon);
    let bullet = create(2687501585, 2687501584, "unknown effect");
    combat.command(0, LOCAL_GADGET, &bullet);
    let body = hit(2687501585, SLIME, 100.0, 1, &cast(2687501585, 1));
    combat.command(1000, COMBAT, &body);
    assert_eq!(combat.fights[0].hits[0].origin, Origin::Skill);
}

#[test]
fn a_past_enemy_is_not_replaced_by_the_next_one_with_the_same_id() {
    let mut combat = combat();
    let hp = |value| {
        let prop = group(
            PROPS_PROP,
            &[int(PROP_ID, PROP_HP), float(PROP_VALUE, value)],
        );
        [prop, int(PROPS_ENTITY, SLIME)].concat()
    };
    let appear = |monster| {
        let kind = group(ENTITY_MONSTER, &[int(ENTITY_MONSTER_ID, monster)]);
        group(APPEAR_ENTITY, &[int(ENTITY_ID, SLIME), kind])
    };
    combat.command(1000, COMBAT, &hit(ODETTE, SLIME, 100.0, 1, &[]));
    combat.command(1100, PROPS, &hp(50.0));
    assert_eq!(combat.fights[0].enemies[&SLIME].hp, Some(50.0));

    // Another enemy, right away.
    combat.command(2000, APPEAR, &appear(25135207));
    combat.command(2000, PROPS, &hp(9000.0));
    assert_eq!(combat.fights[0].enemies[&SLIME].hp, Some(50.0));
    // The same one, long after the fight.
    combat.command(60_000, APPEAR, &appear(20011001));
    combat.command(60_000, PROPS, &hp(9000.0));
    assert_eq!(combat.fights[0].enemies[&SLIME].hp, Some(50.0));
}

#[test]
fn a_restarted_fight_is_a_new_one() {
    let mut combat = combat();
    combat.command(1000, COMBAT, &hit(ODETTE, SLIME, 100.0, 1, &[]));
    let hp = |value| {
        let prop = [int(PROP_ID, PROP_HP), float(PROP_VALUE, value)];
        [group(PROPS_PROP, &prop), int(PROPS_ENTITY, SLIME)].concat()
    };
    combat.command(1100, PROPS, &hp(50.0));
    // The room reloads, and the enemy returns with the same ID.
    combat.command(2000, SCENE, &int(SCENE_ID, 3));
    assert_eq!(
        combat.fights.len(),
        1,
        "the finished fight stays on display"
    );
    combat.command(7000, PROPS, &hp(9000.0));
    assert_eq!(combat.fights[0].enemies[&SLIME].hp, Some(50.0));

    combat.command(9000, COMBAT, &hit(ODETTE, SLIME, 300.0, 2, &[]));
    combat.command(9500, COMBAT, &hit(ODETTE, SLIME, 300.0, 3, &[]));
    assert_eq!(combat.fights.len(), 2);
    assert_eq!(combat.fights[0].total(), 100.0);
    assert_eq!(combat.fights[1].total(), 600.0);
}

#[test]
fn knows_who_is_on_the_field() {
    let mut combat = combat();
    let appear = |entity, id| group(APPEAR_ENTITY, &avatar(entity, id));
    combat.command(0, APPEAR, &appear(ODETTE, 10000150));
    assert_eq!(combat.on_field, Some(10000150));
    combat.command(0, APPEAR, &appear(DANICA, 10000147));
    assert_eq!(combat.on_field, Some(10000147));
    // Another player's character, in co-op.
    combat.command(0, APPEAR, &appear(7, 10000058));
    assert_eq!(combat.on_field, Some(10000147));
    assert_eq!(combat.team_avatars(), [10000147, 10000150]);
}

#[test]
fn recent_dps_only_counts_the_last_seconds() {
    let mut combat = combat();
    combat.command(1000, COMBAT, &hit(ODETTE, SLIME, 900.0, 1, &[]));
    combat.command(9000, COMBAT, &hit(ODETTE, SLIME, 500.0, 2, &[]));
    assert_eq!(combat.fights[0].recent_dps(10_000, 5000), 100.0);
    assert_eq!(combat.fights[0].recent_dps(20_000, 5000), 0.0);
}

#[test]
fn keeps_what_was_cast_around_a_fight() {
    let mut combat = combat();
    // Odette's skill: its number comes from the game data.
    let depot = aaru_core::gear::depot(15001).unwrap();
    let skill = int(CAST_SKILL, u64::from(depot.skills[1]));
    combat.command(1_000, CAST, &skill);
    combat.command(20_000, CAST, &skill);
    combat.command(21_000, COMBAT, &hit(ODETTE, SLIME, 100.0, 1, &[]));
    combat.command(22_000, CAST, &skill);
    combat.command(22_000, CAST, &int(CAST_SKILL, 1));
    // Skirk's burst costs energy, the one of her stance does not.
    assert!(aaru_core::gear::is_main_burst(11145));
    assert!(!aaru_core::gear::is_main_burst(11147));
    let fight = &combat.fights[0];
    let casts: Vec<_> = fight
        .casts
        .iter()
        .map(|c| (c.at, c.avatar, c.kind))
        .collect();
    let expected = |at| (at, 10000150, Move::Skill);
    assert_eq!(casts, [expected(20_000), expected(22_000)]);
    assert_eq!(fight.team, [10000147, 10000150]);
}

#[test]
fn follows_attacks_and_moves() {
    let mut combat = combat();
    let motion = |entity, x, state| {
        let position = group(MOTION_POSITION, &[float(1, x), float(3, 1.0)]);
        let info = group(MOTION_INFO, &[position, int(MOTION_STATE, state)]);
        let data = group(COMBAT_ENTRY_DATA, &[int(MOTION_ENTITY, entity), info]);
        group(
            COMBAT_ENTRY,
            &[data, int(COMBAT_ENTRY_KIND, COMBAT_KIND_MOTION)],
        )
    };
    let attack = |stamp, damage, event: &str| {
        let event = [int(HIT_EVENT, hash(event))];
        hit(ODETTE, SLIME, damage, stamp, &event)
    };
    combat.command(500, COMBAT, &motion(SLIME, 1.0, 2));
    combat.command(600, COMBAT, &motion(ODETTE, 3.0, 5));
    combat.command(1_000, COMBAT, &attack(1, 100.0, "ATK01"));
    // Untouchable enemy: no damage, but the attack was made.
    combat.command(1_400, COMBAT, &attack(2, 0.0, "ATK02"));
    combat.command(2_000, COMBAT, &motion(ODETTE, 21.0, MOTION_DASH));
    combat.command(2_100, COMBAT, &motion(ODETTE, 21.0, MOTION_DASH));
    // An enemy jumping is not an action.
    combat.command(2_200, COMBAT, &motion(SLIME, 1.0, MOTION_JUMP));
    combat.command(4_500, COMBAT, &motion(ODETTE, 2.0, 6));
    combat.command(5_000, COMBAT, &attack(3, 100.0, "ExtraAttack"));
    let fight = &combat.fights[0];
    let moves: Vec<_> = fight.casts.iter().map(|c| c.kind).collect();
    let expected = [Move::Normal(1), Move::Normal(2), Move::Dash, Move::Charged];
    assert_eq!(moves, expected);
    assert_eq!(fight.hits.len(), 2);
    assert_eq!(fight.away(), Some(2_500));
}
