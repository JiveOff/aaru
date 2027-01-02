//! Replays the cases seen on 7.3, with rebuilt messages.

#![expect(clippy::unwrap_used, reason = "only a test")]

use aaru_core::account::roster::Roster;
use aaru_core::combat::buffs::{self, Only, Stat, Stats};
use aaru_core::combat::endgame::Endgame;
use aaru_core::combat::history::Summary;
use aaru_core::combat::origins::{Origin, hash};
use aaru_core::combat::reactions::Reaction;
use aaru_core::combat::{Applied, Combat, Count, Element, Fight, Gait, Gauge, Move, Source};
use aaru_core::export::fight_file;
use aaru_core::export::gcsim;
use aaru_core::lang::Lang;
use aaru_core::names::Names;
use aaru_core::protocol::tree::Message;
use aaru_core::protocol::{self, PROP_HP, PROP_MAX_HP, PROP_RESISTS, Protocol};
use chrono::{Local, TimeZone};

const ODETTE: u64 = 134226701;
const DANICA: u64 = 134226699;
const SLIME: u64 = 268445847;
const OTHER: u64 = 268445848;
const WORLD: u64 = 2551185409;

/// The fight in the open format, which must hold together.
fn exported(fight: &Fight, names: &Names, build: bool) -> anyhow::Result<Option<String>> {
    let text = fight_file::export(fight, names, build)?;
    if let Some(text) = &text {
        let report = fight_engine::check(&fight_engine::read(text)?);
        let found: Vec<_> = report.findings().map(ToString::to_string).collect();
        assert!(found.is_empty(), "{found:#?}");
    }
    Ok(text)
}

fn p() -> &'static Protocol {
    protocol::current()
}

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
        int(p().entity.id, entity),
        group(p().entity.avatar, &[int(p().entity.avatar_id, id)]),
    ]
}

fn hit(attacker: u64, target: u64, damage: f32, stamp: u64, extra: &[Vec<u8>]) -> Vec<u8> {
    let mut result = vec![
        int(p().hit.attacker, attacker),
        int(p().hit.target, target),
        float(p().hit.damage, damage),
        int(p().hit.stamp, stamp),
    ];
    result.extend_from_slice(extra);
    let data = group(p().combat.data, &[group(p().hit.result, &result)]);
    group(
        p().combat.entry,
        &[data, int(p().combat.kind, p().combat.hit)],
    )
}

fn combat() -> Combat {
    let mut combat = Combat::default();
    let member = |e, id| group(p().team.member, &[group(p().team.entity, &avatar(e, id))]);
    let team = [member(DANICA, 10000147), member(ODETTE, 10000150)].concat();
    combat.command(0, p().team.command, &team);
    let slime = group(
        p().appear.entity,
        &[
            int(p().entity.id, SLIME),
            group(p().entity.monster, &[int(p().entity.monster_id, 20011001)]),
            group(
                p().entity.prop,
                &[int(p().prop.id, PROP_HP), float(p().prop.value, 30106.85)],
            ),
        ],
    );
    combat.command(0, p().appear.command, &slime);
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
    let crit = [int(p().hit.crit, 1), int(p().hit.element, 5)];
    combat.command(
        1000,
        p().combat.command,
        &hit(ODETTE, SLIME, 6224.93, 1, &crit),
    );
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
        group(p().union.body, std::slice::from_ref(&body)),
        int(p().union.id, u64::from(p().combat.command)),
    ];
    combat.command(1000, p().union.command, &group(p().union.item, &item));
    combat.command(1020, p().combat.command, &body);
    // Same amount, but a different hit.
    combat.command(1500, p().combat.command, &hit(ODETTE, SLIME, 100.0, 2, &[]));
    assert_eq!(combat.fights[0].hits.len(), 2);
    assert_eq!(combat.fights[0].total(), 200.0);
}

#[test]
fn ignores_an_echo_rounded_differently_by_the_server() {
    let mut combat = combat();
    let sent = [float(p().hit.sent_damage, 220998.69)];
    combat.command(
        0,
        p().combat.command,
        &hit(ODETTE, SLIME, 220998.69, 1, &sent),
    );
    combat.command(
        15,
        p().combat.command,
        &hit(ODETTE, SLIME, 220998.66, 1, &sent),
    );
    assert_eq!(combat.fights[0].hits.len(), 1);
}

#[test]
fn keeps_the_damage_recomputed_by_the_server() {
    let mut combat = combat();
    let sent = [float(p().hit.sent_damage, 50834.5)];
    for (at, damage) in [(0, 50834.5), (40, 44247.0), (60, 44247.0)] {
        let hit = hit(DANICA, SLIME, damage, 1, &sent);
        combat.command(at, p().combat.command, &hit);
    }
    let hits = &combat.fights[0].hits;
    assert_eq!(hits.len(), 1);
    assert_eq!((hits[0].at, hits[0].damage), (0, 44247.0));
}

#[test]
fn credits_summons_to_their_owner() {
    let mut combat = combat();
    let summon = group(
        p().appear.entity,
        &[
            int(p().entity.id, 536881449),
            group(p().entity.gadget, &[int(p().entity.gadget_owner, ODETTE)]),
        ],
    );
    combat.command(500, p().appear.command, &summon);
    combat.command(
        1000,
        p().combat.command,
        &hit(536881449, SLIME, 50.0, 1, &[]),
    );
    let hit = &combat.fights[0].hits[0];
    assert_eq!(hit.source, odette());
    assert!(hit.indirect);
}

#[test]
fn credits_projectiles_created_by_the_game_itself() {
    let mut combat = combat();
    let create = |id, owner| {
        let ids = [
            int(p().local_gadget.owner, owner),
            int(p().local_gadget.id, id),
        ];
        ids.concat()
    };
    combat.command(500, p().local_gadget.command, &create(2687501584, ODETTE));
    combat.command(
        600,
        p().local_gadget.command,
        &create(2687501585, 2687501584),
    );
    combat.command(
        1000,
        p().combat.command,
        &hit(2687501585, SLIME, 802237.0, 1, &[]),
    );
    assert_eq!(combat.fights[0].hits[0].source, odette());
}

#[test]
fn claims_hits_received_before_the_team() {
    let mut combat = Combat::default();
    let appear = group(p().appear.entity, &avatar(ODETTE, 10000150));
    combat.command(0, p().appear.command, &appear);
    combat.command(10, p().combat.command, &hit(ODETTE, SLIME, 100.0, 1, &[]));
    let shield = changes("Avatar_Noel_Skill_S", &[]);
    let shield = buff(WORLD, 1, ODETTE, 3, 6, &shield);
    combat.command(10, p().reaction.command, &shield);
    let member = group(p().team.entity, &avatar(ODETTE, 10000150));
    combat.command(20, p().team.command, &group(p().team.member, &[member]));
    combat.command(30, p().combat.command, &hit(ODETTE, SLIME, 100.0, 2, &[]));
    let shares = combat.fights[0].shares();
    assert_eq!(shares.len(), 1);
    assert_eq!(shares[0].source, odette());
    combat.command(500, p().reaction.command, &buff_end(WORLD, 1));
    let shield = combat.fights[0].shields[0];
    assert_eq!((shield.source, shield.end), (odette(), Some(500)));
}

#[test]
fn does_not_guess_who_caused_a_reaction() {
    let mut combat = combat();
    combat.command(1000, p().combat.command, &hit(WORLD, SLIME, 5729.0, 1, &[]));
    combat.command(1000, p().combat.command, &hit(SLIME, SLIME, 3653.0, 1, &[]));
    let shares = combat.fights[0].shares();
    assert_eq!(shares.len(), 1);
    assert_eq!(shares[0].source, Source::Unattributed);
}

fn reaction(trigger: u64, target: u64, id: u64, before: u64, after: u64) -> Vec<u8> {
    let data = [
        int(p().reaction.trigger, trigger),
        int(p().reaction.id, id),
        int(p().reaction.before, before),
        int(p().reaction.after, after),
    ];
    let entry = [
        int(p().reaction.kind, p().reaction.triggered),
        int(p().reaction.target, target),
        group(p().reaction.data, &data),
    ];
    group(p().reaction.entry, &entry)
}

#[test]
fn counts_the_reactions_of_each_character() {
    let mut combat = combat();
    let command = p().reaction.command;
    combat.command(0, command, &reaction(ODETTE, SLIME, 43, 4, 5));
    combat.command(1000, p().combat.command, &hit(ODETTE, SLIME, 100.0, 1, &[]));
    let batch = [
        reaction(ODETTE, SLIME, 8, 2, 5),
        reaction(ODETTE, SLIME, 43, 4, 5),
        reaction(DANICA, SLIME, 43, 5, 4),
        // Electro applied, without a reaction.
        reaction(DANICA, SLIME, 14, 0, 4),
        // A character frozen by an enemy.
        reaction(SLIME, ODETTE, 8, 2, 5),
        reaction(ODETTE, SLIME, 43, 4, 5),
        // The enemy's own electro, on ice.
        reaction(SLIME, SLIME, 16, 4, 6),
    ];
    combat.command(1100, command, &batch.concat());
    let danica = Source::Avatar {
        entity: DANICA,
        avatar: 10000147,
        team: true,
    };
    assert_eq!(
        combat.fights[0].reaction_counts(),
        [
            (danica, vec![(Reaction::StellarConduct, 1)]),
            (
                odette(),
                vec![(Reaction::StellarConduct, 2), (Reaction::Frozen, 1)]
            ),
            (Source::Unattributed, vec![(Reaction::Superconduct, 1)]),
        ]
    );
    let applied = Applied {
        at: 1100,
        source: danica,
        target: SLIME,
        element: Element::Electro,
    };
    assert_eq!(combat.fights[0].applications, [applied]);
}

fn owned(owner: u64, target: u64, id: u64) -> Vec<u8> {
    let data = [
        int(p().reaction.owner, owner),
        int(p().reaction.owned_id, id),
    ];
    let entry = [
        int(p().reaction.kind, p().reaction.owned),
        int(p().reaction.target, target),
        group(p().reaction.data, &data),
    ];
    group(p().reaction.entry, &entry)
}

/// As recorded: the owner may change in the same millisecond as a tick, and then the
/// order of the packets decides.
#[test]
fn credits_the_ticks_of_a_reaction_to_its_last_owner() {
    let mut combat = combat();
    let reaction = p().reaction.command;
    let tick = |damage, stamp, element| {
        let world = group(p().hit.ability, &[int(p().hit.ability_caster, WORLD)]);
        let extra = [int(p().hit.element, element), world];
        hit(SLIME, SLIME, damage, stamp, &extra)
    };
    combat.command(1000, p().combat.command, &tick(1.0, 1, 4));
    combat.command(2000, reaction, &owned(ODETTE, SLIME, 12));
    combat.command(2000, p().combat.command, &tick(10.0, 2, 4));
    combat.command(3000, p().combat.command, &tick(10.0, 3, 4));
    combat.command(3000, reaction, &owned(DANICA, SLIME, 12));
    combat.command(3500, reaction, &owned(ODETTE, SLIME, 43));
    combat.command(3500, reaction, &owned(ODETTE, OTHER, 12));
    combat.command(4000, p().combat.command, &tick(100.0, 4, 4));
    combat.command(4000, p().combat.command, &tick(1000.0, 5, 5));
    // Burning has its own owner, even when the enemy then names itself.
    combat.command(4500, reaction, &owned(ODETTE, SLIME, 3));
    combat.command(4600, reaction, &owned(SLIME, SLIME, 3));
    combat.command(5000, p().combat.command, &tick(10.0, 6, 1));
    combat.command(5000, p().combat.command, &tick(100.0, 7, 4));
    let sources: Vec<_> = combat.fights[0].hits.iter().map(|h| h.source).collect();
    let danica = Source::Avatar {
        entity: DANICA,
        avatar: 10000147,
        team: true,
    };
    let nobody = Source::Unattributed;
    let expected = [nobody, odette(), odette(), danica, nobody, odette(), danica];
    assert_eq!(sources, expected);
}

/// A Stellar Swirl as in a shared fight: the hit that triggers it, then its damage without an
/// effect, then the seed that it leaves.
#[test]
fn tells_which_hits_are_the_damage_of_a_reaction() {
    let mut combat = combat();
    let anemo = |stamp| {
        let element = int(p().hit.element, 7);
        hit(ODETTE, SLIME, 100.0, stamp, &[element])
    };
    let swirl = reaction(ODETTE, SLIME, 90, 5, 7);
    combat.command(950, p().combat.command, &anemo(1));
    combat.command(950, p().reaction.command, &swirl);
    combat.command(1050, p().combat.command, &anemo(2));
    combat.command(1300, p().combat.command, &anemo(3));
    let mut fight = combat.fights[0].clone();
    let behind = |fight: &Fight| -> Vec<_> {
        let hits = fight.hits.iter();
        hits.map(|h| fight.reaction_behind(h)).collect()
    };
    let swirled = Some(Reaction::StellarSwirl);
    // Nothing else tells the first one from the damage of the reaction here.
    fight.hits[0].ability = Some(hash("Avatar_Faruzan_Elemental_Art"));
    assert_eq!(behind(&fight), [None, swirled, None]);
    fight.hits[2].ability = Some(hash("ElementAbility_StarSwirl_Ice"));
    assert_eq!(behind(&fight), [None, swirled, swirled]);
    let shares = fight.shares_of(fight.tally(Count::default()));
    assert_eq!(shares[0].origins, [(Origin::Other, 100.0)]);
    assert_eq!(shares[0].reactions, [(Reaction::StellarSwirl, 200.0)]);
    let triggered = fight.hits.iter().map(|h| fight.triggered_by(h).len());
    assert_eq!(triggered.collect::<Vec<_>>(), [1, 0, 0]);
    // A reaction can hurt after its own count: the cores of another fight, or one tick more.
    fight.hits[2].ability = Some(hash("ElementAbility_OverGrow_Mushroom_Electric"));
    assert_eq!(behind(&fight)[2], Some(Reaction::Hyperbloom));
    fight.hits[2].ability = Some(hash("ElementAbility_MoonCrystallize_Water_Totem"));
    assert_eq!(behind(&fight)[2], Some(Reaction::LunarCrystallize));
    let mut burning = fight.hits[2].clone();
    (burning.at, burning.ability, burning.element) = (9000, None, Element::Pyro);
    assert_eq!(fight.reaction_behind(&burning), None);
    burning.attacker = burning.target;
    assert_eq!(fight.reaction_behind(&burning), Some(Reaction::Burning));
    // Nobody owns the damage of Shatter: only the enemy tells.
    let mut shatter = fight.hits[1].clone();
    (shatter.source, shatter.element) = (Source::Unattributed, Element::Physical);
    fight.reactions[0].reaction = Reaction::Shatter;
    assert_eq!(fight.reaction_behind(&shatter), Some(Reaction::Shatter));
    shatter.target += 1;
    assert_eq!(fight.reaction_behind(&shatter), None);
    // Burgeon keeps the name of the attack that made the core burst.
    let mut burgeon = fight.hits[1].clone();
    burgeon.ability = Some(hash("Avatar_Xiangling_FireCircle"));
    fight.reactions[0].reaction = Reaction::Burgeon;
    assert_eq!(fight.reaction_behind(&burgeon), None);
    burgeon.element = Element::Dendro;
    assert_eq!(fight.reaction_behind(&burgeon), Some(Reaction::Burgeon));
    fight.reactions[0].reaction = Reaction::StellarSwirl;
    // Two hits at once: only one of them triggered it.
    let same = fight.hits[0].clone();
    fight.hits.insert(
        1,
        aaru_core::combat::Hit {
            damage: 50.0,
            ..same
        },
    );
    let triggered = fight.hits.iter().map(|h| fight.triggered_by(h).len());
    assert_eq!(triggered.collect::<Vec<_>>(), [1, 0, 0, 0]);
}

/// The same name covers both of Lauma's: only the place tells. Nefer's shadows have no name.
#[test]
fn tells_which_hits_count_as_a_reaction() {
    let mut combat = combat();
    let added = ability("Avatar_Lauma_ElementalArt_Hold", 7);
    let entry = [
        int(p().abilities.entity, ODETTE),
        group(p().abilities.data, &[group(p().abilities.added, &added)]),
    ];
    let named = group(p().abilities.entry, &entry);
    combat.command(0, p().abilities.command, &named);
    let shadow = 2_687_501_584;
    let object = [
        int(p().local_gadget.owner, ODETTE),
        int(p().local_gadget.id, shadow),
        int(p().local_gadget.kind, 41122004),
    ];
    combat.command(0, p().local_gadget.command, &object.concat());
    let mut strike = |caster, place, stamp| {
        let from = [
            int(p().hit.ability_caster, caster),
            int(p().hit.ability_number, 7),
            int(p().hit.ability_place, place),
        ];
        let from = [group(p().hit.ability, &from)];
        let hit = hit(caster, SLIME, 100.0, stamp, &from);
        combat.command(1000 + stamp as i64, p().combat.command, &hit);
    };
    strike(ODETTE, 66075, 1);
    strike(ODETTE, 262683, 2);
    strike(shadow, 32779, 3);
    strike(shadow, 66075, 4);
    let fight = &combat.fights[0];
    let counts_as: Vec<_> = fight.hits.iter().map(|h| fight.counts_as(h)).collect();
    let bloom = Some(Reaction::LunarBloom);
    assert_eq!(counts_as, [None, bloom, bloom, None]);
}

/// As seen on 7.3: the enemy hurts itself, and only the number of the world's effect tells
/// a Swirl from a tick of the same element.
#[test]
fn credits_a_swirl_to_who_made_it() {
    let mut combat = combat();
    let reaction = p().reaction.command;
    let by_world = |attacker, number, stamp, element| {
        let ability = [
            int(p().hit.ability_caster, WORLD),
            int(p().hit.ability_number, number),
        ];
        let extra = [
            int(p().hit.element, element),
            group(p().hit.ability, &ability),
        ];
        hit(attacker, SLIME, 6966.0, stamp, &extra)
    };
    let [hydro, electro] = [2, 4];
    combat.command(1000, reaction, &owned(ODETTE, SLIME, 18));
    combat.command(1050, p().combat.command, &by_world(SLIME, 28, 1, hydro));
    combat.command(1100, reaction, &owned(DANICA, SLIME, 12));
    combat.command(1200, p().combat.command, &by_world(SLIME, 27, 2, electro));
    combat.command(1300, p().combat.command, &by_world(SLIME, 18, 3, electro));
    // Another form, from someone else's log: the world as the attacker. The enemies around
    // are hurt by the character.
    combat.command(1400, p().combat.command, &by_world(WORLD, 27, 4, electro));
    combat.command(1500, p().combat.command, &by_world(DANICA, 27, 5, electro));
    let owners = combat.fights[0].hits.iter().map(|h| h.owner);
    assert_eq!(
        owners.collect::<Vec<_>>(),
        [ODETTE, ODETTE, DANICA, ODETTE, DANICA]
    );
    assert!(combat.fights[0].hits.iter().all(|h| !h.indirect));
}

#[test]
fn keeps_self_inflicted_damage_out_of_the_team_total() {
    let mut combat = combat();
    let cast_by = |entity| {
        [group(
            p().hit.ability,
            &[int(p().hit.ability_caster, entity)],
        )]
    };
    combat.command(
        0,
        p().combat.command,
        &hit(ODETTE, SLIME, 100.0, 1, &cast_by(ODETTE)),
    );
    combat.command(
        1000,
        p().combat.command,
        &hit(SLIME, SLIME, 912622.0, 2, &cast_by(SLIME)),
    );
    // A reaction: same attacker, but cast by the world.
    combat.command(
        2000,
        p().combat.command,
        &hit(SLIME, SLIME, 3653.0, 3, &cast_by(WORLD)),
    );
    let fight = &combat.fights[0];
    assert_eq!(fight.total(), 3753.0);
    assert_eq!(fight.total_self_inflicted(), 912622.0);
    assert_eq!(fight.self_inflicted[0].source, Source::SelfInflicted);
}

#[test]
fn keeps_what_a_shield_absorbs_apart() {
    let mut combat = combat();
    let command = p().combat.command;
    combat.command(0, command, &hit(ODETTE, SLIME, 100.0, 1, &[]));
    // As seen on 7.3: no HP lost, and the same hit sent back by the server.
    let on_shield = |stamp, amount| {
        let extra = [
            float(p().hit.sent_damage, 868.0),
            float(p().hit.absorbed, amount),
            int(p().hit.crit, 1),
        ];
        hit(ODETTE, SLIME, 0.0, stamp, &extra)
    };
    combat.command(8_000, command, &on_shield(2, 868.0));
    combat.command(8_020, command, &on_shield(2, 868.0));
    // The server has the last word.
    combat.command(9_000, command, &on_shield(3, 868.0));
    combat.command(9_020, command, &on_shield(3, 800.0));
    // Neither HP nor shield.
    let nothing = [float(p().hit.sent_damage, 50.0)];
    combat.command(9_500, command, &hit(ODETTE, SLIME, 0.0, 4, &nothing));
    // 16 s after the last HP lost: still the same fight.
    combat.command(16_000, command, &hit(ODETTE, SLIME, 300.0, 5, &[]));

    assert_eq!(combat.fights.len(), 1);
    let fight = &combat.fights[0];
    assert_eq!((fight.hits.len(), fight.total()), (2, 400.0));
    assert_eq!(fight.dps(), 25.0);
    assert_eq!((fight.absorbed.len(), fight.total_absorbed()), (2, 1668.0));
    // On demand, they count.
    let tally = fight.tally(Count {
        shields: true,
        timer: false,
    });
    assert_eq!((tally.total(), tally.dps()), (2068.0, 129.25));
    assert_eq!(tally.best().unwrap().damage, 868.0);
    assert_eq!(tally.timeline(8000), [100.0, 1668.0, 300.0]);
    assert_eq!(tally.shares()[0].hits, 4);
    let shares = fight.absorbed_shares();
    assert_eq!((shares[0].source, shares[0].crits), (odette(), 2));

    let names = Names::load(Lang::English).unwrap();
    let text = exported(fight, &names, false).unwrap().unwrap();
    let file: serde_json::Value = serde_json::from_str(&text).unwrap();
    let events = file["events"].as_array().unwrap();
    let of = |kind: &str| -> Vec<_> {
        let events = events.iter().filter(|e| e["type"] == kind);
        events.map(|e| e["damage"].as_f64().unwrap()).collect()
    };
    assert_eq!(of("hit"), [100.0, 300.0]);
    assert_eq!(of("absorbed"), [868.0, 800.0]);
}

#[test]
fn forgets_the_damage_of_hits_that_took_no_hp() {
    let mut combat = combat();
    let command = p().combat.command;
    let answered = |combat: &mut Combat, at, stamp, server: f32, absorbed: f32| {
        let sent = float(p().hit.sent_damage, 500.0);
        let amount = float(p().hit.absorbed, absorbed);
        combat.command(
            at,
            command,
            &hit(ODETTE, SLIME, 500.0, stamp, std::slice::from_ref(&sent)),
        );
        combat.command(
            at + 40,
            command,
            &hit(ODETTE, SLIME, server, stamp, &[sent, amount]),
        );
    };
    answered(&mut combat, 1000, 1, 500.0, 0.0);
    // The HP are locked: as seen on an Abyss Lector, the answer has no damage.
    answered(&mut combat, 2000, 2, 0.0, 0.0);
    answered(&mut combat, 3000, 3, 0.0, 300.0);
    // No answer yet: the amount of the player's game stays.
    combat.command(4000, command, &hit(ODETTE, SLIME, 70.0, 4, &[]));
    let fight = &combat.fights[0];
    assert_eq!((fight.hits.len(), fight.total()), (2, 570.0));
    assert_eq!((fight.absorbed.len(), fight.total_absorbed()), (1, 300.0));
}

#[test]
fn keeps_hits_on_locked_hp_with_the_shields() {
    let mut combat = combat();
    let command = p().combat.command;
    let hp = |combat: &mut Combat, at, value: f32| {
        let prop = [int(p().prop.id, PROP_HP), float(p().prop.value, value)];
        let update = [group(p().props.prop, &prop), int(p().props.entity, SLIME)].concat();
        combat.command(at, p().props.command, &update);
    };
    let twice = |combat: &mut Combat, at, stamp| {
        for at in [at, at + 40] {
            combat.command(at, command, &hit(ODETTE, SLIME, 500.0, stamp, &[]));
        }
    };
    twice(&mut combat, 1000, 1);
    hp(&mut combat, 1041, 900.0);
    hp(&mut combat, 2026, 400.0);
    twice(&mut combat, 2000, 2);
    // Two hits at once, one of which took HP.
    twice(&mut combat, 3000, 3);
    twice(&mut combat, 3000, 4);
    hp(&mut combat, 3040, 300.0);
    // The copy of a hit that the enemy died from can come last.
    hp(&mut combat, 4000, 0.0);
    twice(&mut combat, 4000, 5);
    twice(&mut combat, 4100, 6);
    combat.command(6000, command, &hit(ODETTE, SLIME, 70.0, 7, &[]));
    let fight = &combat.fights[0];
    assert_eq!((fight.hits.len(), fight.total()), (6, 2570.0));
    assert_eq!((fight.absorbed.len(), fight.total_absorbed()), (1, 500.0));
}

#[test]
fn does_not_count_then_forget_the_hits_on_an_untouchable_enemy() {
    let mut combat = combat();
    let command = p().combat.command;
    let mut send = |at, stamp, amount: f32| {
        let sent = float(p().hit.sent_damage, 500.0);
        combat.command(at, command, &hit(ODETTE, SLIME, amount, stamp, &[sent]));
        let fight = combat.fights.back().unwrap();
        fight.hits.iter().map(|hit| hit.at).collect::<Vec<_>>()
    };
    // Only the first one can be counted by mistake.
    assert_eq!(send(1000, 1, 500.0), [1000]);
    assert!(send(1040, 1, 0.0).is_empty());
    assert!(send(1500, 2, 500.0).is_empty());
    assert!(send(1540, 2, 0.0).is_empty());
    // It can be hurt again: the hits keep their time and their order.
    assert!(send(2000, 3, 500.0).is_empty());
    assert!(send(2010, 4, 500.0).is_empty());
    assert_eq!(send(2050, 4, 500.0), [2010]);
    assert_eq!(send(2055, 3, 500.0), [2000, 2010]);
    assert_eq!(send(2100, 5, 500.0), [2000, 2010, 2100]);
    // Without an answer.
    assert_eq!(send(2140, 5, 0.0), [2000, 2010]);
    assert_eq!(send(2200, 6, 500.0), [2000, 2010]);
    assert_eq!(send(3300, 7, 500.0), [2000, 2010, 2200]);
}

#[test]
fn keeps_damage_taken_apart() {
    let mut combat = combat();
    combat.command(1000, p().combat.command, &hit(SLIME, ODETTE, 980.0, 1, &[]));
    assert_eq!(combat.fights[0].total(), 0.0);
    assert_eq!(combat.fights[0].total_taken(), 980.0);
    assert_eq!(combat.fights[0].taken[0].source, Source::Monster(20011001));
}

#[test]
fn updates_enemy_hp() {
    let mut combat = combat();
    combat.command(1000, p().combat.command, &hit(ODETTE, SLIME, 100.0, 1, &[]));
    let prop = [int(p().prop.id, PROP_HP), float(p().prop.value, 30006.85)];
    let update = [group(p().props.prop, &prop), int(p().props.entity, SLIME)].concat();
    combat.command(1010, p().props.command, &update);
    assert_eq!(combat.fights[0].enemies[&SLIME].hp, Some(30006.85));
}

#[test]
fn reads_enemy_resistances() {
    let mut combat = combat();
    let prop = |id, value| {
        let prop = [int(p().prop.id, id), float(p().prop.value, value)];
        group(p().entity.prop, &prop)
    };
    // A Hydro Cicin, as seen on 7.3.
    let values = [-0.5, 0.1, 0.5, 0.1, 0.1, 0.1, 0.1, 0.1];
    let mut cicin = vec![
        int(p().entity.id, OTHER),
        group(p().entity.monster, &[int(p().entity.monster_id, 26060201)]),
    ];
    cicin.extend(PROP_RESISTS.iter().zip(values).map(|(id, v)| prop(*id, v)));
    let cicin = group(p().appear.entity, &cicin);
    combat.command(0, p().appear.command, &cicin);
    combat.command(1000, p().combat.command, &hit(ODETTE, OTHER, 10.0, 1, &[]));
    assert_eq!(combat.fights[0].enemies[&OTHER].resists, Some(values));

    let names = Names::load(Lang::English).unwrap();
    let text = exported(&combat.fights[0], &names, false);
    let file: serde_json::Value = serde_json::from_str(&text.unwrap().unwrap()).unwrap();
    let resists = &file["enemies"][0]["resistances"];
    assert_eq!(
        (&resists["physical"], &resists["hydro"]),
        (&(-0.5).into(), &0.5.into())
    );

    // HP updates leave them alone.
    let hp = [int(p().prop.id, PROP_HP), float(p().prop.value, 5.0)];
    let update = [int(p().props.entity, OTHER), group(p().props.prop, &hp)];
    combat.command(1100, p().props.command, &update.concat());
    assert_eq!(combat.fights[0].enemies[&OTHER].resists, Some(values));
}

#[test]
fn splits_fights_after_a_pause() {
    let mut combat = combat();
    combat.command(0, p().combat.command, &hit(ODETTE, SLIME, 100.0, 1, &[]));
    combat.command(4000, p().combat.command, &hit(ODETTE, SLIME, 300.0, 2, &[]));
    combat.command(
        70_000,
        p().combat.command,
        &hit(ODETTE, SLIME, 100.0, 3, &[]),
    );
    assert_eq!(combat.fights.len(), 2);
    assert_eq!(combat.fights[0].dps(), 100.0);
    assert_eq!(
        combat.fights[0].tally(Count::default()).timeline(1000),
        [100.0, 0.0, 0.0, 0.0, 300.0]
    );
    // As many slices for each source, even without damage.
    let tally = combat.fights[0].tally(Count::default());
    let of = |source| tally.timeline_where(tally.start().unwrap(), 1000, move |s| s == source);
    assert_eq!(of(odette()), tally.timeline(1000));
    assert_eq!(of(Source::Unattributed), [0.0; 5]);
}

fn ability(name: &str, number: u64) -> [Vec<u8>; 2] {
    let name = group(p().ability.name, &[int(p().ability.name_hash, hash(name))]);
    [name, int(p().ability.number, number)]
}

fn cast(caster: u64, number: u64) -> [Vec<u8>; 1] {
    let ids = [
        int(p().hit.ability_caster, caster),
        int(p().hit.ability_number, number),
    ];
    [group(p().hit.ability, &ids)]
}

#[test]
fn tells_skill_from_burst_on_direct_hits() {
    let mut combat = combat();
    // Declared when the character appears…
    let known = ability("Avatar_Odette_ElementalArt", 263);
    let state = group(
        p().entity.abilities_state,
        &[group(p().entity.ability, &known)],
    );
    let mut appearing = avatar(ODETTE, 10000150);
    appearing.push(group(p().entity.abilities, &[state]));
    combat.command(0, p().appear.command, &group(p().appear.entity, &appearing));
    // … or during play.
    let added = ability("Avatar_Odette_ElementalBurst", 264);
    let entry = [
        int(p().abilities.entity, ODETTE),
        group(p().abilities.data, &[group(p().abilities.added, &added)]),
    ];
    combat.command(
        0,
        p().abilities.command,
        &group(p().abilities.entry, &entry),
    );

    for (i, number) in [263, 264, 264, 999].into_iter().enumerate() {
        let body = hit(ODETTE, SLIME, 100.0, i as u64, &cast(ODETTE, number));
        combat.command(1000, p().combat.command, &body);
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
            p().local_gadget.ability,
            &[int(p().ability.name_hash, hash(ability))],
        );
        let ids = [
            int(p().local_gadget.owner, owner),
            int(p().local_gadget.id, id),
        ];
        [ids.concat(), made_by].concat()
    };
    let summon = create(2687501584, ODETTE, "Avatar_Odette_ElementalArt");
    combat.command(0, p().local_gadget.command, &summon);
    let bullet = create(2687501585, 2687501584, "unknown effect");
    combat.command(0, p().local_gadget.command, &bullet);
    let body = hit(2687501585, SLIME, 100.0, 1, &cast(2687501585, 1));
    combat.command(1000, p().combat.command, &body);
    assert_eq!(combat.fights[0].hits[0].origin, Origin::Skill);
}

/// A passive that touches an effect also adds to the talent behind it: the object wins.
#[test]
fn a_guessed_passive_gives_way_to_the_object() {
    let origin = |kind, ability: &str, creator: &str| {
        let mut combat = combat();
        let object = |id, owner, kind, ability: &str| {
            let name = [int(p().ability.name_hash, hash(ability))];
            [
                int(p().local_gadget.owner, owner),
                int(p().local_gadget.id, id),
                int(p().local_gadget.kind, kind),
                group(p().local_gadget.ability, &name),
            ]
            .concat()
        };
        let [first, second] = [2687501584, 2687501585];
        let command = p().local_gadget.command;
        combat.command(0, command, &object(first, ODETTE, 1, creator));
        combat.command(0, command, &object(second, first, kind, ability));
        let body = hit(second, SLIME, 100.0, 1, &cast(second, 1));
        combat.command(1000, p().combat.command, &body);
        combat.fights[0].hits[0].origin
    };
    let unknown = "unknown effect";
    let driver = "Avatar_MarionetteNew_SpecialExAtkDriver";
    assert_eq!(origin(41133002, driver, unknown), Origin::Attack);
    let bomb = "Avatar_Chevreuse_ExtraBomb";
    let burst = "Avatar_Chevreuse_ElementalBurst";
    assert_eq!(origin(1, bomb, burst), Origin::Burst);
    assert_eq!(origin(1, bomb, unknown), Origin::Passive);
    let sword = "Avatar_Xingqiu_Minazuki";
    assert_eq!(origin(41025022, sword, unknown), Origin::Burst);
}

/// Odette's partner: the packet says that she attacks, with an effect of her summon.
#[test]
fn a_summon_that_attacks_in_its_owner_s_name_is_still_one() {
    let mut combat = combat();
    let summon = [
        int(p().local_gadget.owner, ODETTE),
        int(p().local_gadget.id, 2687501584),
        int(p().local_gadget.kind, 41150001),
    ];
    combat.command(0, p().local_gadget.command, &summon.concat());
    for (i, caster) in [ODETTE, 2687501584].into_iter().enumerate() {
        let body = hit(ODETTE, SLIME, 100.0, i as u64, &cast(caster, 1));
        combat.command(1000, p().combat.command, &body);
    }
    let hits = &combat.fights[0].hits;
    assert_eq!((hits[0].gadget, hits[0].is_summon()), (None, false));
    assert_eq!(
        (hits[1].gadget, hits[1].is_summon()),
        (Some(41150001), true)
    );
}

#[test]
fn a_past_enemy_is_not_replaced_by_the_next_one_with_the_same_id() {
    let mut combat = combat();
    let hp = |value| {
        let prop = group(
            p().props.prop,
            &[int(p().prop.id, PROP_HP), float(p().prop.value, value)],
        );
        [prop, int(p().props.entity, SLIME)].concat()
    };
    let appear = |monster| {
        let kind = group(p().entity.monster, &[int(p().entity.monster_id, monster)]);
        group(p().appear.entity, &[int(p().entity.id, SLIME), kind])
    };
    combat.command(1000, p().combat.command, &hit(ODETTE, SLIME, 100.0, 1, &[]));
    combat.command(1100, p().props.command, &hp(50.0));
    assert_eq!(combat.fights[0].enemies[&SLIME].hp, Some(50.0));

    combat.command(2000, p().appear.command, &appear(25135207));
    combat.command(2000, p().props.command, &hp(9000.0));
    assert_eq!(combat.fights[0].enemies[&SLIME].hp, Some(50.0));
    // The same one, long after the fight.
    combat.command(60_000, p().appear.command, &appear(20011001));
    combat.command(60_000, p().props.command, &hp(9000.0));
    assert_eq!(combat.fights[0].enemies[&SLIME].hp, Some(50.0));
}

#[test]
fn a_restarted_fight_is_a_new_one() {
    let mut combat = combat();
    combat.command(1000, p().combat.command, &hit(ODETTE, SLIME, 100.0, 1, &[]));
    let hp = |value| {
        let prop = [int(p().prop.id, PROP_HP), float(p().prop.value, value)];
        [group(p().props.prop, &prop), int(p().props.entity, SLIME)].concat()
    };
    combat.command(1100, p().props.command, &hp(50.0));
    // The room reloads, and the enemy returns with the same ID.
    combat.command(2000, p().scene.command, &int(p().scene.id, 3));
    assert_eq!(
        combat.fights.len(),
        1,
        "the finished fight stays on display"
    );
    combat.command(7000, p().props.command, &hp(9000.0));
    assert_eq!(combat.fights[0].enemies[&SLIME].hp, Some(50.0));

    combat.command(9000, p().combat.command, &hit(ODETTE, SLIME, 300.0, 2, &[]));
    combat.command(9500, p().combat.command, &hit(ODETTE, SLIME, 300.0, 3, &[]));
    assert_eq!(combat.fights.len(), 2);
    assert_eq!(combat.fights[0].total(), 100.0);
    assert_eq!(combat.fights[1].total(), 600.0);
}

#[test]
fn knows_who_is_on_the_field() {
    let mut combat = combat();
    let appear = |entity, id| group(p().appear.entity, &avatar(entity, id));
    combat.command(0, p().appear.command, &appear(ODETTE, 10000150));
    assert_eq!(combat.on_field, Some(10000150));
    combat.command(0, p().appear.command, &appear(DANICA, 10000147));
    assert_eq!(combat.on_field, Some(10000147));
    // Another player's character, in co-op.
    combat.command(0, p().appear.command, &appear(7, 10000058));
    assert_eq!(combat.on_field, Some(10000147));
    assert_eq!(combat.team_avatars(), [10000147, 10000150]);
}

/// As seen in the open world: the new character only appears when it comes back later.
#[test]
fn a_team_changed_from_the_menu_is_known_by_who_moves() {
    let mut combat = combat();
    enter_field(&mut combat, 0, ODETTE, 10000150);
    combat.command(500, p().combat.command, &motion(DANICA, 1.0, 1));
    assert_eq!(combat.on_field, Some(10000150));
    let member = |id, kind| {
        group(
            p().team.member,
            &[group(p().team.entity, &avatar(id, kind))],
        )
    };
    let team = [member(DANICA, 10000147), member(OTHER, 10000007)];
    combat.command(1000, p().team.command, &team.concat());
    combat.command(1800, p().combat.command, &motion(OTHER, 1.0, 1));
    combat.command(1900, p().combat.command, &motion(DANICA, 2.0, 1));
    assert_eq!(combat.on_field, Some(10000007));
    combat.command(2000, p().combat.command, &hit(OTHER, SLIME, 100.0, 1, &[]));
    assert_eq!(combat.fights[0].field, [(0, ODETTE), (1800, OTHER)]);
}

#[test]
fn the_wonderland_lobby_has_no_team() {
    let mut combat = combat();
    let loading = |state| int(p().wonderland.state, state);
    let appear = |entity, id| group(p().appear.entity, &avatar(entity, id));
    let member = |e, id| group(p().team.member, &[group(p().team.entity, &avatar(e, id))]);
    combat.command(0, p().appear.command, &appear(ODETTE, 10000150));

    combat.command(0, p().wonderland.command, &loading(p().wonderland.lobby));
    let around = [member(7, 10000117), member(8, 10000118)].concat();
    combat.command(0, p().team.command, &around);
    combat.command(0, p().appear.command, &appear(7, 10000117));
    assert!(combat.team_avatars().is_empty());
    assert_eq!(combat.on_field, None);

    combat.command(0, p().wonderland.command, &loading(1));
    let team = [member(DANICA, 10000147), member(ODETTE, 10000150)].concat();
    combat.command(0, p().team.command, &team);
    combat.command(0, p().appear.command, &appear(DANICA, 10000147));
    assert_eq!(combat.team_avatars(), [10000147, 10000150]);
    assert_eq!(combat.on_field, Some(10000147));
}

#[test]
fn takes_back_a_hit_the_server_refused() {
    let mut combat = combat();
    let numbered = |stamp, serial| {
        let serial = int(p().hit.serial, serial);
        hit(ODETTE, SLIME, 100.0, stamp, &[serial])
    };
    combat.command(1000, p().combat.command, &numbered(1, 7));
    combat.command(1040, p().combat.command, &numbered(1, 7));
    combat.command(3000, p().combat.command, &numbered(2, 8));
    assert_eq!(combat.fights[0].total(), 200.0);
    combat.command(3040, p().combat.command, &numbered(2, p().hit.refused));
    // Never sent by this player.
    combat.command(3050, p().combat.command, &numbered(3, p().hit.refused));
    assert_eq!(combat.fights[0].total(), 100.0);
    assert_eq!(combat.fights[0].seconds(), 1.0);
}

#[test]
fn follows_the_timer_of_a_dps_test() {
    let mut combat = combat();
    let stage = |id| group(p().stage.info, &[int(p().stage.id, id)]);
    let test = &p().stage.dps_tests[0];
    let keyed = |key, state, elapsed| {
        let timer = [
            int(p().stage_timer.elapsed, elapsed),
            int(p().stage_timer.state, state),
            group(p().stage_timer.key, &[int(p().stage_timer.key_id, key)]),
        ];
        let owner = int(p().stage_timer.owner, p().stage_timer.stage);
        [group(p().stage_timer.timer, &timer), owner].concat()
    };
    let timer = |state, elapsed| keyed(122, state, elapsed);
    let (started, stopped) = (p().stage_timer.started, p().stage_timer.stopped);
    let (hits, clock) = (p().combat.command, p().stage_timer.command);

    // Another stage's timer may have nothing to do with the DPS.
    combat.command(0, p().stage.command, &stage(1));
    combat.command(0, clock, &timer(started, 0));
    combat.command(1000, hits, &hit(ODETTE, SLIME, 500.0, 1, &[]));
    assert_eq!(combat.fights[0].timer, None);

    combat.command(1500, p().stage.command, &stage(test.id));
    // On loading: it never started.
    combat.command(1600, clock, &timer(stopped, 29));
    combat.command(2000, clock, &timer(started, 0));
    let first = hit(ODETTE, SLIME, 1000.0, 2, &[]);
    combat.command(4000, hits, &first);
    combat.command(4050, hits, &first);
    let last = hit(ODETTE, SLIME, 3000.0, 3, &[]);
    combat.command(10_000, hits, &last);
    combat.command(10_050, hits, &last);
    // The server had not answered yet.
    combat.command(11_990, hits, &hit(ODETTE, SLIME, 700.0, 4, &[]));
    // Another timer of the stage.
    combat.command(11_995, clock, &keyed(747, stopped, 50));
    combat.command(12_000, clock, &timer(stopped, 10_000));
    combat.command(12_100, hits, &hit(ODETTE, SLIME, 300.0, 5, &[]));

    assert_eq!(combat.fights.len(), 2);
    let count = Count {
        shields: false,
        timer: true,
    };
    let fight = &combat.fights[1];
    assert_eq!((combat.fights[0].stage, fight.stage), (None, Some(test.id)));
    let timed = fight.tally(count);
    assert!(timed.timed());
    assert_eq!((timed.seconds(), timed.dps()), (10.0, 400.0));
    assert_eq!((fight.seconds(), fight.total()), (8.1, 5000.0));
    let summary = Summary::new(fight).unwrap();
    assert_eq!(summary.tally(count).dps(), 400.0);
    assert_eq!(summary.tally(Count::default()).total, 5000.0);
}

#[test]
fn follows_a_timer_started_by_the_first_hit() {
    let mut combat = combat();
    let test = p().stage.dps_tests.iter().find(|t| t.on_hit).unwrap();
    let stage = group(p().stage.info, &[int(p().stage.id, test.id)]);
    let timer = |state| {
        let key = group(p().stage_timer.key, &[int(p().stage_timer.key_id, 31)]);
        let owner = int(p().stage_timer.owner, p().stage_timer.stage);
        let timer = [int(p().stage_timer.state, state), key];
        [group(p().stage_timer.timer, &timer), owner].concat()
    };
    let (started, stopped) = (p().stage_timer.started, p().stage_timer.stopped);
    let (hits, clock) = (p().combat.command, p().stage_timer.command);
    let confirmed = |combat: &mut Combat, at, damage, stamp| {
        let hit = hit(ODETTE, SLIME, damage, stamp, &[]);
        combat.command(at, hits, &hit);
        combat.command(at + 40, hits, &hit);
    };

    combat.command(0, p().stage.command, &stage);
    // On loading: it never started.
    combat.command(10, clock, &timer(stopped));
    // Between two tests: the timer does not run.
    confirmed(&mut combat, 1000, 500.0, 1);
    confirmed(&mut combat, 5000, 500.0, 2);

    confirmed(&mut combat, 20_000, 1000.0, 3);
    combat.command(20_080, clock, &timer(started));
    combat.command(20_080, clock, &timer(started));
    confirmed(&mut combat, 26_000, 3000.0, 4);
    combat.command(30_080, clock, &timer(stopped));

    // Again, without a pause.
    confirmed(&mut combat, 31_000, 100.0, 5);
    confirmed(&mut combat, 32_000, 600.0, 6);
    combat.command(32_080, clock, &timer(started));

    let count = Count {
        shields: false,
        timer: true,
    };
    let figures = combat.fights.iter().map(|fight| {
        let timed = fight.tally(count);
        (fight.total(), timed.timed(), timed.total(), timed.seconds())
    });
    let figures: Vec<_> = figures.collect();
    assert_eq!(
        figures,
        [
            (1000.0, false, 1000.0, 4.0),
            (4100.0, true, 4000.0, 10.0),
            (600.0, true, 600.0, 1.0),
        ]
    );
}

#[test]
fn a_test_goes_on_as_long_as_its_timer_runs() {
    let mut combat = combat();
    let test = p().stage.dps_tests.iter().find(|t| t.on_hit).unwrap();
    // Logged in straight into the stage.
    let info = group(p().loading.info, &[int(p().loading.id, test.id)]);
    let loading = group(p().loading.stage, &[info]);
    combat.command(0, p().loading.command, &loading);
    let timer = |state| {
        let id = int(p().stage_timer.key_id, 31);
        let key = group(p().stage_timer.key, &[id]);
        let owner = int(p().stage_timer.owner, p().stage_timer.stage);
        let timer = [int(p().stage_timer.state, state), key];
        [group(p().stage_timer.timer, &timer), owner].concat()
    };
    let (hits, clock) = (p().combat.command, p().stage_timer.command);
    let count = Count {
        shields: false,
        timer: true,
    };
    // The start may also come before the first hit.
    combat.command(1000, clock, &timer(p().stage_timer.started));
    let first = hit(ODETTE, SLIME, 6000.0, 1, &[]);
    combat.command(2500, hits, &first);
    combat.command(2540, hits, &first);
    // Nothing for a long time: the DPS goes down.
    combat.settle(4000);
    assert_eq!(combat.fights[0].tally(count).dps(), 2000.0);
    combat.settle(121_000);
    assert!(!combat.over());
    assert_eq!(combat.fights[0].tally(count).dps(), 50.0);
    combat.command(121_000, clock, &timer(p().stage_timer.stopped));
    combat.settle(150_000);
    assert!(combat.over());
    assert_eq!(combat.fights[0].tally(count).seconds(), 120.0);

    // Left before the end: back to the last hit.
    combat.command(200_000, clock, &timer(p().stage_timer.started));
    let next = hit(ODETTE, SLIME, 6000.0, 2, &[]);
    combat.command(203_000, hits, &next);
    combat.settle(210_000);
    assert_eq!(combat.fights[1].tally(count).seconds(), 10.0);
    combat.command(211_000, p().wonderland.command, &[]);
    assert!(!combat.timing());
    assert_eq!(combat.fights[1].tally(count).seconds(), 3.0);
    combat.settle(260_000);
    assert!(combat.over());

    // Back in the stage: this one has its own timer, and the one left does not change.
    combat.command(270_000, p().loading.command, &loading);
    combat.command(270_100, clock, &timer(p().stage_timer.stopped));
    assert!(!combat.timing());
    combat.command(280_000, clock, &timer(p().stage_timer.started));
    let again = hit(ODETTE, SLIME, 6000.0, 3, &[]);
    combat.command(282_000, hits, &again);
    combat.command(282_040, hits, &again);
    combat.command(290_000, clock, &timer(p().stage_timer.stopped));
    assert_eq!(combat.fights[1].tally(count).seconds(), 3.0);
    assert_eq!(combat.fights[2].tally(count).seconds(), 10.0);
}

#[test]
fn recent_dps_only_counts_the_last_seconds() {
    let mut combat = combat();
    combat.command(1000, p().combat.command, &hit(ODETTE, SLIME, 900.0, 1, &[]));
    combat.command(9000, p().combat.command, &hit(ODETTE, SLIME, 500.0, 2, &[]));
    assert_eq!(
        combat.fights[0]
            .tally(Count::default())
            .recent_dps(10_000, 5000),
        100.0
    );
    assert_eq!(
        combat.fights[0]
            .tally(Count::default())
            .recent_dps(20_000, 5000),
        0.0
    );
}

#[test]
fn keeps_what_was_cast_around_a_fight() {
    let mut combat = combat();
    // Odette's skill: its number comes from the game data.
    let depot = aaru_core::account::gear::depot(15001).unwrap();
    let skill = int(p().cast.skill, u64::from(depot.skills[1]));
    combat.command(1_000, p().cast.command, &skill);
    combat.command(20_000, p().cast.command, &skill);
    combat.command(
        21_000,
        p().combat.command,
        &hit(ODETTE, SLIME, 100.0, 1, &[]),
    );
    combat.command(22_000, p().cast.command, &skill);
    combat.command(22_000, p().cast.command, &int(p().cast.skill, 1));
    // Skirk's burst costs energy, the one of her stance does not.
    assert!(aaru_core::account::gear::is_main_burst(11145));
    assert!(!aaru_core::account::gear::is_main_burst(11147));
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
fn exports_who_acts_after_the_last_hit() {
    let mut combat = combat();
    let depot = aaru_core::account::gear::depot(14701).unwrap();
    let skill = int(p().cast.skill, u64::from(depot.skills[1]));
    enter_field(&mut combat, 0, ODETTE, 10000150);
    let strike = hit(ODETTE, SLIME, 100.0, 1, &[]);
    combat.command(1000, p().combat.command, &strike);
    enter_field(&mut combat, 2000, DANICA, 10000147);
    combat.command(3000, p().cast.command, &skill);
    enter_field(&mut combat, 4000, ODETTE, 10000150);

    let names = Names::load(Lang::English).unwrap();
    let text = fight_file::export(&combat.fights[0], &names, false);
    let file: serde_json::Value = serde_json::from_str(&text.unwrap().unwrap()).unwrap();
    let events = file["events"].as_array().unwrap().iter();
    let swaps: Vec<_> = events
        .filter(|e| e["type"] == "swap")
        .map(|e| (e["t"].as_i64().unwrap(), e["to"].as_str().unwrap()))
        .collect();
    assert_eq!(swaps, [(-1000, "c2"), (1000, "c1")]);
}

fn motion(entity: u64, x: f32, state: u64) -> Vec<u8> {
    let position = group(p().motion.position, &[float(1, x), float(3, 1.0)]);
    let info = group(p().motion.info, &[position, int(p().motion.state, state)]);
    let data = group(p().combat.data, &[int(p().motion.entity, entity), info]);
    group(
        p().combat.entry,
        &[data, int(p().combat.kind, p().combat.motion)],
    )
}

#[test]
fn follows_attacks_and_moves() {
    let mut combat = combat();
    let attack = |stamp, damage, event: &str| {
        let event = [int(p().hit.event, hash(event))];
        hit(ODETTE, SLIME, damage, stamp, &event)
    };
    combat.command(500, p().combat.command, &motion(SLIME, 1.0, 2));
    combat.command(600, p().combat.command, &motion(ODETTE, 3.0, 5));
    combat.command(1_000, p().combat.command, &attack(1, 100.0, "ATK01"));
    // Untouchable enemy: no damage, but the attack was made.
    combat.command(1_400, p().combat.command, &attack(2, 0.0, "ATK02"));
    combat.command(
        2_000,
        p().combat.command,
        &motion(ODETTE, 21.0, p().motion.dash),
    );
    combat.command(
        2_100,
        p().combat.command,
        &motion(ODETTE, 21.0, p().motion.dash),
    );
    // An enemy jumping is not an action.
    combat.command(
        2_200,
        p().combat.command,
        &motion(SLIME, 1.0, p().motion.jump),
    );
    combat.command(4_500, p().combat.command, &motion(ODETTE, 2.0, 6));
    combat.command(5_000, p().combat.command, &attack(3, 100.0, "ExtraAttack"));
    let fight = &combat.fights[0];
    let moves: Vec<_> = fight.casts.iter().map(|c| c.kind).collect();
    let expected = [Move::Normal(1), Move::Normal(2), Move::Dash, Move::Charged];
    assert_eq!(moves, expected);
    assert_eq!(fight.hits.len(), 2);
    assert_eq!(fight.away(), Some(2_500));
    // Told again without a change: nothing new. Enemies are left out.
    let gaits: Vec<_> = fight.motions.iter().map(|m| (m.at, m.gait)).collect();
    let expected = [(600, Gait::Run), (2_000, Gait::Dash), (4_500, Gait::Sprint)];
    assert_eq!(gaits, expected);
    let names = Names::load(Lang::English).unwrap();
    let text = exported(fight, &names, false).unwrap().unwrap();
    let file: serde_json::Value = serde_json::from_str(&text).unwrap();
    let events = file["events"].as_array().unwrap().iter();
    let states: Vec<_> = events
        .filter(|e| e["type"] == "motion")
        .map(|e| (e["t"].as_i64().unwrap(), e["state"].as_str().unwrap()))
        .collect();
    assert_eq!(states, [(-400, "run"), (1_000, "dash"), (3_500, "sprint")]);
}

/// Each hit says where it landed. The positions come beside it, when the game wants.
#[test]
fn keeps_where_everyone_was() {
    let mut combat = combat();
    let position = |x| group(p().motion.position, &[float(1, x), float(3, 1.0)]);
    let motion = |entity, x| {
        let info = group(p().motion.info, &[position(x), int(p().motion.state, 5)]);
        let data = group(p().combat.data, &[int(p().motion.entity, entity), info]);
        group(
            p().combat.entry,
            &[data, int(p().combat.kind, p().combat.motion)],
        )
    };
    let blow = |target, stamp| {
        let point = group(p().hit.point, &[float(1, 2.504), float(2, 1.5)]);
        let extra = [group(p().hit.collision, &[point])];
        hit(ODETTE, target, 100.0, stamp, &extra)
    };
    // This one never moves: it is only known from when it appeared.
    let still = [
        int(p().entity.id, OTHER),
        group(p().entity.monster, &[int(p().entity.monster_id, 20011001)]),
        group(p().entity.motion, &[position(7.0)]),
    ];
    let appear = group(p().appear.entity, &still);
    combat.command(100, p().appear.command, &appear);
    let all = [
        (200, motion(SLIME, 1.0)),
        (600, motion(ODETTE, 3.0)),
        (1_000, blow(SLIME, 1)),
        (1_100, blow(OTHER, 2)),
        (1_500, motion(ODETTE, 4.0)),
        (2_000, blow(SLIME, 3)),
        (2_300, motion(ODETTE, 5.0)),
        (2_800, motion(ODETTE, 6.0)),
        // Neither in the team nor hit.
        (2_900, motion(WORLD, 6.0)),
    ];
    for (at, message) in all {
        combat.command(at, p().combat.command, &message);
    }
    let fight = &combat.fights[0];
    assert_eq!(fight.hits[0].impact, Some([2.504, 1.5, 0.0]));
    let positions: Vec<_> = fight
        .positions
        .iter()
        .map(|p| (p.at, p.entity, p.here[0]))
        .collect();
    let expected = [
        (600, ODETTE, 3.0),
        (200, SLIME, 1.0),
        (100, OTHER, 7.0),
        (1_500, ODETTE, 4.0),
        (2_300, ODETTE, 5.0),
        (2_800, ODETTE, 6.0),
    ];
    assert_eq!(positions, expected);

    let names = Names::load(Lang::English).unwrap();
    let text = fight_file::export(fight, &names, false).unwrap().unwrap();
    let file: serde_json::Value = serde_json::from_str(&text).unwrap();
    let events = file["events"].as_array().unwrap();
    let told: Vec<_> = events
        .iter()
        .filter(|e| e["type"] == "position")
        .map(|e| (e["t"].as_i64().unwrap(), e["of"].as_str().unwrap()))
        .collect();
    // Only the first one after the last hit.
    let expected = [
        (-900, "e2"),
        (-800, "e1"),
        (-400, "c2"),
        (500, "c2"),
        (1_300, "c2"),
    ];
    assert_eq!(told, expected);
    let first = events.iter().find(|e| e["type"] == "hit").unwrap();
    assert_eq!(first["impact"], serde_json::json!([2.5, 1.5, 0.0]));
}

/// After some skills, normal attacks come from an effect of the character.
#[test]
fn follows_the_attacks_of_a_stance() {
    let mut combat = combat();
    let added = ability("Avatar_Xilonen_NyxState_Attack", 7);
    let entry = [
        int(p().abilities.entity, ODETTE),
        group(p().abilities.data, &[group(p().abilities.added, &added)]),
    ];
    combat.command(
        0,
        p().abilities.command,
        &group(p().abilities.entry, &entry),
    );
    let swing = |stamp, rank: u64| {
        let from = [
            int(p().hit.ability_caster, ODETTE),
            int(p().hit.ability_number, 7),
            int(p().hit.ability_place, 65_536 | rank << 3 | 3),
        ];
        let from = [group(p().hit.ability, &from)];
        hit(ODETTE, SLIME, 100.0, stamp, &from)
    };
    combat.command(1_000, p().combat.command, &swing(1, 3));
    combat.command(1_400, p().combat.command, &swing(2, 5));
    // Clorinde's shots look the same: only their order numbers them.
    let shot = [
        int(p().local_gadget.owner, ODETTE),
        group(
            p().local_gadget.ability,
            &[int(
                p().ability.name_hash,
                hash("Avatar_Clorinde_ElementalArt_GunShot"),
            )],
        ),
    ]
    .concat();
    for (i, at) in [5_000, 5_400, 5_800, 6_200, 9_000].into_iter().enumerate() {
        let id = int(p().local_gadget.id, 2_687_501_584 + i as u64);
        combat.command(at, p().local_gadget.command, &[id, shot.clone()].concat());
    }
    let fight = &combat.fights[0];
    let moves: Vec<_> = fight.casts.iter().map(|c| c.kind).collect();
    assert_eq!(moves, [1, 2, 1, 2, 3, 1, 1].map(Move::Normal));
    assert_eq!(fight.shares()[0].origins, [(Origin::Attack, 200.0)]);

    // Each hit says which one it is, that of a projectile too.
    combat.command(
        9_100,
        p().combat.command,
        &hit(2_687_501_586, SLIME, 100.0, 3, &[]),
    );
    combat.command(
        9_200,
        p().combat.command,
        &hit(ODETTE, SLIME, 100.0, 4, &[]),
    );
    let names = Names::load(Lang::English).unwrap();
    let text = exported(&combat.fights[0], &names, false);
    let file: serde_json::Value = serde_json::from_str(&text.unwrap().unwrap()).unwrap();
    let hits = file["events"].as_array().unwrap().iter();
    let hits = hits.filter(|e| e["type"] == "hit");
    let steps: Vec<_> = hits
        .map(|e| (e["action"].as_str(), e["step"].as_u64()))
        .collect();
    let normal = |step| (Some("normal"), Some(step));
    assert_eq!(steps, [normal(1), normal(2), normal(3), (None, None)]);
}

/// Seen by a tester: ten times fewer HP in the export than during the fight.
#[test]
fn keeps_the_hp_a_dummy_had_while_it_was_hit() {
    let props = |hp: f32, max: f32| {
        let prop = |id, value| {
            let prop = [int(p().prop.id, id), float(p().prop.value, value)];
            group(p().props.prop, &prop)
        };
        let props = [prop(PROP_HP, hp), prop(PROP_MAX_HP, max)];
        [props.concat(), int(p().props.entity, SLIME)].concat()
    };
    let (usual, raised) = (14_679_492.0, 146_794_912.0);
    let exported = |combat: &Combat| {
        let names = Names::load(Lang::English).unwrap();
        let text = exported(&combat.fights[0], &names, false);
        let file: serde_json::Value = serde_json::from_str(&text.unwrap().unwrap()).unwrap();
        file["enemies"][0]["max_hp"].as_f64().unwrap()
    };
    let mut combat = combat();
    combat.command(0, p().props.command, &props(usual, usual));
    combat.command(900, p().props.command, &props(raised, raised));
    combat.command(
        1000,
        p().combat.command,
        &hit(ODETTE, SLIME, 6592.0, 1, &[]),
    );
    combat.command(1010, p().props.command, &props(146_788_320.0, raised));
    combat.command(2000, p().combat.command, &hit(ODETTE, SLIME, 100.0, 2, &[]));
    combat.command(2500, p().props.command, &props(usual, usual));
    let enemy = &combat.fights[0].enemies[&SLIME];
    assert_eq!(
        (enemy.hp, enemy.max_hp),
        (Some(146_788_320.0), Some(raised))
    );
    assert_eq!(exported(&combat), f64::from(raised));
    // Its death still counts, which may end the fight.
    let mut dead = combat.clone();
    dead.command(2650, p().props.command, &props(0.0, usual));
    let enemy = &dead.fights[0].enemies[&SLIME];
    assert_eq!((enemy.hp, enemy.max_hp), (Some(0.0), Some(raised)));
    // Even with a last hit after it, or in a fight saved by an older version.
    combat.command(2600, p().combat.command, &hit(ODETTE, SLIME, 100.0, 3, &[]));
    assert_eq!(combat.fights[0].enemies[&SLIME].max_hp, Some(usual));
    assert_eq!(exported(&combat), f64::from(raised));
}

const FRIEND: u64 = 134226999;
const FRIEND_GUID: u64 = 987654321012;

/// Hits, reactions and gear, in a world where a friend is too.
fn fight_with_a_friend() -> (Combat, u64) {
    let mut combat = combat();
    let roster: Roster = serde_json::from_value(serde_json::json!({
        "characters": [{
            "avatar": 10000150, "guid": FRIEND_GUID, "level": 90, "ascension": 6,
            "constellations": 1, "friendship": 10, "depot": 15001,
            "talents": [10, 9, 10], "base_talents": [10, 9, 10],
            "stats": {}, "equipped": [FRIEND_GUID + 1],
        }],
        "items": {
            (FRIEND_GUID + 1).to_string(): { "Weapon":
                { "id": 14514, "level": 90, "ascension": 6, "refinement": 1 } },
            (FRIEND_GUID + 2).to_string(): { "Weapon":
                { "id": 11401, "level": 1, "ascension": 0, "refinement": 1 } },
        },
    }))
    .unwrap();
    let friend = avatar(FRIEND, 10000089);
    combat.command(0, p().appear.command, &group(p().appear.entity, &friend));
    let added = ability("Avatar_Odette_ElementalBurst", 264);
    let unknown = ability("Something_New", 265);
    let entries = [added, unknown].map(|added| {
        let entry = [
            int(p().abilities.entity, ODETTE),
            group(p().abilities.data, &[group(p().abilities.added, &added)]),
        ];
        group(p().abilities.entry, &entry)
    });
    combat.command(0, p().abilities.command, &entries.concat());
    let bullet = [
        int(p().local_gadget.owner, ODETTE),
        int(p().local_gadget.id, 2687501584),
        int(p().local_gadget.kind, 42114003),
    ];
    combat.command(0, p().local_gadget.command, &bullet.concat());
    let depot = aaru_core::account::gear::depot(15001).unwrap();
    let skill = u64::from(depot.skills[1]);
    combat.command(9_000, p().cast.command, &int(p().cast.skill, skill));
    let hits = [
        (ODETTE, SLIME, cast(ODETTE, 264)),
        (ODETTE, SLIME, cast(ODETTE, 265)),
        (2687501584, SLIME, cast(2687501584, 1)),
        (FRIEND, SLIME, cast(FRIEND, 1)),
        (SLIME, SLIME, cast(WORLD, 1)),
        (SLIME, SLIME, cast(SLIME, 1)),
        (SLIME, ODETTE, cast(SLIME, 1)),
        (SLIME, FRIEND, cast(SLIME, 1)),
    ];
    for (i, (from, to, ability)) in hits.iter().enumerate() {
        let i = i as u64;
        let body = hit(*from, *to, 100.5, i, ability);
        combat.command(10_000 + i as i64, p().combat.command, &body);
        combat.keep_gear(&roster);
    }
    let reactions = [
        reaction(ODETTE, SLIME, 43, 4, 5),
        reaction(SLIME, SLIME, 16, 4, 6),
        reaction(ODETTE, SLIME, 90, 1, 5),
    ];
    combat.command(10_100, p().reaction.command, &reactions.concat());
    // Changed gear does not rewrite the past.
    combat.keep_gear(&Roster::default());
    (combat, skill)
}

#[test]
fn exports_a_fight_without_anything_personal() {
    let (combat, skill) = fight_with_a_friend();
    let names = Names::load(Lang::English).unwrap();
    let fight = &combat.fights[0];
    let text = exported(fight, &names, true).unwrap().unwrap();
    for personal in [ODETTE, DANICA, SLIME, FRIEND, WORLD, FRIEND_GUID] {
        assert!(
            !text.contains(&personal.to_string()),
            "{personal} in {text}"
        );
    }
    let file: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(file["team"][1]["key"], "Odette");
    assert_eq!(file["enemies"].as_array().unwrap().len(), 1);
    assert_eq!(file["enemies"][0]["id"], 20011001);
    assert_eq!(file["build"]["characters"].as_array().unwrap().len(), 1);
    assert_eq!(file["build"]["weapons"].as_array().unwrap().len(), 1);
    let events = file["events"].as_array().unwrap();
    assert_eq!(
        (&events[0]["t"], &events[0]["skill"]),
        (&(-1000).into(), &skill.into())
    );
    let reactions = events.iter().filter(|e| e["type"] == "reaction");
    let expected = [
        serde_json::json!({
            "t": 100, "type": "reaction", "from": "c2", "to": "e1", "reaction": "stellar_conduct"
        }),
        serde_json::json!({
            "t": 100, "type": "reaction", "from": null, "to": "e1", "reaction": "superconduct"
        }),
        serde_json::json!({
            "t": 100, "type": "reaction", "from": "c2", "to": "e1", "reaction_id": 90
        }),
    ];
    assert!(reactions.eq(&expected));
    let hits: Vec<_> = events
        .iter()
        .filter(|e| e["type"] == "hit")
        .map(|e| (e["from"].as_str(), e["to"].as_str().unwrap()))
        .collect();
    let expected = [
        (Some("c2"), "e1"),
        (Some("c2"), "e1"),
        (Some("c2"), "e1"),
        (Some("ally"), "e1"),
        (None, "e1"),
        (Some("e1"), "e1"),
        (Some("e1"), "c2"),
    ];
    assert_eq!(hits, expected);
    let hits: Vec<_> = events.iter().filter(|e| e["type"] == "hit").collect();
    assert_eq!(hits[0]["ability"], "Avatar_Odette_ElementalBurst");
    assert_eq!(hits[0]["damage"], 100.5);
    assert_eq!(hits[1]["ability_hash"], hash("Something_New"));
    assert_eq!(
        (&hits[2]["gadget"], &hits[2]["summon"]),
        (&42114003.into(), &true.into())
    );

    let without = exported(fight, &names, false).unwrap().unwrap();
    assert!(!without.contains("build"));
    let mut lunar = fight.clone();
    lunar.hits[0].direct = Some(Reaction::LunarCharged);
    let lunar = fight_file::export(&lunar, &names, false).unwrap().unwrap();
    assert!(lunar.contains("\"lunar_charged\"") && !without.contains("counts_as"));
}

#[test]
fn names_the_file_of_a_fight_after_its_start() {
    let (mut combat, _) = fight_with_a_friend();
    let names = Names::load(Lang::English).unwrap();
    let fight = &mut combat.fights[0];
    let start = Local.with_ymd_and_hms(2026, 12, 31, 15, 56, 23).unwrap();
    fight.hits[0].at = start.timestamp_millis();
    let name = fight_file::file_name(fight, &names);
    assert!(name.starts_with("2026-12-31_15-56-23-"), "{name}");
    assert!(name.ends_with(".fight.json"), "{name}");
}

fn engaged(monsters: &[u64]) -> Vec<u8> {
    let list = monsters.iter().map(|m| int(p().engaged.monster, *m));
    list.collect::<Vec<_>>().concat()
}

/// One hit at 0 s, then `lists`: when the game lists an enemy, or none.
fn after_a_hit(lists: &[(i64, bool)]) -> Combat {
    let mut combat = combat();
    let first = hit(ODETTE, SLIME, 100.0, 1, &[]);
    combat.command(0, p().combat.command, &first);
    for (at, any) in lists {
        let list = engaged(if *any { &[SLIME] } else { &[] });
        combat.command(*at, p().engaged.command, &list);
    }
    combat
}

fn over(combat: &Combat, at: i64) -> bool {
    let mut combat = combat.clone();
    combat.settle(at);
    combat.over()
}

fn fights_with_a_hit_at(combat: &Combat, at: i64) -> usize {
    let mut combat = combat.clone();
    let next = hit(ODETTE, SLIME, 100.0, 2, &[]);
    combat.command(at, p().combat.command, &next);
    combat.fights.len()
}

fn kill(combat: &mut Combat, at: i64) {
    let dead = [int(p().prop.id, PROP_HP), float(p().prop.value, 0.0)];
    let props = [int(p().props.entity, SLIME), group(p().props.prop, &dead)];
    combat.command(at, p().props.command, &props.concat());
}

fn hit_another(combat: &mut Combat, at: i64, attacker: u64) {
    hit_monster(combat, at, attacker, 20011001);
}

fn hit_monster(combat: &mut Combat, at: i64, attacker: u64, monster: u64) {
    let monster = group(
        p().appear.entity,
        &[
            int(p().entity.id, OTHER),
            group(p().entity.monster, &[int(p().entity.monster_id, monster)]),
        ],
    );
    combat.command(at, p().appear.command, &monster);
    // Each has its own stamp, or it would be taken for a copy of the last one.
    let next = hit(attacker, OTHER, 100.0, at as u64, &[]);
    combat.command(at, p().combat.command, &next);
}

#[test]
fn ordinary_animals_do_not_count() {
    const PIGEON: u64 = 28030301;
    const BOAR: u64 = 28020301;
    const BOAR_KING: u64 = 28020304;
    let mut alone = combat();
    hit_monster(&mut alone, 1000, ODETTE, PIGEON);
    hit_monster(&mut alone, 1500, ODETTE, BOAR);
    assert!(alone.fights.is_empty());
    hit_monster(&mut alone, 2000, ODETTE, BOAR_KING);
    assert_eq!(alone.fights[0].total(), 100.0);

    let mut fight = after_a_hit(&[]);
    hit_monster(&mut fight, 9000, ODETTE, PIGEON);
    assert_eq!(fight.fights[0].total(), 100.0);
    assert_eq!(fight.fights[0].enemies.len(), 1);
    assert!(over(&fight, 10_500));
}

#[test]
fn a_fight_ends_soon_after_the_last_enemy_dies() {
    let mut combat = after_a_hit(&[(500, true)]);
    kill(&mut combat, 600);
    combat.command(1500, p().engaged.command, &engaged(&[]));
    assert!(!over(&combat, 6000));
    assert!(over(&combat, 7000));
    let mut soon = combat.clone();
    hit_another(&mut soon, 6000, ODETTE);
    assert_eq!(soon.fights.len(), 1);
    hit_another(&mut combat, 7000, ODETTE);
    assert_eq!(combat.fights.len(), 2);
}

#[test]
fn a_domain_ends_its_fight_sooner() {
    let mut combat = after_a_hit(&[(500, true)]);
    combat.command(600, p().domain_end.command, &[]);
    kill(&mut combat, 650);
    let hp = combat.fights[0].vitals.last().unwrap();
    assert_eq!((hp.at, hp.value), (650, 0.0));
    combat.command(1500, p().engaged.command, &engaged(&[]));
    assert!(!over(&combat, 1600));
    assert!(over(&combat, 1601));
    hit_another(&mut combat, 1700, ODETTE);
    assert_eq!(combat.fights.len(), 2);

    // A last hit just after it, then the enemy is still there.
    let mut more = after_a_hit(&[(500, true)]);
    more.command(600, p().domain_end.command, &[]);
    hit_another(&mut more, 900, ODETTE);
    assert!(over(&more, 1601));
    hit_another(&mut more, 3000, ODETTE);
    assert!(!over(&more, 5000));
    assert_eq!(more.fights.len(), 1);
}

#[test]
fn the_same_enemy_back_continues_the_fight() {
    let mut combat = after_a_hit(&[(500, true), (1500, false)]);
    combat.settle(20_000);
    assert!(combat.over());
    // Moves made in between belong to the fight too.
    let depot = aaru_core::account::gear::depot(15001).unwrap();
    let skill = int(p().cast.skill, u64::from(depot.skills[1]));
    combat.command(20_000, p().cast.command, &skill);
    assert_eq!(fights_with_a_hit_at(&combat, 21_000), 1);
    assert_eq!(fights_with_a_hit_at(&combat, 61_000), 2);

    combat.command(21_000, p().engaged.command, &engaged(&[SLIME]));
    assert!(!combat.over());
    assert_eq!(combat.fights[0].casts.last().unwrap().at, 20_000);
    let mut combat = after_a_hit(&[(500, true), (1500, false)]);
    combat.command(21_000, p().engaged.command, &engaged(&[OTHER]));
    assert!(combat.over());
    hit_another(&mut combat, 21_000, ODETTE);
    assert_eq!(combat.fights.len(), 2);
}

#[test]
fn another_team_against_the_same_enemy_is_another_fight() {
    let alone = group(
        p().team.member,
        &[group(p().team.entity, &avatar(ODETTE, 10000150))],
    );
    let mut combat = after_a_hit(&[(500, true), (1500, false)]);
    let mut late = combat.clone();
    late.settle(20_000);
    for (fled, at) in [(&mut combat, 3000), (&mut late, 21_000)] {
        fled.command(at, p().team.command, &alone);
        assert!(fled.over());
        fled.command(at + 1000, p().engaged.command, &engaged(&[SLIME]));
        assert_eq!(fights_with_a_hit_at(fled, at + 2000), 2);
    }

    // The same team announced again changes nothing.
    let mut combat = after_a_hit(&[(500, true), (1500, false)]);
    let member = |e, id| group(p().team.member, &[group(p().team.entity, &avatar(e, id))]);
    let same = [member(ODETTE, 10000150), member(DANICA, 10000147)].concat();
    combat.command(3000, p().team.command, &same);
    assert_eq!(fights_with_a_hit_at(&combat, 20_000), 1);
}

#[test]
fn an_enemy_back_to_full_hp_is_another_fight() {
    let props = |hp: f32| {
        let prop = |id, value| {
            let prop = [int(p().prop.id, id), float(p().prop.value, value)];
            group(p().props.prop, &prop)
        };
        let props = [prop(PROP_HP, hp), prop(PROP_MAX_HP, 1000.0)];
        [props.concat(), int(p().props.entity, SLIME)].concat()
    };
    let mut combat = after_a_hit(&[(500, true)]);
    combat.command(600, p().props.command, &props(400.0));
    // Healing in the middle of a fight does not end it.
    let mut healed = combat.clone();
    healed.command(700, p().props.command, &props(1000.0));
    healed.command(1500, p().engaged.command, &engaged(&[SLIME]));
    assert_eq!(fights_with_a_hit_at(&healed, 2000), 1);

    combat.command(1500, p().engaged.command, &engaged(&[]));
    // It goes home at once, while the fight could still go on.
    let mut home = combat.clone();
    home.command(3700, p().props.command, &props(1000.0));
    assert!(home.over());
    assert_eq!(home.fights[0].enemies[&SLIME].hp, Some(400.0));
    home.command(20_000, p().engaged.command, &engaged(&[SLIME]));
    assert_eq!(fights_with_a_hit_at(&home, 21_000), 2);

    // Or away from the player, who only learns it on the way back.
    combat.command(20_000, p().engaged.command, &engaged(&[]));
    let mut wounded = combat.clone();
    wounded.command(21_000, p().props.command, &props(600.0));
    assert_eq!(fights_with_a_hit_at(&wounded, 22_000), 1);

    combat.command(21_000, p().props.command, &props(1000.0));
    combat.command(22_000, p().engaged.command, &engaged(&[SLIME]));
    assert!(combat.over());
    combat.command(22_500, p().props.command, &props(900.0));
    assert_eq!(fights_with_a_hit_at(&combat, 23_000), 2);
}

#[test]
fn a_loading_screen_ends_a_fight_for_good() {
    let mut combat = after_a_hit(&[(500, true)]);
    combat.command(1000, p().scene.command, &int(p().scene.id, 3));
    combat.command(2000, p().engaged.command, &engaged(&[SLIME]));
    assert!(combat.over());
    assert_eq!(fights_with_a_hit_at(&combat, 2000), 2);
}

#[test]
fn waves_of_an_abyss_chamber_are_one_fight() {
    let chamber = |chamber| Some(Endgame::Abyss { floor: 12, chamber });
    let mut combat = combat();
    combat.endgame = chamber(1);
    let first = hit(ODETTE, SLIME, 100.0, 1, &[]);
    combat.command(0, p().combat.command, &first);
    kill(&mut combat, 100);
    combat.command(500, p().engaged.command, &engaged(&[]));
    combat.settle(90_000);
    assert!(combat.over());

    let mut wave = combat.clone();
    hit_another(&mut wave, 90_000, ODETTE);
    assert_eq!(wave.fights.len(), 1);
    assert!(!over(&wave, 91_000), "the earlier pause no longer counts");

    let mut next_chamber = combat.clone();
    next_chamber.endgame = chamber(2);
    hit_another(&mut next_chamber, 90_000, ODETTE);
    assert_eq!(next_chamber.fights.len(), 2);

    // The second half has another team.
    let member = group(
        p().team.member,
        &[group(p().team.entity, &avatar(ODETTE, 10000150))],
    );
    combat.command(89_000, p().team.command, &member);
    hit_another(&mut combat, 90_000, ODETTE);
    assert_eq!(combat.fights.len(), 2);
}

#[test]
fn the_halves_of_an_abyss_chamber_are_two_fights() {
    const MAVUIKA: u64 = 134226711;
    let team = |e, id| {
        let member = [group(p().team.entity, &avatar(e, id))];
        group(p().team.member, &member)
    };
    let mut combat = after_a_hit(&[(500, true)]);
    combat.endgame = Some(Endgame::Abyss {
        floor: 12,
        chamber: 1,
    });
    kill(&mut combat, 600);
    // As seen in game: the second team comes at once, a last hit of the first after it, then the
    // empty list, less than 5 s before the next hit.
    let second = team(MAVUIKA, 10000106);
    combat.command(603, p().team.command, &second);
    let last = hit(ODETTE, SLIME, 50.0, 9, &[]);
    combat.command(769, p().combat.command, &last);
    combat.command(1400, p().engaged.command, &engaged(&[]));
    assert!(over(&combat, 1700));
    hit_another(&mut combat, 6397, MAVUIKA);
    assert_eq!(combat.fights.len(), 2);
    let [first, next] = [&combat.fights[0], &combat.fights[1]];
    assert_eq!((first.hits.len(), first.team.len()), (2, 2));
    assert_eq!(next.team, [10000106]);
    assert!(next.hits.iter().all(|hit| hit.attacker == MAVUIKA));

    // Told again during the half, it changes nothing.
    combat.command(7000, p().team.command, &second);
    hit_monster(&mut combat, 8000, MAVUIKA, 20011001);
    assert_eq!(combat.fights.len(), 2);
}

#[test]
fn a_fight_lasts_while_the_boss_cannot_be_hit() {
    let lists: Vec<_> = (0..70).map(|s| (s * 1000, true)).collect();
    assert_eq!(fights_with_a_hit_at(&after_a_hit(&lists[..40]), 40_000), 1);
    // Running past enemies for a minute is not a fight.
    assert_eq!(fights_with_a_hit_at(&after_a_hit(&lists), 70_000), 2);
}

#[test]
fn a_victory_screen_does_not_delay_the_end() {
    // The list stops without its empty message.
    let mut combat = after_a_hit(&[(500, true)]);
    assert!(!over(&combat, 6000));
    assert!(over(&combat, 11_000));
    kill(&mut combat, 600);
    assert!(over(&combat, 6000));
}

#[test]
fn an_enemy_the_game_never_lists_keeps_the_usual_delay() {
    let mut combat = combat();
    // The end of something else, before this fight.
    combat.command(0, p().engaged.command, &engaged(&[]));
    let first = hit(ODETTE, SLIME, 100.0, 1, &[]);
    combat.command(1000, p().combat.command, &first);
    assert!(!over(&combat, 10_000));
    assert!(over(&combat, 12_000));
}

#[test]
fn tells_a_held_skill_from_a_tapped_one() {
    const MAVUIKA: u64 = 134226711;
    const YELAN: u64 = 134226712;
    let p = p();
    let mut combat = Combat::default();
    let member = |e, id| group(p.team.member, &[group(p.team.entity, &avatar(e, id))]);
    let team = [member(MAVUIKA, 10000106), member(YELAN, 10000060)].concat();
    combat.command(0, p.team.command, &team);
    let added = [
        (MAVUIKA, "Avatar_Mavuika_ElementalArt", 20),
        (YELAN, "Avatar_Yelan_ElementalArt_Check", 17),
    ];
    for (entity, name, number) in added {
        let data = group(p.abilities.added, &ability(name, number));
        let entry = [
            int(p.abilities.entity, entity),
            group(p.abilities.data, &[data]),
        ];
        let entry = group(p.abilities.entry, &entry);
        combat.command(0, p.abilities.command, &entry);
    }
    let press = |skill| int(p.cast.skill, skill);
    let step = |entity, number, step, ended| {
        let head = [int(p.effect.number, number), int(p.effect.step, step)];
        let entry = [
            int(p.reaction.kind, p.effect.kind),
            int(p.reaction.target, entity),
            group(p.effect.head, &head),
            group(p.reaction.data, &[int(p.effect.ended, ended)]),
        ];
        group(p.reaction.entry, &entry)
    };
    // As seen in game, on 2026-12-28.
    combat.command(1000, p.cast.command, &press(11062));
    combat.command(1218, p.reaction.command, &step(MAVUIKA, 20, 6, 0));
    combat.command(1406, p.reaction.command, &step(MAVUIKA, 20, 5, 0));
    combat.command(3000, p.cast.command, &press(10607));
    combat.command(3248, p.reaction.command, &step(YELAN, 17, 8, 0));
    // She lets go: not another skill.
    combat.command(5500, p.cast.command, &press(10609));
    combat.command(6000, p.cast.command, &press(11069));
    combat.command(6108, p.reaction.command, &step(MAVUIKA, 20, 2, 0));
    // The end of the one held before.
    combat.command(6200, p.reaction.command, &step(MAVUIKA, 20, 5, 1));

    let attempt = combat.attempt(6500).unwrap();
    let held: Vec<_> = attempt.casts.iter().map(|c| (c.avatar, c.held)).collect();
    let expected = [(10000106, true), (10000060, true), (10000106, false)];
    assert_eq!(held, expected);
}

/// A step of an effect put on `target`: its number on them, then who did it, with which of
/// their abilities.
fn buff(target: u64, instance: u64, caster: u64, number: u64, step: u64, data: &[u8]) -> Vec<u8> {
    let head = [
        int(p().effect.instance, instance),
        int(p().effect.number, number),
        int(p().effect.step, step),
        if caster == target {
            Vec::new()
        } else {
            int(p().effect.caster, caster)
        },
    ];
    let entry = [
        int(p().reaction.kind, p().effect.kind),
        int(p().reaction.target, target),
        group(p().effect.head, &head),
        group(p().reaction.data, &[data.to_vec()]),
    ];
    group(p().reaction.entry, &entry)
}

/// What is left of an effect, in percent, and how much goes away each second.
fn timer(target: u64, instance: u64, left: f32, rate: f32) -> Vec<u8> {
    let mut data = vec![float(p().effect.left, left)];
    if rate > 0.0 {
        data.push(float(p().effect.rate, rate));
    }
    let entry = [
        int(p().reaction.kind, p().effect.timer),
        int(p().reaction.target, target),
        group(p().effect.head, &[int(p().effect.instance, instance)]),
        group(p().reaction.data, &data),
    ];
    group(p().reaction.entry, &entry)
}

fn buff_end(target: u64, instance: u64) -> Vec<u8> {
    let entry = [
        int(p().reaction.kind, p().effect.kind),
        int(p().reaction.target, target),
        group(p().effect.head, &[int(p().effect.instance, instance)]),
        group(p().reaction.data, &[int(p().effect.ended, 1)]),
    ];
    group(p().reaction.entry, &entry)
}

fn changes(effect: &str, stats: &[(&str, f32)]) -> Vec<u8> {
    let name = |field, name| group(field, &[int(p().effect.effect_hash, hash(name))]);
    let mut data = name(p().effect.effect, effect);
    for (stat, value) in stats {
        let value = float(p().effect.property_value, *value);
        let property = [value, name(p().effect.property_name, stat)];
        data.extend(group(p().effect.property, &property));
    }
    data
}

const BENNETT_BURST: &str = "Avatar_Bennett_ElementalBurst_Gadget";

#[test]
fn follows_who_buffs_whom() {
    let mut combat = combat();
    let reports = p().reaction.command;
    // Before the fight, and still there when it starts. The second stat changes nothing.
    let stats = [
        ("Actor_AttackExtraDelta", 600.0),
        ("Actor_FireAddHurtDelta", 0.0),
    ];
    let start = buff(ODETTE, 7, DANICA, 3, 2, &changes(BENNETT_BURST, &stats));
    combat.command(500, reports, &start);
    // Over before the fight.
    let over = buff(DANICA, 8, DANICA, 3, 2, &changes(BENNETT_BURST, &stats));
    combat.command(500, reports, &over);
    combat.command(600, reports, &buff_end(DANICA, 8));

    let hits = |combat: &mut Combat, at, stamp| {
        let body = hit(ODETTE, SLIME, 100.0, stamp, &[]);
        combat.command(at, p().combat.command, &body);
    };
    hits(&mut combat, 1000, 1);
    // Taken off and put back at once: it goes on.
    combat.command(2000, reports, &buff_end(ODETTE, 7));
    let again = buff(ODETTE, 9, DANICA, 3, 2, &changes(BENNETT_BURST, &stats));
    combat.command(2050, reports, &again);
    hits(&mut combat, 2100, 2);
    combat.command(3000, reports, &buff_end(ODETTE, 9));
    hits(&mut combat, 3100, 3);

    let fight = &combat.fights[0];
    let [buff] = &fight.buffs[..] else {
        panic!("{:?}", fight.buffs);
    };
    assert_eq!((buff.at, buff.end, buff.target), (500, Some(3000), ODETTE));
    assert_eq!(buff.source.entity(), Some(DANICA));
    assert_eq!(buff.name(Lang::English), Some("Fantastic Voyage"));
    assert_eq!(buff.stats, [(Stat::Atk, Some(600.0))]);
    let on = |i: usize| fight.hit_buffs(&fight.hits[i]).map(|lines| lines.len());
    assert_eq!([on(0), on(1), on(2)], [[1, 0], [1, 0], [0, 0]]);
    let [line] = &fight.buff_lines(ODETTE, 3100)[..] else {
        panic!("one line");
    };
    // Given before the first hit, and still there.
    assert_eq!(line.spans, [(500, 3000)]);

    let names = Names::load(Lang::English).unwrap();
    let text = exported(fight, &names, false).unwrap().unwrap();
    let file: serde_json::Value = serde_json::from_str(&text).unwrap();
    let events = file["events"].as_array().unwrap();
    let buffs: Vec<_> = events.iter().filter(|e| e["type"] == "buff").collect();
    let expected = serde_json::json!({
        "t": -500, "type": "buff", "until": 2000, "from": "c1", "to": "c2",
        "origin": "burst", "ability": BENNETT_BURST,
        "stats": [{ "stat": "atk", "value": 600.0 }]
    });
    assert_eq!(buffs, [&expected]);
}

/// A support comes in and leaves at once to pass a buff on, before anyone hits.
#[test]
fn keeps_the_changes_of_character_before_the_first_hit() {
    let mut combat = combat();
    let appear = |combat: &mut Combat, at, entity, id| {
        let appear = group(p().appear.entity, &avatar(entity, id));
        combat.command(at, p().appear.command, &appear);
    };
    let (odette, danica) = (10000150, 10000147);
    let strike = |combat: &mut Combat, at, stamp| {
        let body = hit(ODETTE, SLIME, 100.0, stamp, &[]);
        combat.command(at, p().combat.command, &body);
    };
    let reports = p().reaction.command;
    appear(&mut combat, 1000, DANICA, danica);
    appear(&mut combat, 2000, ODETTE, odette);
    appear(&mut combat, 50_000, DANICA, danica);
    appear(&mut combat, 57_000, ODETTE, odette);
    let given = changes(BENNETT_BURST, &[("Actor_AttackExtraDelta", 600.0)]);
    combat.command(57_010, reports, &buff(ODETTE, 7, DANICA, 3, 2, &given));
    strike(&mut combat, 60_000, 1);
    strike(&mut combat, 61_000, 2);

    let fight = &combat.fights[0];
    // Too old: only who was there when the opening began.
    assert_eq!(fight.field, [(50_000, DANICA), (57_000, ODETTE)]);
    let stays = gcsim::stays_so_far(fight, false, 61_000);
    let told: Vec<_> = stays.iter().map(|s| (s.avatar, s.words.len())).collect();
    assert_eq!(told, [(danica, 0), (odette, 0)]);
    // The buff shows from when it was given, while time and DPS start on the first hit.
    assert_eq!(fight.opening(), Some(57_010));
    assert_eq!(
        fight.buff_lines(ODETTE, 61_000)[0].spans,
        [(57_010, 61_000)]
    );
    assert_eq!((fight.started(), fight.seconds()), (Some(60_000), 1.0));
    assert_eq!(fight.hit_buffs(&fight.hits[0])[0].len(), 1);
    // Over before the first hit, a buff is no use; changing character alone neither.
    let mut alone = fight.clone();
    alone.buffs[0].end = Some(59_000);
    assert_eq!(alone.opening(), Some(60_000));

    // Between two waves, once the fight looks over: it may go on.
    combat.command(61_100, p().engaged.command, &engaged(&[]));
    combat.settle(70_000);
    assert!(combat.over());
    combat.command(71_000, reports, &buff_end(ODETTE, 7));
    appear(&mut combat, 72_000, DANICA, danica);
    combat.command(72_500, reports, &buff(ODETTE, 9, DANICA, 3, 2, &given));
    appear(&mut combat, 73_000, ODETTE, odette);
    strike(&mut combat, 75_000, 3);
    let [fight] = combat.fights.make_contiguous() else {
        panic!("the same fight");
    };
    assert_eq!(fight.field[2..], [(72_000, DANICA), (73_000, ODETTE)]);
    let buffs: Vec<_> = fight.buffs.iter().map(|b| (b.at, b.end)).collect();
    assert_eq!(buffs, [(57_010, Some(71_000)), (72_500, None)]);
}

/// As seen on 7.3 with the Radiant Moongecko.
#[test]
fn names_what_an_enemy_puts_on_a_character() {
    const COCOON: &str = "Monster_Magbeast_Gecko_01_Stage01_MagnetAttack";
    let mut combat = combat();
    let reports = p().reaction.command;
    let lowered = [
        ("Actor_CriticalDelta", -1.0),
        ("Actor_HealedAddDelta", -0.4),
    ];
    let start = buff(ODETTE, 7, SLIME, 3, 7, &changes(COCOON, &lowered));
    combat.command(500, reports, &start);
    let body = hit(ODETTE, SLIME, 100.0, 1, &[]);
    combat.command(1000, p().combat.command, &body);
    combat.command(2000, reports, &buff_end(ODETTE, 7));
    let raised = changes(COCOON, &[("Actor_CriticalDelta", 0.15)]);
    combat.command(2000, reports, &buff(ODETTE, 8, SLIME, 3, 2, &raised));

    let lines = combat.fights[0].buff_lines(ODETTE, 3000);
    let [cocoon, after] = &lines[..] else {
        panic!("{lines:?}");
    };
    assert!(matches!(cocoon.buff.source, Source::Monster(_)));
    assert_eq!(cocoon.buff.name(Lang::English), Some("Radiant Cocoon"));
    // The packets only tell the last two.
    let expected = [
        (Stat::Damage, Some(-0.5)),
        (Stat::CritRate, Some(-1.0)),
        (Stat::HealingReceived, Some(-0.4)),
    ];
    assert_eq!(cocoon.stats, expected);
    assert!(cocoon.lowers());
    assert_eq!(after.buff.name(Lang::English), None);
    let expected = [(Stat::Damage, Some(0.5)), (Stat::CritRate, Some(0.15))];
    assert_eq!(after.stats, expected);
    assert!(!after.lowers());
}

fn named(name: &str, value: f32) -> [Vec<u8>; 2] {
    let id = int(p().ability.name_hash, hash(name));
    let value = float(p().ability.param_value, value);
    [group(p().ability.param_name, &[id]), value]
}

fn param(name: &str, value: f32) -> Vec<u8> {
    group(p().ability.param, &named(name, value))
}

#[test]
fn works_out_what_a_character_gives_itself() {
    let mut combat = combat();
    let mut added = ability(BENNETT_BURST, 3).concat();
    added.extend(param("AttackUpRatio", 0.5));
    added.extend(param("Bennett_WarmField_BaseAttack", 800.0));
    let entry = [
        int(p().abilities.entity, DANICA),
        group(p().abilities.data, &[group(p().abilities.added, &[added])]),
    ];
    let command = p().abilities.command;
    combat.command(0, command, &group(p().abilities.entry, &entry));
    let body = hit(DANICA, SLIME, 100.0, 1, &[]);
    combat.command(1000, p().combat.command, &body);
    // Constellation 6 comes with an amount that was not sent.
    for (instance, step) in [(1, 2), (2, 0)] {
        let start = buff(DANICA, instance, DANICA, 3, step, &[]);
        combat.command(1100, p().reaction.command, &start);
    }
    let fight = &combat.fights[0];
    let stats: Vec<_> = fight.buffs.iter().flat_map(|b| b.stats.clone()).collect();
    let pyro = Stat::ElementDamage(Element::Pyro);
    assert_eq!(stats, [(Stat::Atk, Some(400.0)), (pyro, None)]);
}

/// Bennett in his own zone when it appears.
#[test]
fn a_zone_gives_to_those_already_in_it() {
    const ZONE: u64 = 7001;
    let mut combat = combat();
    let mut added = ability(BENNETT_BURST, 3).concat();
    added.extend(param("AttackUpRatio", 0.5));
    added.extend(param("Bennett_WarmField_BaseAttack", 800.0));
    let added = [
        int(p().abilities.entity, ZONE),
        group(p().abilities.data, &[group(p().abilities.added, &[added])]),
    ];
    let start = [
        int(p().reaction.kind, p().effect.kind),
        int(p().reaction.target, DANICA),
        group(
            p().effect.head,
            &[
                int(p().effect.instance, 1),
                int(p().effect.number, 3),
                int(p().effect.step, 2),
                int(p().effect.caster, ZONE),
            ],
        ),
        group(p().reaction.data, &[changes(BENNETT_BURST, &[])]),
    ];
    let added = group(p().abilities.entry, &added);
    combat.command(800, p().abilities.command, &added);
    let start = group(p().first_effects.entry, &start);
    combat.command(900, p().first_effects.command, &start);
    let body = hit(DANICA, SLIME, 100.0, 1, &[]);
    combat.command(1000, p().combat.command, &body);
    let fight = &combat.fights[0];
    let stats: Vec<_> = fight.buffs.iter().flat_map(|b| b.stats.clone()).collect();
    assert_eq!(stats, [(Stat::Atk, Some(400.0))]);
}

#[test]
fn follows_a_bonus_that_grows() {
    const BURST: &str = "Avatar_Furina_ElementalBurst";
    let mut combat = combat();
    let mut added = ability(BURST, 3).concat();
    added.extend(param("AvatarChangeHP_Count", 0.0));
    added.extend(param("AvatarChangeHP_Count2DMGRatio", 0.0025));
    added.extend(param("AvatarChangeHP_Count2HealRatio", 0.001));
    let entry = [
        int(p().abilities.entity, DANICA),
        group(p().abilities.data, &[group(p().abilities.added, &[added])]),
    ];
    let entry = group(p().abilities.entry, &entry);
    combat.command(0, p().abilities.command, &entry);

    enter_field(&mut combat, 100, ODETTE, 10000150);
    // The step that does what follows, for 18 s.
    let change = [
        int(p().reaction.kind, p().ability.changed_param),
        int(p().reaction.target, DANICA),
        group(p().effect.head, &[int(p().effect.number, 3)]),
        group(p().reaction.data, &named("AvatarChangeHP_Duration", 18.0)),
    ];
    let change = group(p().reaction.entry, &change);
    combat.command(500, p().reaction.command, &change);
    let handler = buff(DANICA, 6, DANICA, 3, 7, &[]);
    combat.command(500, p().reaction.command, &handler);

    // The packets give the new count, then put the effect back on everyone. They only
    // tell the healing, and nothing at all for the caster.
    let reports = p().reaction.command;
    for (stamp, at, count) in [(1, 1000, 150.0), (2, 2000, 400.0)] {
        let head = [int(p().effect.number, 3)];
        let change = [
            int(p().reaction.kind, p().ability.changed_param),
            int(p().reaction.target, DANICA),
            group(p().effect.head, &head),
            group(p().reaction.data, &named("AvatarChangeHP_Count", count)),
        ];
        combat.command(at, reports, &group(p().reaction.entry, &change));
        for (target, instance) in [(ODETTE, 7), (DANICA, 8)] {
            combat.command(at, reports, &buff_end(target, instance));
            let told = changes(BURST, &[("Actor_HealedAddDelta", count * 0.001)]);
            let data = if target == DANICA { &[][..] } else { &told };
            let start = buff(target, instance, DANICA, 3, 14, data);
            combat.command(at, reports, &start);
        }
        for owner in [ODETTE, DANICA] {
            let body = hit(owner, SLIME, 100.0, stamp, &[]);
            combat.command(at + 100, p().combat.command, &body);
        }
    }
    // The ring does not start again with each count.
    let active = combat.active_buffs(9500);
    let [active] = &active[..] else {
        panic!("{active:?}");
    };
    let left = active.left.unwrap();
    assert_eq!((left.share, left.ms), (0.5, Some(9000)));
    assert!(active.stats.contains(&(Stat::Damage, Some(1.0))));
    let fight = &combat.fights[0];
    let bonus = |hit: &aaru_core::combat::Hit| {
        let [lines, _] = fight.hit_buffs(hit);
        let mut stats = lines.iter().flat_map(|line| &line.stats);
        stats.find_map(|(stat, value)| (*stat == Stat::Damage).then_some(*value)?)
    };
    let bonuses: Vec<_> = fight.hits.iter().filter_map(bonus).collect();
    assert_eq!(bonuses, [0.375, 0.375, 1.0, 1.0]);
    for target in [ODETTE, DANICA] {
        let lines = fight.buff_lines(target, 5000);
        let [line] = &lines[..] else {
            panic!("{lines:?}");
        };
        assert!(line.varies);
        assert_eq!(line.spans, [(1000, 5000)]);
        assert!(line.stats.contains(&(Stat::Damage, Some(1.0))));
        assert_eq!(
            line.buff.name(Lang::English),
            Some("Let the People Rejoice")
        );
    }
}

/// They come to the field: the buffs on them are the ones that count.
fn enter_field(combat: &mut Combat, at: i64, entity: u64, id: u64) {
    let body = group(p().appear.entity, &avatar(entity, id));
    combat.command(at, p().appear.command, &body);
}

#[test]
fn tells_what_is_left_of_the_buffs_on_the_field() {
    let mut combat = combat();
    enter_field(&mut combat, 100, DANICA, 10000147);
    let reports = p().reaction.command;
    let start = |combat: &mut Combat, at, target, instance, (effect, step), stat| {
        let caster = if target == DANICA { ODETTE } else { DANICA };
        let data = changes(effect, &[stat]);
        let start = buff(target, instance, caster, 3, step, &data);
        combat.command(at, reports, &start);
    };
    // Twenty seconds, then a zone that gives it again each second.
    let timed = ("Avatar_Citlali_ElementalArt_Handler", 15);
    let zone = (BENNETT_BURST, 2);
    let pyro = ("Actor_FireAddHurtDelta", 0.2);
    start(&mut combat, 1000, DANICA, 7, timed, pyro);
    let atk = ("Actor_AttackExtraDelta", 600.0);
    start(&mut combat, 1000, DANICA, 8, zone, atk);
    start(&mut combat, 1000, ODETTE, 9, zone, atk);
    let active = combat.active_buffs(6000);
    let [first, second] = &active[..] else {
        panic!("{active:?}");
    };
    let left = first.left.unwrap();
    assert_eq!((left.share, left.ms), (0.75, Some(15_000)));
    assert_eq!(first.buff.talent_image(), Some("UI_Talent_S_Citlali_04"));
    assert_eq!(second.left, None);
    assert_eq!(second.stats, [(Stat::Atk, Some(600.0))]);
    // Taken off, and soon put back: it never blinks, nor counts twice.
    combat.command(6000, reports, &buff_end(DANICA, 8));
    assert_eq!(combat.active_buffs(6100).len(), 2);
    let more = ("Actor_AttackExtraDelta", 700.0);
    start(&mut combat, 6100, DANICA, 10, zone, more);
    let active = combat.active_buffs(6200);
    assert_eq!(active[1].stats, [(Stat::Atk, Some(700.0))]);
    combat.command(6200, reports, &buff_end(DANICA, 10));
    assert_eq!(combat.active_buffs(6600).len(), 1);
    // Only the game takes it off, whatever the ring says: later, or sooner.
    assert_eq!(combat.active_buffs(22_000)[0].left, None);
    let own = |at, instance| {
        (
            at,
            buff(
                DANICA,
                instance,
                DANICA,
                3,
                timed.1,
                &changes(timed.0, &[pyro]),
            ),
        )
    };
    for (at, start) in [own(22_000, 11), own(30_000, 12)] {
        combat.command(at, reports, &start);
    }
    combat.command(30_000, reports, &buff_end(DANICA, 7));
    let active = combat.active_buffs(60_000);
    assert_eq!((active.len(), active[0].left), (1, None));
    combat.command(60_000, reports, &buff_end(DANICA, 11));
    combat.command(60_000, reports, &buff_end(DANICA, 12));
    assert_eq!(combat.active_buffs(60_400), []);
    start(&mut combat, 61_000, DANICA, 13, timed, pyro);
    assert_eq!(
        combat.active_buffs(62_000)[0].left.unwrap().ms,
        Some(19_000)
    );
    combat.command(62_000, reports, &buff_end(DANICA, 13));
    assert_eq!(combat.active_buffs(62_400), []);
}

#[test]
fn a_buff_that_never_stops_is_told_from_the_others() {
    let mut combat = combat();
    enter_field(&mut combat, 100, DANICA, 10000147);
    for (instance, effect, step) in [
        (7, "Avatar_Citlali_ElementalArt_Handler", 15),
        (8, BENNETT_BURST, 2),
    ] {
        let data = changes(effect, &[("Actor_AttackExtraDelta", 600.0)]);
        let start = buff(DANICA, instance, ODETTE, 3, step, &data);
        combat.command(1000, p().reaction.command, &start);
    }
    let lasting = |at| {
        let active = combat.active_buffs(at);
        [0, 1].map(|i| active[i].is_lasting(at))
    };
    assert_eq!(lasting(20_000), [false, false]);
    assert_eq!(lasting(32_000), [false, true]);
    // Its end, 20 s after its start, was never told.
    assert_eq!(lasting(50_000), [false, true]);
    assert_eq!(lasting(52_000), [true, true]);
}

#[test]
fn a_menu_stops_the_buffs() {
    let mut combat = combat();
    enter_field(&mut combat, 100, DANICA, 10000147);
    let give = |combat: &mut Combat, at, instance| {
        let effect = "Avatar_Citlali_ElementalArt_Handler";
        let data = changes(effect, &[("Actor_FireAddHurtDelta", 0.2)]);
        let start = buff(DANICA, instance, ODETTE, 3, 15, &data);
        combat.command(at, p().reaction.command, &start);
    };
    let menu = |combat: &mut Combat, at, open: bool| {
        let body = if open {
            int(p().menu.open, 1)
        } else {
            Vec::new()
        };
        combat.command(at, p().menu.command, &body);
    };
    let left = |combat: &Combat, at| combat.active_buffs(at)[0].left.unwrap();
    let list = |combat: &mut Combat, at| {
        combat.command(at, p().engaged.command, &engaged(&[SLIME]));
    };
    give(&mut combat, 1000, 7);
    menu(&mut combat, 6000, true);
    list(&mut combat, 6200);
    menu(&mut combat, 7000, true);
    let before = left(&combat, 6000);
    assert_eq!((before.share, before.ms), (0.75, Some(15_000)));
    assert_eq!(left(&combat, 40_000), before);
    menu(&mut combat, 46_000, false);
    assert_eq!(left(&combat, 46_000), before);
    assert_eq!(left(&combat, 51_000).ms, Some(10_000));
    // A second one adds up.
    menu(&mut combat, 51_000, true);
    menu(&mut combat, 52_000, false);
    assert_eq!(left(&combat, 52_000).ms, Some(10_000));
    menu(&mut combat, 53_000, true);
    list(&mut combat, 54_000);
    assert_eq!(left(&combat, 54_000).ms, Some(8_000));
    menu(&mut combat, 55_000, false);
    assert_eq!(left(&combat, 55_000).ms, Some(7_000));
    // The game still has the last word.
    menu(&mut combat, 56_000, true);
    combat.command(56_100, p().reaction.command, &buff_end(DANICA, 7));
    assert_eq!(combat.active_buffs(57_000), []);
}

/// A hit at 0 s and at 1 s, the pause from 2 s to 12 s, then a hit at 13 s.
fn paused_fight(listed_at: Option<i64>, during: impl Fn(&mut Combat)) -> Combat {
    let mut combat = combat();
    let list = |combat: &mut Combat, at| {
        combat.command(at, p().engaged.command, &engaged(&[SLIME]));
    };
    let menu = |combat: &mut Combat, at, body: &[u8]| {
        combat.command(at, p().menu.command, body);
    };
    for at in [0, 1000] {
        hit_another(&mut combat, at, ODETTE);
    }
    if let Some(at) = listed_at {
        list(&mut combat, at);
    }
    menu(&mut combat, 2000, &int(p().menu.open, 1));
    during(&mut combat);
    menu(&mut combat, 12_000, &[]);
    list(&mut combat, 12_500);
    hit_another(&mut combat, 13_000, ODETTE);
    combat
}

#[test]
fn a_pause_does_not_lower_the_dps() {
    let combat = paused_fight(Some(1500), |_| {});
    let [fight] = &combat.fights.iter().collect::<Vec<_>>()[..] else {
        panic!("{:?}", combat.fights);
    };
    assert_eq!(fight.pauses, [(2000, 12_000)]);
    assert_eq!(fight.seconds(), 3.0);
    // The same with every time moved, and nothing taken out twice.
    let played = fight.played();
    let times: Vec<_> = played.hits.iter().map(|h| h.at).collect();
    assert_eq!(times, [0, 1000, 3000]);
    assert_eq!((played.seconds(), played.dps()), (3.0, fight.dps()));
    assert_eq!(played.started(), fight.started());
    assert_eq!(*played.played(), *played);
    // One that comes after the last hit changes nothing.
    let mut after = combat.clone();
    after.command(14_000, p().menu.command, &int(p().menu.open, 1));
    after.command(20_000, p().menu.command, &[]);
    assert_eq!(after.fights[0].seconds(), 3.0);
}

#[test]
fn in_doubt_a_pause_still_counts() {
    let seconds = |combat: &Combat| combat.fights[0].seconds();
    // No enemy listed before it: nothing can prove that the game stopped.
    assert_eq!(seconds(&paused_fight(None, |_| {})), 13.0);
    // Other players: enemies go on.
    let others = |combat: &mut Combat| {
        combat.command(3000, p().engaged.command, &engaged(&[SLIME]));
    };
    assert_eq!(seconds(&paused_fight(Some(1500), others)), 13.0);
    // Its end was missed: the player attacks.
    let attack = |combat: &mut Combat| hit_another(combat, 8000, ODETTE);
    assert_eq!(seconds(&paused_fight(Some(1500), attack)), 13.0);
    // Too short to be sure.
    let short = |combat: &mut Combat| {
        combat.command(3500, p().menu.command, &[]);
    };
    assert_eq!(seconds(&paused_fight(Some(1500), short)), 13.0);
}

#[test]
fn shows_a_second_part_that_comes_later() {
    const SKILL: &str = "Avatar_Nicole_ElementalArt";
    let mut combat = combat();
    enter_field(&mut combat, 100, DANICA, 10000147);
    let mut added = ability(SKILL, 3).concat();
    added.extend(param("AttackUp_Dura", 20.0));
    let entry = [
        int(p().abilities.entity, ODETTE),
        group(p().abilities.data, &[group(p().abilities.added, &[added])]),
    ];
    let entry = group(p().abilities.entry, &entry);
    combat.command(0, p().abilities.command, &entry);
    let reports = p().reaction.command;
    let start = |combat: &mut Combat, at, instance, step, stats: &[(&str, f32)]| {
        let data = changes(SKILL, stats);
        let start = buff(DANICA, instance, ODETTE, 3, step, &data);
        combat.command(at, reports, &start);
    };
    // The step that lasts, then what it gives: 600 at once.
    start(&mut combat, 1000, 7, 13, &[]);
    start(
        &mut combat,
        1000,
        8,
        14,
        &[("Actor_AttackExtraDelta", 600.0)],
    );
    let amounts = |combat: &Combat, now| -> Vec<_> {
        let active = combat.active_buffs(now);
        let left = |a: &aaru_core::combat::Active| a.left.unwrap().ms.unwrap();
        active
            .iter()
            .map(|a| (a.stats[0].1.unwrap(), left(a)))
            .collect()
    };
    assert_eq!(amounts(&combat, 2000), [(600.0, 19_000)]);
    // After three seconds on the field, 300 more, until the same end.
    combat.command(4000, reports, &buff_end(DANICA, 8));
    start(
        &mut combat,
        4000,
        9,
        15,
        &[("Actor_AttackExtraDelta", 600.0)],
    );
    start(&mut combat, 4000, 10, 16, &[("Actor_AttackDelta", 300.0)]);
    let both = [(600.0, 17_000), (300.0, 17_000)];
    assert_eq!(amounts(&combat, 4000), both);
    // The step that lasts is given again: both follow, and so does what comes later.
    combat.command(10_000, reports, &timer(DANICA, 7, 100.0, 5.0));
    let both = [(600.0, 20_000), (300.0, 20_000)];
    assert_eq!(amounts(&combat, 10_000), both);
    combat.command(25_000, reports, &buff_end(DANICA, 9));
    start(
        &mut combat,
        25_000,
        11,
        15,
        &[("Actor_AttackExtraDelta", 600.0)],
    );
    assert_eq!(amounts(&combat, 25_000).len(), 2);
    assert!(amounts(&combat, 25_000).iter().all(|(_, ms)| *ms == 5000));
}

/// Every half second, her weapon gives the half meant for those off the field and takes it off
/// at once.
#[test]
fn nicoles_weapon_does_not_blink() {
    const WEAPON: &str = "Weapon_Catalyst_Nicole";
    let mut combat = combat();
    enter_field(&mut combat, 100, DANICA, 10000147);
    let mut added = ability(WEAPON, 3).concat();
    for (name, value) in [
        ("BuffDura", 20.0),
        ("BuffRatio", 0.26),
        ("BuffRatio_Hexenzirkel", 0.13),
    ] {
        added.extend(param(name, value));
    }
    let entry = [
        int(p().abilities.entity, DANICA),
        group(p().abilities.data, &[group(p().abilities.added, &[added])]),
    ];
    let entry = group(p().abilities.entry, &entry);
    combat.command(0, p().abilities.command, &entry);
    let reports = p().reaction.command;
    let start = |combat: &mut Combat, at, instance, step| {
        let start = buff(DANICA, instance, DANICA, 3, step, &changes(WEAPON, &[]));
        combat.command(at, reports, &start);
    };
    let shown = |combat: &Combat, now| -> Vec<_> {
        let active = combat.active_buffs(now);
        let left = |a: &aaru_core::combat::Active| a.left.and_then(|left| left.ms);
        active.iter().map(|a| (a.stats[0].1, left(a))).collect()
    };
    start(&mut combat, 1000, 7, 3);
    start(&mut combat, 1000, 8, 9);
    for (instance, at) in (9..).zip((1500..20_900).step_by(500)) {
        start(&mut combat, at, instance, 5);
        combat.command(at, reports, &buff_end(DANICA, instance));
        for now in [at, at + 100, at + 400] {
            assert_eq!(shown(&combat, now), [(Some(0.26), Some(21_000 - now))]);
        }
    }
    // The game tells this one in seconds: the ring stays that of 20 s, also for what follows.
    combat.command(16_000, reports, &timer(DANICA, 7, 5.0, 1.0));
    let share = |combat: &Combat| combat.active_buffs(16_000)[0].left.map(|l| l.share);
    assert_eq!(share(&combat), Some(0.25));
    start(&mut combat, 16_000, 61, 9);
    assert_eq!(share(&combat), Some(0.25));
    // Hits slow it down, then it goes on: also for what comes meanwhile.
    combat.command(16_000, reports, &timer(DANICA, 7, 5.0, 0.01));
    assert_eq!(share(&combat), Some(0.25));
    start(&mut combat, 16_000, 62, 9);
    assert_eq!(share(&combat), Some(0.25));
    combat.command(16_000, reports, &timer(DANICA, 7, 5.0, 1.0));
    assert_eq!(share(&combat), Some(0.25));
    // The last one stays a little, until both end.
    start(&mut combat, 20_900, 60, 5);
    assert_eq!(shown(&combat, 20_950), [(Some(0.26), Some(50))]);
    combat.command(21_000, reports, &buff_end(DANICA, 60));
    combat.command(21_000, reports, &buff_end(DANICA, 8));
    combat.command(21_000, reports, &buff_end(DANICA, 61));
    combat.command(21_000, reports, &buff_end(DANICA, 62));
    assert_eq!(shown(&combat, 21_100), [(Some(0.26), None)]);
    assert_eq!(shown(&combat, 21_300), []);
}

#[test]
fn a_buff_given_again_starts_its_ring_again() {
    let mut combat = combat();
    enter_field(&mut combat, 100, DANICA, 10000147);
    let reports = p().reaction.command;
    let pyro = [("Actor_FireAddHurtDelta", 0.2)];
    // One of twenty seconds, and a zone.
    let data = changes("Avatar_Citlali_ElementalArt_Handler", &pyro);
    combat.command(1000, reports, &buff(DANICA, 7, ODETTE, 3, 15, &data));
    let data = changes(BENNETT_BURST, &[("Actor_AttackExtraDelta", 600.0)]);
    combat.command(1000, reports, &buff(DANICA, 8, ODETTE, 3, 2, &data));
    let left = |combat: &Combat, at| combat.active_buffs(at)[0].left.map(|l| (l.share, l.ms));
    assert_eq!(left(&combat, 16_000), Some((0.25, Some(5_000))));
    combat.command(16_000, reports, &timer(DANICA, 7, 100.0, 5.0));
    assert_eq!(left(&combat, 16_000), Some((1.0, Some(20_000))));
    assert_eq!(left(&combat, 26_000), Some((0.5, Some(10_000))));
    // Hits slow it down, then it goes on.
    combat.command(26_000, reports, &timer(DANICA, 7, 50.0, 0.5));
    assert_eq!(left(&combat, 28_000).map(|(share, _)| share), Some(0.49));
    combat.command(28_000, reports, &timer(DANICA, 7, 49.0, 5.0));
    assert_eq!(left(&combat, 28_000), Some((0.49, Some(9_800))));
    // Told as the game stops: nothing is lost in the menu.
    combat.command(28_000, p().menu.command, &int(p().menu.open, 1));
    combat.command(28_300, reports, &timer(DANICA, 7, 49.0, 5.0));
    combat.command(40_000, p().menu.command, &[]);
    assert_eq!(left(&combat, 40_000), Some((0.49, Some(9_800))));
    // Not a time: a gauge, one of another target, and a zone.
    combat.command(40_000, reports, &timer(DANICA, 7, 10.0, 0.0));
    combat.command(40_000, reports, &timer(ODETTE, 7, 10.0, 5.0));
    combat.command(40_000, reports, &timer(DANICA, 8, 100.0, 100.0));
    assert_eq!(left(&combat, 40_000), Some((0.49, Some(9_800))));
    assert_eq!(combat.active_buffs(40_000)[1].left, None);
}

#[test]
fn a_new_loading_screen_forgets_the_buffs() {
    let mut combat = combat();
    let burst = changes(BENNETT_BURST, &[("Actor_AttackExtraDelta", 600.0)]);
    let reports = p().reaction.command;
    for target in [ODETTE, SLIME] {
        let start = buff(target, 7, DANICA, 3, 2, &burst);
        combat.command(500, reports, &start);
    }
    let body = hit(ODETTE, SLIME, 100.0, 1, &[]);
    combat.command(1000, p().combat.command, &body);
    assert_eq!(combat.fights[0].buffs.len(), 2);

    // Their end is never sent.
    combat.command(2000, p().scene.command, &int(p().scene.id, 3));
    let member = group(p().team.entity, &avatar(ODETTE, 10000150));
    let team = group(p().team.member, &[member]);
    combat.command(2100, p().team.command, &team);
    let body = hit(ODETTE, SLIME, 100.0, 2, &[]);
    combat.command(3000, p().combat.command, &body);
    assert_eq!(combat.fights.len(), 2);
    assert_eq!(combat.fights[1].buffs, []);
    assert_eq!(combat.fights[0].buffs.len(), 2);
}

#[test]
fn enemies_are_weakened_for_the_right_element() {
    let mut combat = combat();
    let element = |element| int(p().hit.element, element);
    let shred = changes("Unknown_Effect", &[("Actor_FireSubHurtDelta", -0.4)]);
    let start = buff(SLIME, 4, DANICA, 3, 0, &shred);
    combat.command(500, p().reaction.command, &start);
    for (stamp, id) in [(1, 1), (2, 2)] {
        let body = hit(ODETTE, SLIME, 100.0, stamp, &[element(id)]);
        combat.command(1000, p().combat.command, &body);
    }
    let fight = &combat.fights[0];
    let pyro = |i: usize| fight.hits[i].element == Element::Pyro;
    let on = |i: usize| fight.hit_buffs(&fight.hits[i])[1].len();
    assert_eq!(
        [(pyro(0), on(0)), (pyro(1), on(1))],
        [(true, 1), (false, 0)]
    );
    // Shown without a name when the game's data does not have it.
    assert_eq!(fight.buffs[0].name(Lang::English), None);
}

const PYROSLINGER: u64 = 23010601;

/// A Pyroslinger with these affixes, hit once at 1000.
fn pyroslinger(affixes: &[u64]) -> Combat {
    let mut combat = combat();
    let mut kind = vec![int(p().entity.monster_id, PYROSLINGER)];
    kind.extend(affixes.iter().map(|a| int(p().entity.monster_affix, *a)));
    let mut body = vec![int(p().entity.id, OTHER), group(p().entity.monster, &kind)];
    body.extend(PROP_RESISTS.iter().map(|id| {
        let prop = [int(p().prop.id, *id), float(p().prop.value, 0.1)];
        group(p().entity.prop, &prop)
    }));
    combat.command(0, p().appear.command, &group(p().appear.entity, &body));
    combat.command(1000, p().combat.command, &hit(ODETTE, OTHER, 10.0, 1, &[]));
    combat
}

/// The game only tells the place of the effect among the enemy's own: its armour is the
/// fourth, step 5.
#[test]
fn an_armoured_enemy_resists_more() {
    // An affix with an effect of its own, put before the others, shifts them all.
    for (affixes, number) in [(&[][..], 5), (&[1073, 2001], 6)] {
        let mut combat = pyroslinger(affixes);
        let armour = buff(OTHER, 7, OTHER, number, 5, &[]);
        combat.command(2000, p().reaction.command, &armour);
        combat.command(2500, p().combat.command, &hit(ODETTE, OTHER, 2.0, 2, &[]));
        combat.command(3000, p().reaction.command, &buff_end(OTHER, 7));
        combat.command(3500, p().combat.command, &hit(ODETTE, OTHER, 10.0, 3, &[]));
        let fight = &combat.fights[0];
        let at = |at| fight.resists(OTHER, at);
        assert_eq!(
            [at(1000), at(2500), at(3500)],
            [Some([0.1; 8]), Some([1.1; 8]), Some([0.1; 8])]
        );
        let on_enemy = |i: usize| fight.hit_buffs(&fight.hits[i])[1].len();
        assert_eq!([on_enemy(0), on_enemy(1), on_enemy(2)], [0, 1, 0]);
    }
}

/// The game tells 10% for each element: the rest is in its data. Checked on a Cryo Primo
/// Geovishap in a shared fight.
#[test]
fn some_enemies_always_resist_their_element_more() {
    for (kind, place, resist) in [(26050301, 5, 0.3), (26050101, 2, 0.3), (20040101, 4, 0.1)] {
        let mut combat = combat();
        let kind = [int(p().entity.monster_id, kind)];
        let mut body = vec![int(p().entity.id, OTHER), group(p().entity.monster, &kind)];
        body.extend(PROP_RESISTS.iter().map(|id| {
            let prop = [int(p().prop.id, *id), float(p().prop.value, 0.1)];
            group(p().entity.prop, &prop)
        }));
        combat.command(0, p().appear.command, &group(p().appear.entity, &body));
        combat.command(1000, p().combat.command, &hit(ODETTE, OTHER, 2.0, 1, &[]));
        let mut expected = [0.1; 8];
        expected[place] = resist;
        assert_eq!(combat.fights[0].resists(OTHER, 1000), Some(expected));
    }
}

/// A Cryo Regisvine appears protected: told apart from the rest, before any hit.
#[test]
fn an_enemy_can_appear_protected() {
    let mut combat = combat();
    let kind = [int(p().entity.monster_id, 26020101)];
    let mut body = vec![int(p().entity.id, OTHER), group(p().entity.monster, &kind)];
    body.extend(PROP_RESISTS.iter().map(|id| {
        let prop = [int(p().prop.id, *id), float(p().prop.value, 0.1)];
        group(p().entity.prop, &prop)
    }));
    combat.command(0, p().appear.command, &group(p().appear.entity, &body));
    // The same entries as in the other reports, under another number.
    let start = buff(OTHER, 3, OTHER, 4, 0, &[]);
    let start = Message::new(&start).unwrap().message(p().reaction.entry);
    let start = group(p().first_effects.entry, &[start.unwrap().bytes().to_vec()]);
    combat.command(300, p().first_effects.command, &start);
    combat.command(1000, p().combat.command, &hit(ODETTE, OTHER, 2.0, 1, &[]));
    combat.command(2000, p().reaction.command, &buff_end(OTHER, 3));
    let fight = &combat.fights[0];
    assert_eq!(fight.resists(OTHER, 1000), Some([1.1; 8]));
    assert_eq!(fight.resists(OTHER, 2000), Some([0.1; 8]));
}

/// Seen on an Iniquitous Baptist: its numbers no longer fit after those that matter.
#[test]
fn a_later_effect_that_does_not_match_changes_nothing() {
    let mut combat = pyroslinger(&[]);
    combat.command(
        2000,
        p().reaction.command,
        &buff(OTHER, 7, OTHER, 5, 5, &[]),
    );
    combat.command(
        2100,
        p().reaction.command,
        &buff(OTHER, 8, OTHER, 7, 60, &[]),
    );
    assert_eq!(combat.fights[0].resists(OTHER, 2200), Some([1.1; 8]));
}

#[test]
fn an_enemy_that_does_not_match_the_data_keeps_its_resistances() {
    let mut combat = pyroslinger(&[]);
    combat.command(
        2000,
        p().reaction.command,
        &buff(OTHER, 7, OTHER, 5, 5, &[]),
    );
    assert_eq!(combat.fights[0].resists(OTHER, 2000), Some([1.1; 8]));
    // Its first effect has nothing like that many steps.
    combat.command(
        2100,
        p().reaction.command,
        &buff(OTHER, 8, OTHER, 2, 60, &[]),
    );
    combat.command(
        2200,
        p().reaction.command,
        &buff(OTHER, 9, OTHER, 5, 5, &[]),
    );
    assert_eq!(combat.fights[0].resists(OTHER, 2300), Some([0.1; 8]));
}

const VODYANITSA_SKILL: &str = "Avatar_Vodyanitsa_ElementalArt";

fn shared_change(entity: u64, name: &str, value: f32) -> [Vec<u8>; 3] {
    [
        int(p().reaction.kind, p().ability.shared_param),
        int(p().reaction.target, entity),
        group(p().reaction.data, &named(name, value)),
    ]
}

fn shared_param(entity: u64, name: &str, value: f32) -> Vec<u8> {
    group(p().reaction.entry, &shared_change(entity, name, value))
}

/// An amount of one ability only.
fn changed_param(caster: u64, number: u64, name: &str, value: f32) -> Vec<u8> {
    let head = [
        int(p().effect.caster, caster),
        int(p().effect.number, number),
    ];
    let entry = [
        int(p().reaction.kind, p().ability.changed_param),
        int(p().reaction.target, caster),
        group(p().effect.head, &head),
        group(p().reaction.data, &named(name, value)),
    ];
    group(p().reaction.entry, &entry)
}

fn add_ability(combat: &mut Combat, entity: u64, ability: Vec<u8>) {
    let entry = [
        int(p().abilities.entity, entity),
        group(
            p().abilities.data,
            &[group(p().abilities.added, &[ability])],
        ),
    ];
    let entry = group(p().abilities.entry, &entry);
    combat.command(0, p().abilities.command, &entry);
}

/// As food does on a recording: no caster, no amount, and the server's number.
#[test]
fn a_benediction_comes_from_nobody() {
    let given = |list, step| {
        let entry = [
            int(p().reaction.kind, p().effect.kind),
            int(p().reaction.target, ODETTE),
            group(
                p().effect.head,
                &[
                    int(p().effect.step, step),
                    int(p().effect.server, 38102),
                    int(p().effect.instance, step),
                    int(p().effect.number, 66),
                ],
            ),
            group(p().reaction.data, &[changes("Atk_Dungeon", &[])]),
        ];
        group(list, &entry)
    };
    let mut combat = combat();
    // Already there with the team, then while playing.
    let start = given(p().abilities.entry, 6);
    combat.command(0, p().abilities.command, &start);
    let report = given(p().reaction.entry, 12);
    combat.command(10, p().reaction.command, &report);
    let body = hit(ODETTE, SLIME, 100.0, 1, &[]);
    combat.command(20, p().combat.command, &body);

    let buffs = &combat.fights[0].buffs;
    let found: Vec<_> = buffs.iter().map(|b| (b.source, b.origin())).collect();
    let from = |id| (Source::Unattributed, Some(buffs::Origin::Benediction(id)));
    assert_eq!(found, [from(701001), from(701020)]);
    assert_eq!(buffs[0].stats, [(Stat::AtkRatio, Some(0.2))]);
    assert_eq!(buffs[1].stats, for_attacks("damage:skill:", Some(0.2)));
    // The player gave neither.
    assert_eq!(combat.fights[0].opening(), Some(20));
}

/// Both are number 2 on the character: the server counts its own apart.
#[test]
fn the_end_of_a_talent_leaves_a_benediction() {
    let report = |server: Option<u64>, data: &[Vec<u8>]| {
        let mut head = vec![int(p().effect.step, 11), int(p().effect.instance, 2)];
        head.extend(server.map(|number| int(p().effect.server, number)));
        let entry = [
            int(p().reaction.kind, p().effect.kind),
            int(p().reaction.target, ODETTE),
            group(p().effect.head, &head),
            group(p().reaction.data, data),
        ];
        group(p().reaction.entry, &entry)
    };
    let ended = [int(p().effect.ended, 1)];
    let mut combat = combat();
    let start = report(Some(38122), &[changes("Atk_Dungeon", &[])]);
    combat.command(0, p().reaction.command, &start);
    combat.command(10, p().reaction.command, &report(None, &ended));
    let body = hit(ODETTE, SLIME, 100.0, 1, &[]);
    combat.command(20, p().combat.command, &body);

    let buff = &combat.fights[0].buffs[0];
    assert_eq!(buff.origin(), Some(buffs::Origin::Benediction(701004)));
    assert_eq!(buff.end, None);
    combat.command(30, p().reaction.command, &report(Some(38122), &ended));
    assert_eq!(combat.fights[0].buffs[0].end, Some(30));
}

/// On whoever is on the field, and nothing tells its amount.
#[test]
fn half_of_an_abyss_floor_raises_one_element() {
    const PLACE: u64 = 9001;
    let report = |target, instance, data: &[Vec<u8>]| {
        let head = [
            int(p().effect.caster, PLACE),
            int(p().effect.instance, instance),
            int(p().effect.number, 12),
        ];
        let entry = [
            int(p().reaction.kind, p().effect.kind),
            int(p().reaction.target, target),
            group(p().effect.head, &head),
            group(p().reaction.data, data),
        ];
        group(p().reaction.entry, &entry)
    };
    let given = [changes("LevelBuff_TowerBuff_WindHurt_6_4", &[])];
    let ended = [int(p().effect.ended, 1)];
    let mut combat = combat();
    combat.command(0, p().reaction.command, &report(ODETTE, 1, &given));
    let body = hit(ODETTE, SLIME, 100.0, 1, &[]);
    combat.command(20, p().combat.command, &body);
    combat.command(50, p().reaction.command, &report(ODETTE, 1, &ended));
    combat.command(50, p().reaction.command, &report(DANICA, 2, &given));

    let found = |buff: &buffs::Buff| (buff.target, buff.at, buff.end);
    let buffs = &combat.fights[0].buffs;
    let times: Vec<_> = buffs.iter().map(found).collect();
    assert_eq!(times, [(ODETTE, 0, Some(50)), (DANICA, 50, None)]);
    assert_eq!(combat.fights[0].opening(), Some(20));
    for buff in buffs {
        assert_eq!(buff.origin(), Some(buffs::Origin::LeyLine));
        assert_eq!(
            buff.stats,
            [(Stat::ElementDamage(Element::Anemo), Some(0.75))]
        );
    }
}

/// Flat damage on a number of hits: some for the character on the field, some for the
/// others. The packets give both numbers, never what is left.
#[test]
fn counts_the_hits_a_bonus_is_for() {
    let mut combat = combat();
    let reports = p().reaction.command;
    let mut skill = ability(VODYANITSA_SKILL, 12).concat();
    skill.extend(param("Vodyanitsa_Concerto_DamageExtra_IceWater", 3500.0));
    add_ability(&mut combat, DANICA, skill);
    let odette = group(p().appear.entity, &avatar(ODETTE, 10000150));
    combat.command(0, p().appear.command, &odette);
    let give = |combat: &mut Combat, at, instance| {
        for (name, count) in [("Count", 2.0), ("ExtraCount", 1.0)] {
            let name = format!("_ABILITY_Vodyanitsa_Concerto_{name}");
            combat.command(at, reports, &shared_param(DANICA, &name, 0.0));
            combat.command(at, reports, &shared_param(DANICA, &name, count));
        }
        for (target, step) in [(ODETTE, 0), (ODETTE, 1), (DANICA, 0), (DANICA, 1)] {
            let instance = instance + step;
            let start = buff(target, instance, DANICA, 12, step, &[]);
            combat.command(at, reports, &start);
        }
    };
    let mut stamp = 0;
    let mut strike = |combat: &mut Combat, at, who, element| {
        stamp += 1;
        let origin = [
            int(p().hit.element, element),
            // The skill of whoever hits.
            cast(who, 5).concat(),
        ];
        let body = hit(who, SLIME, 100.0, stamp, &origin);
        combat.command(at, p().combat.command, &body);
    };
    for who in [ODETTE, DANICA] {
        let known = ability("Avatar_Odette_ElementalArt", 5).concat();
        add_ability(&mut combat, who, known);
    }
    let [pyro, hydro] = [1, 2];
    give(&mut combat, 900, 20);
    strike(&mut combat, 1000, ODETTE, hydro);
    strike(&mut combat, 1100, ODETTE, pyro);
    strike(&mut combat, 1200, DANICA, hydro);
    strike(&mut combat, 1300, DANICA, hydro);
    // The game ends it just before it tells the last hit.
    combat.command(1370, reports, &buff_end(ODETTE, 21));
    strike(&mut combat, 1400, ODETTE, hydro);
    strike(&mut combat, 1500, ODETTE, hydro);
    give(&mut combat, 2000, 30);
    strike(&mut combat, 2100, ODETTE, hydro);

    let fight = &combat.fights[0];
    let flat = |hit: &aaru_core::combat::Hit| {
        let [lines, _] = fight.hit_buffs(hit);
        let stats = aaru_core::combat::buffs::sum(lines.iter().flat_map(|line| &line.stats));
        stats.first().and_then(|(stat, value)| {
            assert_eq!(stat.parts().0, Stat::FlatDamage);
            *value
        })
    };
    let some = Some(3500.0);
    let expected = [some, None, some, None, some, None, some];
    assert_eq!(fight.hits.iter().map(flat).collect::<Vec<_>>(), expected);
    // Each character only shows its own part, never the sum of both.
    let shown = |who| {
        let lines = fight.buff_lines(who, 3000).into_iter();
        let lines = lines.map(|l| (l.stats[0].1, l.on_field, l.hits, l.spans));
        lines.collect::<Vec<_>>()
    };
    let odette = (some, Some(true), Some(2), vec![(900, 1370), (2000, 3000)]);
    let danica = (some, Some(false), Some(1), vec![(900, 1200), (2000, 3000)]);
    assert_eq!([shown(ODETTE), shown(DANICA)], [[odette], [danica]]);
}

/// Illuga's burst has one count and two amounts: for the attacks, Zibai's Lunar-Crystallize ones
/// too, and for the damage of Lunar-Crystallize. Seen in a shared fight: the reaction's own damage
/// takes nothing from the count.
#[test]
fn attacks_and_reactions_can_share_a_count() {
    let mut combat = combat();
    let mut burst = ability("Avatar_Illuga_ElementalBurst", 12).concat();
    for (name, value) in [
        ("ExtraDamage_MasteryRatio", 1.0),
        ("ExtraDamage_MoonRatio", 4.0),
        ("Illuga_PermanentSkill_2_DamageExtra_FinalRatio", 0.0),
        ("Illuga_PermanentSkill_2_DamageExtra_FinalRatio_Moon", 0.0),
        ("FIGHT_PROP_ELEMENT_MASTERY", 700.0),
        ("_ABILITY_Illuga_MaxDamageCount", 2.0),
    ] {
        burst.extend(param(name, value));
    }
    add_ability(&mut combat, DANICA, burst);
    let skill = ability("Avatar_Zibai_ElementalArt_Extra", 5).concat();
    add_ability(&mut combat, ODETTE, skill);
    let odette = group(p().appear.entity, &avatar(ODETTE, 10000150));
    combat.command(0, p().appear.command, &odette);
    let start = buff(ODETTE, 20, DANICA, 12, 19, &[]);
    combat.command(900, p().reaction.command, &start);
    let geo = || int(p().hit.element, 8);
    let attack = || vec![geo(), cast(ODETTE, 5).concat()];
    let hits = [attack(), vec![geo()], attack(), attack()];
    for (stamp, extra) in (1..).zip(hits) {
        let body = hit(ODETTE, SLIME, 100.0, stamp, &extra);
        combat.command(900 + stamp as i64 * 100, p().combat.command, &body);
    }
    let fight = &combat.fights[0];
    let amounts = |hit: &aaru_core::combat::Hit| {
        let [lines, _] = fight.hit_buffs(hit);
        let stats = lines.into_iter().flat_map(|line| line.stats);
        stats.map(|(_, value)| value.unwrap()).collect::<Vec<_>>()
    };
    let both = vec![700.0, 2800.0];
    let expected = [both.clone(), vec![], both, vec![]];
    assert_eq!(fight.hits.iter().map(amounts).collect::<Vec<_>>(), expected);
    assert_eq!(fight.buff_lines(ODETTE, 2000)[0].spans, [(900, 1200)]);
}

/// The game's stats do not have the EM that buffs add.
#[test]
fn flat_damage_follows_the_mastery_of_whoever_gives_it() {
    const GUID: u64 = 3_600_000_000_001;
    let mut combat = combat();
    let member = [
        group(p().team.entity, &avatar(DANICA, 10000127)),
        int(p().team.avatar_guid, GUID),
    ];
    let odette = [group(p().team.entity, &avatar(ODETTE, 10000126))];
    let team = [member.as_slice(), &odette].map(|m| group(p().team.member, m));
    combat.command(0, p().team.command, &team.concat());
    let stat = props(p().stats.entry, &[(28, 800.0)]);
    let stat = [stat.concat(), int(p().stats.avatar_guid, GUID)].concat();
    combat.command(0, p().stats.command, &stat);
    let mut burst = ability("Avatar_Illuga_ElementalBurst", 12).concat();
    for (name, value) in [
        ("ExtraDamage_MasteryRatio", 1.0),
        ("ExtraDamage_MoonRatio", 4.0),
        ("Illuga_PermanentSkill_2_DamageExtra_FinalRatio", 0.0),
        ("Illuga_PermanentSkill_2_DamageExtra_FinalRatio_Moon", 0.0),
        ("_ABILITY_Illuga_MaxDamageCount", 3.0),
    ] {
        burst.extend(param(name, value));
    }
    add_ability(&mut combat, DANICA, burst);
    let skill = ability("Avatar_Zibai_ElementalArt_Extra", 5).concat();
    add_ability(&mut combat, ODETTE, skill);
    let odette = group(p().appear.entity, &avatar(ODETTE, 10000126));
    combat.command(0, p().appear.command, &odette);
    let reports = p().reaction.command;
    let mastery = |effect, instance, value| {
        let data = changes(effect, &[("Actor_ElemMasteryDelta", value)]);
        buff(DANICA, instance, ODETTE, 30, 1, &data)
    };
    combat.command(900, reports, &buff(ODETTE, 20, DANICA, 12, 19, &[]));
    let attack = |combat: &mut Combat, at, stamp| {
        let body = hit(
            ODETTE,
            SLIME,
            100.0,
            stamp,
            &[int(p().hit.element, 8), cast(ODETTE, 5).concat()],
        );
        combat.command(at, p().combat.command, &body);
    };
    attack(&mut combat, 1000, 1);
    combat.command(1100, reports, &mastery("Relic_6.0_Support", 21, 120.0));
    attack(&mut combat, 1200, 2);
    // Given again at once.
    combat.command(1300, reports, &mastery("Relic_6.0_Support", 21, 120.0));
    attack(&mut combat, 1400, 3);
    combat.command(1500, reports, &buff_end(DANICA, 21));
    attack(&mut combat, 1600, 4);

    let fight = &combat.fights[0];
    let amounts = fight.hits.iter().map(|hit| {
        let [lines, _] = fight.hit_buffs(hit);
        lines.into_iter().flat_map(|line| line.stats).next()?.1
    });
    // One count of three for all.
    let expected = [Some(800.0), Some(920.0), Some(920.0), None];
    assert_eq!(amounts.collect::<Vec<_>>(), expected);
    let given = fight.buffs.iter().filter(|b| b.target == ODETTE);
    let given: Vec<_> = given
        .map(|b| (b.stats[0].1.unwrap(), b.at, b.end))
        .collect();
    let expected = [
        (800.0, 900, Some(1100)),
        (920.0, 1100, Some(1500)),
        (800.0, 1500, None),
    ];
    assert_eq!(given, expected);
}

/// Which hits Lauma's hymn is for is not known, so they are not counted.
#[test]
fn a_count_for_reactions_only_shows_on_the_hits_that_can_be() {
    let mut combat = combat();
    let mut burst = ability("Avatar_Lauma_ElementalBurst", 12).concat();
    for (name, value) in [
        ("ElementalBurst_DamageExtra", 5.0),
        ("ElementalBurst_DamageExtra_MoonOvergrow", 4.0),
        ("FIGHT_PROP_ELEMENT_MASTERY", 700.0),
        ("_ABILITY_Lauma_ElementalBurst_BuffCount_1", 1.0),
    ] {
        burst.extend(param(name, value));
    }
    add_ability(&mut combat, DANICA, burst);
    let start = buff(ODETTE, 20, DANICA, 12, 19, &[]);
    combat.command(900, p().reaction.command, &start);
    let [hydro, dendro] = [2, 3];
    for (stamp, element) in (1..).zip([dendro, hydro, dendro]) {
        let extra = [int(p().hit.element, element)];
        let body = hit(ODETTE, SLIME, 100.0, stamp, &extra);
        combat.command(900 + stamp as i64 * 100, p().combat.command, &body);
    }
    let fight = &combat.fights[0];
    let on = fight.hits.iter().map(|hit| fight.hit_buffs(hit)[0].len());
    assert_eq!(on.collect::<Vec<_>>(), [1, 0, 1]);
}

/// For Song of Days Past, they give what is left after each hit, in the same message as the hit or
/// just before it.
#[test]
fn leaves_the_count_to_the_game_when_it_tells_it() {
    let mut combat = combat();
    let reports = p().reaction.command;
    let mut song = ability("Relic_HealToDamageExtra", 12).concat();
    for (name, value) in [
        ("_HealSumToBuff", 15_000.0),
        ("DamageExtraRatio", 0.08),
        ("Current_Count", 3.0),
    ] {
        song.extend(param(name, value));
    }
    add_ability(&mut combat, DANICA, song);
    add_ability(
        &mut combat,
        ODETTE,
        ability("Avatar_Odette_ElementalArt", 5).concat(),
    );
    combat.command(900, reports, &buff(ODETTE, 20, DANICA, 12, 1, &[]));
    for (stamp, at, told, count) in [(1, 1000, 1000, 2.0), (2, 1530, 1500, 1.0)] {
        combat.command(
            told,
            reports,
            &changed_param(DANICA, 12, "Current_Count", count),
        );
        let body = hit(ODETTE, SLIME, 100.0, stamp, &cast(ODETTE, 5));
        combat.command(at, p().combat.command, &body);
    }
    combat.command(1970, reports, &buff_end(ODETTE, 20));
    for (stamp, at) in [(3, 2000), (4, 2500)] {
        let body = hit(ODETTE, SLIME, 100.0, stamp, &cast(ODETTE, 5));
        combat.command(at, p().combat.command, &body);
    }
    let fight = &combat.fights[0];
    let on = fight.hits.iter().map(|hit| fight.hit_buffs(hit)[0].len());
    assert_eq!(on.collect::<Vec<_>>(), [1, 1, 1, 0]);
    let spans = fight.buff_lines(ODETTE, 2500).into_iter().map(|l| l.spans);
    assert_eq!(spans.collect::<Vec<_>>(), [[(1000, 1970)]]);
}

/// Yun Jin's second constellation is for normal attacks only.
#[test]
fn keeps_a_bonus_for_its_own_attacks() {
    let mut combat = combat();
    let mut burst = ability("Avatar_Yunjin_ElementalBurst_Buff", 3).concat();
    let ratio = "Yunjin_Constellation_2_Buff_DamagePercentageRatio";
    burst.extend(param(ratio, 0.15));
    add_ability(&mut combat, DANICA, burst);
    let attacks = [
        "Avatar_Aino_NormalAttack_Gadget",
        "Avatar_Odette_ElementalArt",
    ];
    for (number, name) in (5..).zip(attacks) {
        add_ability(&mut combat, ODETTE, ability(name, number).concat());
    }
    let start = buff(ODETTE, 7, DANICA, 3, 3, &[]);
    combat.command(500, p().reaction.command, &start);
    for number in [5, 6] {
        let body = hit(ODETTE, SLIME, 100.0, number, &cast(ODETTE, number));
        combat.command(1000, p().combat.command, &body);
    }
    let fight = &combat.fights[0];
    let on = |i: usize| fight.hit_buffs(&fight.hits[i])[0].len();
    assert_eq!([on(0), on(1)], [1, 0]);
    let lines = fight.buff_lines(ODETTE, 1000);
    let [(stat, value)] = lines[0].stats[..] else {
        panic!("{lines:?}");
    };
    assert_eq!((stat.parts().0, value), (Stat::Damage, Some(0.15)));

    // The same in an exported fight.
    let names = Names::load(Lang::English).unwrap();
    let text = exported(fight, &names, false).unwrap().unwrap();
    let file: serde_json::Value = serde_json::from_str(&text).unwrap();
    let events = file["events"].as_array().unwrap();
    let given = events.iter().find(|e| e["type"] == "buff").unwrap();
    let expected = serde_json::json!([
        { "stat": "damage", "attacks": ["normal"], "value": 0.15 }
    ]);
    assert_eq!(given["stats"], expected);
}

#[test]
fn steps_of_one_talent_add_up() {
    let mut combat = combat();
    let body = hit(ODETTE, SLIME, 100.0, 1, &[]);
    combat.command(1000, p().combat.command, &body);
    let scroll = "Relic_NyxTime_4";
    let start = |instance, step, value| {
        let data = changes(scroll, &[("Actor_FireAddHurtDelta", value)]);
        buff(ODETTE, instance, DANICA, 3, step, &data)
    };
    let steps = [start(1, 2, 0.12), start(2, 6, 0.28)].concat();
    combat.command(1100, p().reaction.command, &steps);
    // The same step again, under another number: it goes on.
    let again = start(3, 2, 0.12);
    combat.command(1200, p().reaction.command, &again);
    let lines = combat.fights[0].buff_lines(ODETTE, 5000);
    let [line] = &lines[..] else {
        panic!("{lines:?}");
    };
    let [(stat, Some(value))] = line.stats[..] else {
        panic!("{:?}", line.stats);
    };
    assert!(!line.varies);
    assert_eq!(stat, Stat::ElementDamage(Element::Pyro));
    assert!((value - 0.4).abs() < 1e-6);
    assert_eq!(line.spans, [(1100, 5000)]);
}

fn props(field: u32, values: &[(u64, f32)]) -> Vec<Vec<u8>> {
    let prop = |(id, value): &(u64, f32)| {
        group(
            field,
            &[int(p().prop.id, *id), float(p().prop.value, *value)],
        )
    };
    values.iter().map(prop).collect()
}

/// The character on the field and the enemies are told one way, the rest of the team
/// another, as seen on 7.3.
#[test]
fn follows_hp_and_energy() {
    let member = |entity, id, values: &[(u64, f32)]| {
        let mut entity = avatar(entity, id);
        entity.extend(props(p().entity.prop, values));
        group(p().team.member, &[group(p().team.entity, &entity)])
    };
    let changed = |entity, values: &[(u64, f32)]| {
        let mut message = props(p().props.prop, values);
        message.push(int(p().props.entity, entity));
        message.concat()
    };
    let mut combat = combat();
    let team = [
        // Skirk's own, and an energy she does not use.
        member(DANICA, 10000147, &[(1005, 0.0), (1007, 45.0), (77, 100.0)]),
        member(
            ODETTE,
            10000150,
            &[(1010, 9000.0), (2000, 9000.0), (1002, 60.0), (72, 60.0)],
        ),
    ];
    combat.command(0, p().team.command, &team.concat());
    let on_field = |entity, id| group(p().appear.entity, &avatar(entity, id));
    let here = |values: &[(u64, f32)]| {
        let mut entity = avatar(ODETTE, 10000150);
        entity.extend(props(p().entity.prop, values));
        group(p().appear.entity, &entity)
    };
    let odette = [(1010, 9000.0), (2000, 9000.0), (1002, 60.0), (72, 60.0)];
    combat.command(500, p().appear.command, &here(&odette));
    combat.command(
        1000,
        p().combat.command,
        &hit(ODETTE, SLIME, 106.85, 1, &[]),
    );
    let left = changed(SLIME, &[(PROP_HP, 30000.0)]);
    combat.command(1030, p().props.command, &left);
    combat.command(1040, p().props.command, &changed(ODETTE, &[(1002, 0.0)]));
    // Told again, unchanged.
    combat.command(1050, p().props.command, &changed(ODETTE, &[(1002, 0.0)]));
    combat.command(1500, p().appear.command, &on_field(DANICA, 10000147));
    let boosted = [int(p().hit.amplified, 2)];
    let body = hit(DANICA, SLIME, 30000.0, 2, &boosted);
    combat.command(2000, p().combat.command, &body);
    combat.command(2030, p().props.command, &changed(SLIME, &[(PROP_HP, 0.0)]));
    // The next enemy has the same number.
    combat.command(
        2100,
        p().props.command,
        &changed(SLIME, &[(PROP_HP, 500.0)]),
    );

    let names = Names::load(Lang::English).unwrap();
    let text = exported(&combat.fights[0], &names, false);
    let file: serde_json::Value = serde_json::from_str(&text.unwrap().unwrap()).unwrap();
    let events = file["events"].as_array().unwrap();
    let levels: Vec<_> = events
        .iter()
        .filter(|e| {
            ["hp", "energy", "special_energy", "swap"].contains(&e["type"].as_str().unwrap())
        })
        .cloned()
        .collect();
    let level = |t: i64, kind: &str, of: &str, value: f64, max: Option<f64>| {
        let mut event = serde_json::json!({ "t": t, "type": kind, "of": of, "value": value });
        if let Some(max) = max {
            event["max"] = max.into();
        }
        event
    };
    let swap = |t: i64, to: &str| serde_json::json!({ "t": t, "type": "swap", "to": to });
    let expected = [
        swap(-500, "c2"),
        swap(500, "c1"),
        level(0, "special_energy", "c1", 45.0, Some(100.0)),
        level(0, "hp", "c2", 9000.0, Some(9000.0)),
        level(0, "energy", "c2", 60.0, Some(60.0)),
        level(0, "hp", "e1", 30106.85, None),
        level(30, "hp", "e1", 30000.0, None),
        level(40, "energy", "c2", 0.0, Some(60.0)),
        level(1030, "hp", "e1", 0.0, None),
    ];
    assert_eq!(levels.len(), expected.len(), "{levels:#?}");
    for event in &expected {
        assert!(levels.contains(event), "{event} not in {levels:#?}");
    }
    let raised: Vec<_> = events.iter().filter(|e| !e["reaction"].is_null()).collect();
    assert_eq!(raised.len(), 1);
    assert_eq!(
        (&raised[0]["type"], &raised[0]["reaction"]),
        (&"hit".into(), &"vaporize".into())
    );
}

/// Each particle reaches the whole team, one message each, as seen on 7.3.
#[test]
fn tells_where_energy_and_hp_come_from() {
    const GUID: u64 = 3_600_000_000_001;
    let mut combat = combat();
    let member = [
        group(p().team.entity, &avatar(DANICA, 10000147)),
        int(p().team.avatar_guid, GUID),
    ];
    let odette = [group(p().team.entity, &avatar(ODETTE, 10000150))];
    let team = [member.as_slice(), &odette].map(|m| group(p().team.member, m));
    combat.command(0, p().team.command, &team.concat());
    let set = |entity, prop, value| {
        let mut message = props(p().props.prop, &[(prop, value)]);
        message.push(int(p().props.entity, entity));
        message.concat()
    };
    let why = |entity, prop, amount: f32, reason: &[Vec<u8>]| {
        let c = &p().change;
        let mut message = vec![int(c.prop, prop), int(c.entity, entity)];
        if amount != 0.0 {
            message.push(float(c.amount, amount));
        }
        message.extend_from_slice(reason);
        message.concat()
    };
    let c = &p().change;
    let picked = |item| [int(c.energy_reason, c.picked), int(c.items, item)];
    let (values, reasons) = (p().props.command, c.command);
    for id in [DANICA, ODETTE] {
        combat.command(0, values, &set(id, 72, 60.0));
        combat.command(0, values, &set(id, 1002, 58.0));
    }
    combat.command(1000, p().combat.command, &hit(ODETTE, SLIME, 100.0, 1, &[]));
    // A Hydro particle that fills one, then one without an element, too late.
    combat.command(1100, values, &set(ODETTE, 1002, 60.0));
    combat.command(1100, reasons, &why(ODETTE, 1002, 2.0, &picked(2018)));
    combat.command(1200, reasons, &why(ODETTE, 1002, 0.0, &picked(2024)));
    combat.command(1300, values, &set(ODETTE, 1002, 0.0));
    let burst = [int(c.energy_reason, c.burst)];
    combat.command(1300, reasons, &why(ODETTE, 1002, -60.0, &burst));
    combat.command(1400, values, &set(DANICA, PROP_HP, 900.0));
    let healed = [int(c.hp_reason, c.healed)];
    combat.command(1400, reasons, &why(DANICA, PROP_HP, 90.0, &healed));
    // Off the field, by the account's own number for the character.
    let stat = props(p().stats.entry, &[(1002, 59.5)]);
    let stat = [stat.concat(), int(p().stats.avatar_guid, GUID)].concat();
    combat.command(1450, p().stats.command, &stat);
    combat.command(1450, reasons, &why(DANICA, 1002, 1.5, &picked(2006)));
    // An unknown reason keeps the amount.
    combat.command(1500, values, &set(DANICA, PROP_HP, 890.0));
    combat.command(
        1500,
        reasons,
        &why(DANICA, PROP_HP, -10.0, &[int(c.hp_reason, 77)]),
    );
    // Told a little after the value: not to be added again.
    combat.command(1510, values, &set(DANICA, 1002, 39.5));
    combat.command(1513, reasons, &why(DANICA, 1002, -20.0, &[]));
    combat.command(1520, values, &set(DANICA, 1002, 45.0));
    combat.command(1536, reasons, &why(DANICA, 1002, 5.5, &picked(2006)));
    // Another change than the value just told.
    combat.command(1550, values, &set(DANICA, 1002, 50.0));
    combat.command(1560, reasons, &why(DANICA, 1002, 1.0, &picked(2018)));
    // Not of the team.
    let usual = [group(p().team.entity, &avatar(OTHER, 10000007))];
    let usual = group(p().team.member, &usual);
    let mut back = combat.clone();
    back.command(1550, p().team.command, &usual);
    back.command(1560, values, &set(OTHER, 72, 60.0));
    back.command(1560, values, &set(OTHER, 1002, 5.0));
    back.command(1560, reasons, &why(OTHER, 1002, 5.0, &picked(2018)));
    let other = |v: &&aaru_core::combat::Vital| v.entity == OTHER;
    assert_eq!(back.fights[0].vitals.iter().find(other), None);
    combat.command(1600, reasons, &why(SLIME, PROP_HP, -10.0, &healed));

    let names = Names::load(Lang::English).unwrap();
    let text = exported(&combat.fights[0], &names, false);
    let file: serde_json::Value = serde_json::from_str(&text.unwrap().unwrap()).unwrap();
    let events = file["events"].as_array().unwrap().iter();
    let told: Vec<_> = events.filter(|e| !e["change"].is_null()).cloned().collect();
    let expected = serde_json::json!([
        { "t": 100, "type": "energy", "of": "c2", "value": 60.0, "max": 60.0,
          "change": 2.0, "cause": "particle", "element": "hydro" },
        { "t": 200, "type": "energy", "of": "c2", "value": 60.0, "max": 60.0,
          "change": 0.0, "cause": "particle", "element": "clear" },
        { "t": 300, "type": "energy", "of": "c2", "value": 0.0, "max": 60.0,
          "change": -60.0, "cause": "burst" },
        { "t": 400, "type": "hp", "of": "c1", "value": 900.0,
          "change": 90.0, "cause": "healing" },
        { "t": 450, "type": "energy", "of": "c1", "value": 59.5, "max": 60.0,
          "change": 1.5, "cause": "orb", "element": "cryo" },
        { "t": 500, "type": "hp", "of": "c1", "value": 890.0, "change": -10.0 },
        { "t": 510, "type": "energy", "of": "c1", "value": 39.5, "max": 60.0, "change": -20.0 },
        { "t": 520, "type": "energy", "of": "c1", "value": 45.0, "max": 60.0,
          "change": 5.5, "cause": "orb", "element": "cryo" },
        { "t": 560, "type": "energy", "of": "c1", "value": 51.0, "max": 60.0,
          "change": 1.0, "cause": "particle", "element": "hydro" },
    ]);
    assert_eq!(serde_json::Value::from(told), expected);
}

#[test]
fn stellar_conduct_follows_the_stacks_of_its_field() {
    const FIELD: &str = "TeamAbility_StarSuperconductor";
    const STACKS: &str = "_StarSuperconductor_AllCountGV_OnAvatar";
    const TEAM: u64 = 150994945;
    let [electro, cryo, hydro] = [4, 5, 2];
    let mut combat = combat();
    let reports = p().reaction.command;
    let windows = [(1000, &[0.0][..]), (5000, &[6.0, 7.0])];
    for (at, stacks) in windows {
        for count in stacks {
            combat.command(at, reports, &shared_param(ODETTE, STACKS, *count));
            for step in [4, 5] {
                combat.command(at, reports, &buff_end(ODETTE, step));
                let start = buff(ODETTE, step, TEAM, 9, step, &changes(FIELD, &[]));
                combat.command(at, reports, &start);
            }
        }
        for element in [electro, cryo, hydro] {
            let stamp = at as u64 + element;
            let body = hit(
                ODETTE,
                SLIME,
                100.0,
                stamp,
                &[int(p().hit.element, element)],
            );
            combat.command(at + 100 + element as i64, p().combat.command, &body);
        }
    }
    let fight = &combat.fights[0];
    let of = |i: usize| -> Vec<_> {
        let [lines, _] = fight.hit_buffs(&fight.hits[i]);
        let stats = lines
            .iter()
            .flat_map(|l| l.stats.iter().map(|s| (*s, l.level)));
        stats.collect()
    };
    let multiplier = Stat::ReactionMultiplier(Reaction::StellarConduct);
    for (first, bonus, times, level) in [(0, 0.2, 1.0, 0), (3, 0.35, 1.75, 7)] {
        for (hit, element) in [(first, Element::Electro), (first + 1, Element::Cryo)] {
            let expected = [(Stat::ElementDamage(element), bonus), (multiplier, times)];
            let expected = expected.map(|(stat, value)| ((stat, Some(value)), Some(level)));
            assert_eq!(of(hit), expected);
        }
        assert_eq!(of(first + 2), []);
    }
}

#[test]
fn cryo_resonance_needs_cryo_before_the_hit() {
    const RESONANCE: &str = "TeamResonance_Ice_Lv2";
    let mut combat = combat();
    let mut added = ability(RESONANCE, 9).concat();
    added.extend(param("TeamResonance_Ice_Lv2_BonusCritical", 0.15));
    add_ability(&mut combat, ODETTE, added);
    let start = [
        int(p().reaction.kind, p().effect.kind),
        int(p().reaction.target, ODETTE),
        group(
            p().effect.head,
            &[int(p().effect.instance, 30), int(p().effect.number, 9)],
        ),
        group(p().reaction.data, &[]),
    ];
    let start = group(p().abilities.entry, &start);
    combat.command(0, p().abilities.command, &start);

    let reports = p().reaction.command;
    let strike = |combat: &mut Combat, at, stamp| {
        let body = hit(ODETTE, SLIME, 100.0, stamp, &[]);
        combat.command(at, p().combat.command, &body);
    };
    let put = |combat: &mut Combat, at, instance, element| {
        let start = buff(SLIME, instance, ODETTE, 3, 0, &changes(element, &[]));
        combat.command(at, reports, &start);
    };
    put(&mut combat, 900, 6, "ElementAbility_StickElectric");
    strike(&mut combat, 1000, 1);
    // Its own Cryo, in the same millisecond.
    put(&mut combat, 1000, 7, "ElementAbility_Ice");
    strike(&mut combat, 2000, 2);
    put(&mut combat, 2000, 8, "ElementAbility_Freeze");
    combat.command(2000, reports, &buff_end(SLIME, 7));
    strike(&mut combat, 3000, 3);
    combat.command(3000, reports, &buff_end(SLIME, 8));
    strike(&mut combat, 4000, 4);

    let fight = &combat.fights[0];
    let on_cryo: Vec<_> = fight.hits.iter().map(|h| h.on_cryo).collect();
    assert_eq!(on_cryo, [false, true, true, false]);
    let buffs = |i: usize| fight.hit_buffs(&fight.hits[i])[0].len();
    assert_eq!([0, 1, 2, 3].map(buffs), [0, 1, 1, 0]);
    let [lines, _] = fight.hit_buffs(&fight.hits[1]);
    assert_eq!(lines[0].stats, [(Stat::CritRate, Some(0.15))]);
    assert!(lines[0].on_cryo);
    let [line] = &fight.buff_lines(ODETTE, 4000)[..] else {
        panic!("one line");
    };
    assert_eq!(line.spans, [(2000, 2000), (3000, 3000)]);
    assert!(fight.buff_lines(ODETTE, 1500).is_empty());
}

const MONA_HEXEREI: &str = "Avatar_Mona_HexenzirkelSkill";
const OMEN: &str = "Avatar_Mona_StarChart";

#[test]
fn a_bonus_against_an_omen_needs_it_on_the_enemy() {
    let mut combat = combat();
    let reports = p().reaction.command;
    let mut skill = ability(MONA_HEXEREI, 12).concat();
    skill.extend(param("C4_BonusCriticalHurt", 0.15));
    add_ability(&mut combat, DANICA, skill);
    let strike = |combat: &mut Combat, at, target, stamp| {
        let body = hit(ODETTE, target, 100.0, stamp, &[]);
        combat.command(at, p().combat.command, &body);
    };
    combat.command(900, reports, &buff(ODETTE, 5, DANICA, 12, 9, &[]));
    strike(&mut combat, 1000, SLIME, 1);
    let start = buff(SLIME, 6, DANICA, 3, 12, &changes(OMEN, &[]));
    combat.command(1500, reports, &start);
    strike(&mut combat, 2000, SLIME, 2);
    strike(&mut combat, 2100, OTHER, 3);
    combat.command(2500, reports, &buff_end(SLIME, 6));
    strike(&mut combat, 3000, SLIME, 4);

    let fight = &combat.fights[0];
    let of = |hit| fight.hit_buffs(hit)[0].len();
    let with: Vec<_> = fight.hits.iter().map(of).collect();
    assert_eq!(with, [0, 1, 0, 0]);
    let [lines, _] = fight.hit_buffs(&fight.hits[1]);
    assert_eq!(lines[0].stats, [(Stat::CritDamage, Some(0.15))]);
    assert_eq!(
        lines[0].buff.against(Lang::English),
        Some("Stellaris Phantasm")
    );
}

/// Mona keeps the effect without the constellation: its amount is never told.
#[test]
fn a_bonus_for_some_hits_needs_its_amount() {
    let mut combat = combat();
    add_ability(&mut combat, DANICA, ability(MONA_HEXEREI, 12).concat());
    let start = buff(ODETTE, 5, DANICA, 12, 9, &[]);
    combat.command(900, p().reaction.command, &start);
    let body = hit(ODETTE, SLIME, 100.0, 1, &[]);
    combat.command(1000, p().combat.command, &body);
    assert!(combat.fights[0].buffs.is_empty());
}

#[test]
fn monas_stars_go_to_the_next_vaporize_of_another() {
    const STARS: &str = "_ABILITY_Mona_HexenzirkelSkill_Buff_Count";
    let mut combat = combat();
    let reports = p().reaction.command;
    let mut skill = ability(MONA_HEXEREI, 12).concat();
    skill.extend(param("BuffDamageUp", 0.05));
    add_ability(&mut combat, DANICA, skill);
    combat.command(800, reports, &shared_param(DANICA, STARS, 3.0));
    for (character, instance) in [(ODETTE, 5), (DANICA, 6)] {
        let start = buff(character, instance, DANICA, 12, 3, &[]);
        combat.command(900, reports, &start);
    }
    let vaporize = [int(p().hit.amplified, 2)];
    let hits = [
        (1000, DANICA, &vaporize[..]),
        (1100, ODETTE, &[]),
        (1200, ODETTE, &vaporize),
        (1300, ODETTE, &vaporize),
    ];
    for (stamp, (at, from, extra)) in hits.into_iter().enumerate() {
        let body = hit(from, SLIME, 100.0, stamp as u64, extra);
        combat.command(at, p().combat.command, &body);
    }
    let fight = &combat.fights[0];
    let of = |hit| {
        let [lines, _] = fight.hit_buffs(hit);
        lines.first().map(|line| line.stats.clone())
    };
    let bonus = vec![(Stat::ReactionDamage(Reaction::Vaporize), Some(0.05 * 3.0))];
    let with: Vec<_> = fight.hits.iter().map(of).collect();
    assert_eq!(with, [None, None, Some(bonus), None]);
}

/// Nicole's burst has one Pyro hit of its own: the packets do not tell it from the others.
#[test]
fn a_bonus_for_some_attacks_goes_by_the_effect_of_the_hit() {
    let mut combat = combat();
    let mut passive = ability("Avatar_Nicole_PermanentSkill_3", 12).concat();
    passive.extend(param("Ratio", 3.0));
    passive.extend(param("FIGHT_PROP_CUR_ATTACK", 2000.0));
    add_ability(&mut combat, DANICA, passive);
    let others = [
        (13, "Avatar_Nicole_ElementalBurst"),
        (14, "Avatar_Nicole_Constellation_2"),
        (15, "Avatar_Nicole_ElementalArt"),
    ];
    for (number, name) in others {
        add_ability(&mut combat, DANICA, ability(name, number).concat());
    }
    let start = buff(ODETTE, 5, DANICA, 12, 2, &[]);
    combat.command(900, p().reaction.command, &start);
    let [pyro, cryo] = [1, 5];
    let hits = [(13, cryo), (13, pyro), (14, pyro), (15, pyro)];
    for (stamp, (number, element)) in hits.into_iter().enumerate() {
        let mut extra = cast(DANICA, number).to_vec();
        extra.push(int(p().hit.element, element));
        let body = hit(ODETTE, SLIME, 100.0, stamp as u64, &extra);
        combat.command(1000 + stamp as i64 * 100, p().combat.command, &body);
    }
    let fight = &combat.fights[0];
    let of = |hit| {
        let [lines, _] = fight.hit_buffs(hit);
        lines.first().map(|line| line.stats.clone())
    };
    let bonus = Some(vec![(Stat::FlatDamage, Some(6000.0))]);
    let with: Vec<_> = fight.hits.iter().map(of).collect();
    assert_eq!(with, [bonus.clone(), None, bonus, None]);
}

/// The stats of what one step of an effect gives to `target`.
fn given(combat: &mut Combat, target: u64, caster: u64, number: u64, step: u64) -> Stats {
    let body = hit(DANICA, SLIME, 100.0, target, &[]);
    combat.command(1000, p().combat.command, &body);
    let start = buff(target, 900, caster, number, step, &[]);
    combat.command(1100, p().reaction.command, &start);
    on(combat, target)
}

fn on(combat: &Combat, target: u64) -> Stats {
    let on = combat.fights[0].buffs.iter();
    let on = on.filter(|b| b.target == target && b.end.is_none());
    on.flat_map(|b| b.stats.clone()).collect()
}

fn for_attacks(stat: &str, value: Option<f32>) -> Stats {
    vec![(Stat::from_key(stat).unwrap(), value)]
}

/// Raiden Shogun's skill gives more when the burst of whoever gets it needs more energy.
#[test]
fn raidens_skill_goes_by_the_energy_of_the_burst() {
    const GUID: u64 = 3_600_000_000_001;
    const ENERGY: &str = "_ABILITY_Shougun_LocalAvatarEnergy";
    let mut combat = combat();
    let member = [
        group(p().team.entity, &avatar(DANICA, 10000147)),
        int(p().team.avatar_guid, GUID),
    ];
    let odette = [group(p().team.entity, &avatar(ODETTE, 10000150))];
    let team = [member.as_slice(), &odette].map(|m| group(p().team.member, m));
    combat.command(0, p().team.command, &team.concat());
    let stat = props(p().stats.entry, &[(75, 70.0)]);
    let stat = [stat.concat(), int(p().stats.avatar_guid, GUID)].concat();
    combat.command(0, p().stats.command, &stat);
    let mut skill = ability("Avatar_Shougun_Elf", 12).concat();
    skill.extend(param("Shougun_LocalAvatarEnergyToBurstDamageRatio", 0.003));
    add_ability(&mut combat, ODETTE, skill);

    let amount = given(&mut combat, DANICA, ODETTE, 12, 4);
    assert_eq!(amount, for_attacks("damage:burst:", Some(70.0 * 0.003)));
    // Not a guess: only told once the energy is.
    let amount = given(&mut combat, ODETTE, ODETTE, 12, 4);
    assert_eq!(amount, for_attacks("damage:burst:", None));
    let told = shared_param(ODETTE, ENERGY, 80.0);
    combat.command(1200, p().reaction.command, &told);
    let expected = for_attacks("damage:burst:", Some(80.0 * 0.003));
    assert_eq!(on(&combat, ODETTE), expected);
}

#[test]
fn a_bonus_that_follows_a_stat_can_have_a_limit() {
    for (recharge, expected) in [(1.5, 0.525), (2.4, 0.7)] {
        let mut combat = combat();
        let mut passive = ability("Avatar_Alyosha_PermanentSkill_2", 12).concat();
        passive.extend(param("Charge_To_SkillBurst_Damage", 0.0035));
        passive.extend(param("MaxCharge", 2.0));
        passive.extend(param("FIGHT_PROP_CHARGE_EFFICIENCY", recharge));
        add_ability(&mut combat, DANICA, passive);
        let stats = given(&mut combat, DANICA, DANICA, 12, 0);
        let [(stat, Some(amount))] = stats[..] else {
            panic!("{stats:?}");
        };
        assert_eq!(stat.key(), "damage:skill+burst:");
        assert!((amount - expected).abs() < 1e-5, "{amount}");
    }
}

/// Yelan's dice are never announced: the game only counts the seconds on them.
#[test]
fn yelans_passive_grows_each_second() {
    const DICE: u64 = 2_687_501_601;
    const EFFECT: &str = "Avatar_Yelan_ElementalBurst_Dice";
    let mut combat = combat();
    let body = hit(DANICA, SLIME, 100.0, 1, &[]);
    combat.command(1000, p().combat.command, &body);
    let start = |target| buff(target, 900, DICE, 1, 0, &changes(EFFECT, &[]));
    combat.command(1100, p().reaction.command, &start(DANICA));
    let amount = |combat: &Combat, target| match on(combat, target)[..] {
        [(stat, Some(amount))] if stat.key() == "damage" => (amount * 1000.0).round(),
        ref stats => panic!("{stats:?}"),
    };
    assert_eq!(amount(&combat, DANICA), 10.0);
    for (level, expected) in [(1.0, 45.0), (2.0, 80.0), (14.0, 500.0)] {
        let at = 1100 + level as i64 * 1000;
        let body = hit(DANICA, SLIME, 100.0, at as u64, &[]);
        combat.command(at, p().combat.command, &body);
        let told = changed_param(DICE, 1, "Tick_Level", level);
        combat.command(at, p().reaction.command, &told);
        assert_eq!(amount(&combat, DANICA), expected);
    }
    // It goes on for the next one on the field.
    combat.command(15_500, p().reaction.command, &buff_end(DANICA, 900));
    combat.command(15_500, p().reaction.command, &start(ODETTE));
    assert_eq!(amount(&combat, ODETTE), 500.0);
    assert!(on(&combat, DANICA).is_empty());
}

/// Itto's combo is not known to be told each time it changes.
#[test]
fn a_bonus_that_may_not_count_has_no_amount() {
    let mut combat = combat();
    let mut passive = ability("Avatar_Itto_PermanentSkill_2", 12).concat();
    passive.extend(param("Defence_Ratio", 0.35));
    passive.extend(param("FIGHT_PROP_CUR_DEFENSE", 2000.0));
    add_ability(&mut combat, DANICA, passive);
    let stats = given(&mut combat, DANICA, DANICA, 12, 0);
    assert_eq!(stats, for_attacks("flat_damage:charged:", None));
}

#[test]
fn a_bonus_can_be_for_the_damage_of_reactions() {
    let mut combat = combat();
    let mut talent = ability("Avatar_Anastasya_Constellation_2", 12).concat();
    talent.extend(param("Constellation_2_StarReactionCriticalHurt", 0.5));
    talent.extend(param("Constellation_2_StarReactionDamageUp", 0.05));
    add_ability(&mut combat, DANICA, talent);
    let crit = given(&mut combat, DANICA, DANICA, 12, 2);
    let key = "crit_damage:::stellar_conduct+stellar_swirl";
    assert_eq!(crit, for_attacks(key, Some(0.5)));
    assert_eq!(crit[0].0.key(), key);
    let told = changes(
        "Avatar_Anastasya_Constellation_2",
        &[("Actor_ElemReactStarSConductIceEffectFactor", 0.05)],
    );
    let start = buff(ODETTE, 901, DANICA, 12, 3, &told);
    combat.command(1200, p().reaction.command, &start);
    let expected = for_attacks("stellar_conduct_elevation", Some(0.05));
    assert_eq!(on(&combat, ODETTE), expected);

    let change = serde_json::to_value(fight_file::change(&crit[0])).unwrap();
    let expected = serde_json::json!({
        "stat": "crit_damage", "value": 0.5, "reactions": ["stellar_conduct", "stellar_swirl"],
    });
    assert_eq!(change, expected);
}

/// Anastasya's formulas need a value of her fourth constellation, 0 without it, that only comes
/// with what she starts with: when she appears, or with her effects.
#[test]
fn amounts_shared_from_the_start_are_known() {
    const SHARED: &str = "_ABILITY_Anastasya_C4_BuffBonus";
    let passive = || {
        let mut passive = ability("Avatar_Anastasya_PermanentSkill_1", 12).concat();
        passive.extend(param("PS1_CritShare", 0.12));
        passive
    };
    let mut combat = combat();
    add_ability(&mut combat, DANICA, passive());
    let stats = given(&mut combat, DANICA, DANICA, 12, 1);
    assert_eq!(stats, for_attacks("crit_damage", None));

    let mut combat = self::combat();
    let mut appears = avatar(DANICA, 10000149);
    let shared = group(p().entity.shared_param, &named(SHARED, 0.0));
    let state = group(p().entity.abilities_state, &[shared]);
    appears.push(group(p().entity.abilities, &[state]));
    let appears = group(p().appear.entity, &appears);
    combat.command(0, p().appear.command, &appears);
    add_ability(&mut combat, DANICA, passive());
    let stats = given(&mut combat, DANICA, DANICA, 12, 1);
    assert_eq!(stats, for_attacks("crit_damage", Some(0.12)));

    let mut combat = self::combat();
    let mut first = ability("Avatar_Anastasya_Constellation_1", 12).concat();
    first.extend(param("Constellation_1_AttackRatio", 0.15));
    first.extend(param("C1_AttackShare", 0.15));
    first.extend(param("C1_MasteryShare", 0.0));
    add_ability(&mut combat, DANICA, first);
    let told = group(p().abilities.entry, &shared_change(DANICA, SHARED, 0.5));
    combat.command(0, p().abilities.command, &told);
    // (0.15 + 0.15) x (1 + 0.5).
    let stats = given(&mut combat, DANICA, DANICA, 12, 2);
    assert_eq!(stats, for_attacks("atk%", Some(0.45)));
}

/// Dragon's Bane: whether the enemy has Hydro or Pyro on it is not followed.
#[test]
fn a_bonus_on_some_enemies_is_not_told_behind_a_hit() {
    let mut combat = combat();
    let mut weapon = ability("Weapon_Pole_DamageUpToWaterEnemy", 12).concat();
    weapon.extend(param("Rate", 0.36));
    add_ability(&mut combat, DANICA, weapon);
    let stats = given(&mut combat, DANICA, DANICA, 12, 0);
    assert_eq!(stats, for_attacks("damage", Some(0.36)));
    let body = hit(DANICA, SLIME, 100.0, 1, &[]);
    combat.command(1200, p().combat.command, &body);
    let fight = &combat.fights[0];
    assert!(fight.hit_buffs(&fight.hits[1])[0].is_empty());
    let lines = fight.buff_lines(DANICA, 2000);
    assert_eq!(lines[0].only.map(Only::key), Some("enemy"));
}

#[test]
fn razors_wolf_is_known_by_its_animation() {
    let mut combat = combat();
    let mut passive = ability("Avatar_Razor_HexenzirkelSkill", 12).concat();
    passive.extend(param("Wolf_DamageUp", 0.5));
    passive.extend(param("FIGHT_PROP_CUR_ATTACK", 2000.0));
    add_ability(&mut combat, ODETTE, passive);
    let start = buff(ODETTE, 5, ODETTE, 12, 2, &[]);
    combat.command(900, p().reaction.command, &start);
    for (stamp, animation) in ["ATK01", "ATK01_Lycan"].into_iter().enumerate() {
        let extra = [int(p().hit.event, hash(animation))];
        let body = hit(ODETTE, SLIME, 100.0, stamp as u64, &extra);
        combat.command(1000 + stamp as i64 * 100, p().combat.command, &body);
    }
    let fight = &combat.fights[0];
    let lines = |i: usize| fight.hit_buffs(&fight.hits[i])[0].len();
    assert_eq!([0, 1].map(lines), [0, 1]);
    let [lines, _] = fight.hit_buffs(&fight.hits[1]);
    assert_eq!(lines[0].stats, [(Stat::FlatDamage, Some(1000.0))]);
}

fn heal(from: u64, to: u64, amount: f32, gained: f32) -> Vec<u8> {
    let h = &p().heal;
    let mut data = vec![
        int(h.source, from),
        int(h.target, to),
        float(h.amount, amount),
    ];
    if gained > 0.0 {
        data.push(float(h.gained, gained));
    }
    healing(&data)
}

fn healing(data: &[Vec<u8>]) -> Vec<u8> {
    let data = group(p().combat.data, data);
    let kind = int(p().combat.kind, p().combat.heal);
    group(p().combat.entry, &[data, kind])
}

#[test]
fn tells_who_heals() {
    let mut combat = combat();
    let command = p().combat.command;
    combat.command(500, command, &heal(ODETTE, DANICA, 50.0, 50.0));
    combat.command(1000, command, &hit(ODETTE, SLIME, 100.0, 1, &[]));
    combat.command(1100, command, &heal(ODETTE, DANICA, 300.0, 200.0));
    combat.command(1200, command, &heal(ODETTE, ODETTE, 300.0, 0.0));
    combat.command(1300, command, &heal(DANICA, DANICA, 250.0, 250.0));
    combat.command(1400, command, &heal(SLIME, SLIME, 900.0, 900.0));
    // The game itself, with and without anything gained.
    combat.command(1500, command, &heal(WORLD, DANICA, 1e9, 0.0));
    combat.command(1510, command, &heal(WORLD, DANICA, 1e9, 20.0));
    let h = &p().heal;
    let food = [
        int(h.source, DANICA),
        int(h.target, DANICA),
        float(h.amount, 700.0),
        float(h.gained, 600.0),
        group(h.tag, &[h.food.as_bytes().to_vec()]),
    ];
    let kind = int(p().combat.kind, p().combat.heal);
    let food = group(p().combat.entry, &[group(p().combat.data, &food), kind]);
    combat.command(1600, command, &food);

    let healing = combat.fights[0].healing();
    let totals: Vec<_> = healing
        .iter()
        .map(|h| (h.gained, h.excess, h.times, h.food))
        .collect();
    let expected = [
        (600.0, 100.0, 1, true),
        (250.0, 0.0, 1, false),
        (200.0, 400.0, 2, false),
        (20.0, 0.0, 1, false),
    ];
    assert_eq!(totals, expected);
    assert_eq!(healing[0].source, Source::Unattributed);
    assert_eq!(healing[2].source, odette());

    let heals: Vec<_> = events(&combat, "heal").collect();
    let expected = serde_json::json!([
        { "t": 100, "type": "heal", "from": "c2", "to": "c1", "amount": 300.0, "gained": 200.0 },
        { "t": 200, "type": "heal", "from": "c2", "to": "c2", "amount": 300.0, "gained": 0.0 },
        { "t": 300, "type": "heal", "from": "c1", "to": "c1", "amount": 250.0, "gained": 250.0 },
        { "t": 510, "type": "heal", "from": null, "to": "c1", "amount": 20.0, "gained": 20.0 },
        { "t": 600, "type": "heal", "from": null, "to": "c1", "amount": 700.0, "gained": 600.0,
          "food": true },
    ]);
    assert_eq!(serde_json::Value::from(heals), expected);
}

#[test]
fn tells_which_effect_heals() {
    const WALTZ: &str = "Avatar_Furina_PermanentSkill_1";
    const SINGER: &str = "Avatar_Furina_ElementalArt_Goddess_Heal";
    const TEAMWIDE: &str = "Avatar_Anastasya_PermanentSkill_4";
    const UNKNOWN: u64 = 1_207_959_999;
    let mut combat = combat();
    let named = [
        (WALTZ, 12),
        (SINGER, 13),
        (TEAMWIDE, 14),
        ("Avatar_Furina_ElementalArt", 15),
    ];
    for (name, number) in named {
        add_ability(&mut combat, ODETTE, ability(name, number).concat());
    }
    let command = p().combat.command;
    combat.command(1000, command, &hit(ODETTE, SLIME, 100.0, 1, &[]));
    let acts = |combat: &mut Combat, at, of, on, number| {
        let head = [int(p().effect.number, number), int(p().effect.caster, on)];
        let entry = [group(p().effect.head, &head), int(p().reaction.target, of)];
        let entry = group(p().reaction.entry, &entry);
        combat.command(at, p().reaction.command, &entry);
    };
    let heals = |combat: &mut Combat, at, to| {
        combat.command(at, command, &heal(ODETTE, to, 300.0, 200.0));
    };
    // Not one that heals, then on somebody else, then too long before.
    acts(&mut combat, 1080, ODETTE, DANICA, 15);
    heals(&mut combat, 1100, DANICA);
    acts(&mut combat, 1180, ODETTE, DANICA, 12);
    heals(&mut combat, 1200, ODETTE);
    heals(&mut combat, 1210, DANICA);
    heals(&mut combat, 1300, DANICA);
    acts(&mut combat, 1480, UNKNOWN, ODETTE, 14);
    heals(&mut combat, 1500, DANICA);
    // Two that fit, then one of them says its tag.
    acts(&mut combat, 1510, ODETTE, DANICA, 12);
    heals(&mut combat, 1520, DANICA);
    let h = &p().heal;
    let mut tagged = vec![int(h.source, ODETTE), int(h.target, DANICA)];
    tagged.extend([
        float(h.amount, 300.0),
        group(h.tag, &[b"Furina_GoddessStatue".to_vec()]),
    ]);
    combat.command(1530, command, &healing(&tagged));

    let heals = events(&combat, "heal").map(|e| e.get("ability").cloned());
    let heals: Vec<_> = heals
        .map(|name| name.and_then(|name| Some(name.as_str()?.to_owned())))
        .collect();
    let expected = [
        None,
        None,
        Some(WALTZ),
        None,
        Some(TEAMWIDE),
        None,
        Some(SINGER),
    ];
    assert_eq!(heals, expected.map(|name| name.map(str::to_owned)));
}

fn events(combat: &Combat, kind: &str) -> impl Iterator<Item = serde_json::Value> {
    let names = Names::load(Lang::English).unwrap();
    let text = fight_file::export(&combat.fights[0], &names, false);
    let mut file: serde_json::Value = serde_json::from_str(&text.unwrap().unwrap()).unwrap();
    let serde_json::Value::Array(events) = file["events"].take() else {
        panic!("no events");
    };
    events.into_iter().filter(move |e| e["type"] == kind)
}

/// As seen on 7.3: the player's game says who makes energy and where, the objects appear
/// there, then each one gives a message to each character before it goes away.
#[test]
fn tells_who_makes_particles() {
    const SUMMON: u64 = 2687501584;
    const HYDRO: u64 = 2018;
    const CLEAR: u64 = 2024;
    let c = &p().change;
    let place = |field, x: f32| group(field, &[float(1, x), float(3, 14.0)]);
    let mut combat = combat();
    let added = [
        int(p().abilities.entity, ODETTE),
        group(
            p().abilities.data,
            &[group(
                p().abilities.added,
                &ability("Avatar_Odette_ElementalBurst", 264),
            )],
        ),
    ];
    let added = group(p().abilities.entry, &added);
    combat.command(0, p().abilities.command, &added);
    let bullet = [
        int(p().local_gadget.owner, DANICA),
        int(p().local_gadget.id, SUMMON),
        int(p().local_gadget.kind, 42114003),
    ];
    combat.command(0, p().local_gadget.command, &bullet.concat());
    let made = |by, x| {
        let entry = [
            int(p().reaction.target, by),
            int(p().reaction.kind, p().particle.made),
            group(p().effect.head, &[int(p().effect.number, 264)]),
            group(p().reaction.data, &[place(p().particle.position, x)]),
        ];
        group(p().reaction.entry, &entry)
    };
    let there = |id, item, x, owner: &[u64]| {
        let info = group(p().particle.info, &[int(p().particle.item, item)]);
        let mut gadget = vec![group(p().particle.ball, &[info])];
        gadget.extend(owner.iter().map(|o| int(p().entity.gadget_owner, *o)));
        let entity = [
            int(p().entity.id, id),
            group(p().entity.motion, &[place(p().motion.position, x)]),
            group(p().entity.gadget, &gadget),
        ];
        group(p().appear.entity, &entity)
    };
    let gone = |id, reason| {
        let d = &p().disappear;
        [int(d.entities, id), int(d.reason, reason)].concat()
    };
    let energy = |entity, item| {
        let reason = [int(c.energy_reason, c.picked), int(c.items, item)].concat();
        [int(c.prop, 1002), int(c.entity, entity), reason].concat()
    };
    for entity in [DANICA, ODETTE] {
        let mut full = props(p().props.prop, &[(72, 60.0), (1002, 60.0)]);
        full.push(int(p().props.entity, entity));
        combat.command(0, p().props.command, &full.concat());
    }
    let (reports, appear) = (p().reaction.command, p().appear.command);
    combat.command(1000, p().combat.command, &hit(ODETTE, SLIME, 100.0, 1, &[]));
    // Two makers at the same place, and a third one elsewhere at the same time.
    let all = [made(ODETTE, 5.0), made(SUMMON, 5.0), made(DANICA, 9.0)];
    combat.command(1100, reports, &all.concat());
    let two = [there(501, HYDRO, 5.0, &[]), there(502, HYDRO, 5.0, &[])];
    combat.command(1140, appear, &two.concat());
    combat.command(1140, appear, &there(503, CLEAR, 5.0, &[]));
    combat.command(1150, appear, &there(504, 2002, 7.0, &[SLIME]));
    combat.command(1160, appear, &there(505, HYDRO, 8.0, &[]));
    // Both particles at the same moment, then one that goes away by itself.
    for (item, id) in [(HYDRO, 501), (CLEAR, 503)] {
        for entity in [DANICA, ODETTE] {
            combat.command(2000, c.command, &energy(entity, item));
        }
        let command = p().disappear.command;
        combat.command(2016, command, &gone(id, p().disappear.taken));
    }
    combat.command(3000, p().disappear.command, &gone(502, 1));

    let particles: Vec<_> = events(&combat, "particle").collect();
    let burst = "Avatar_Odette_ElementalBurst";
    let expected = serde_json::json!([
        { "t": 140, "type": "particle", "until": 1016, "from": "c2", "element": "hydro",
          "ability": burst },
        { "t": 140, "type": "particle", "from": "c2", "element": "hydro", "ability": burst },
        { "t": 140, "type": "particle", "until": 1016, "from": "c1", "element": "clear" },
        { "t": 150, "type": "particle", "from": "e1", "element": "hydro", "orb": true },
        { "t": 160, "type": "particle", "from": null, "element": "hydro" },
    ]);
    assert_eq!(serde_json::Value::from(particles), expected);
    let given: Vec<_> = events(&combat, "energy")
        .filter(|e| !e["cause"].is_null())
        .map(|e| serde_json::json!([e["of"], e["element"], e["from"]]))
        .collect();
    let expected = serde_json::json!([
        ["c1", "hydro", "c2"],
        ["c2", "hydro", "c2"],
        ["c1", "clear", "c1"],
        ["c2", "clear", "c1"],
    ]);
    assert_eq!(serde_json::Value::from(given), expected);
}

#[test]
fn keeps_the_fps_and_the_ping() {
    let mut combat = combat();
    let fps = |combat: &mut Combat, at, value| {
        combat.command(at, p().heartbeat.command, &int(p().heartbeat.fps, value));
    };
    // Each entry also has a UID, which must stay out.
    let ping = |combat: &mut Combat, at, values: &[u64]| {
        let entry = |v: &u64| {
            group(
                p().pings.player,
                &[int(12, 700_000_001), int(p().pings.ping, *v)],
            )
        };
        let list: Vec<_> = values.iter().map(entry).collect();
        combat.command(at, p().pings.command, &list.concat());
    };
    fps(&mut combat, 1000, 60);
    ping(&mut combat, 4000, &[14]);
    hit_another(&mut combat, 5000, ODETTE);
    fps(&mut combat, 6000, 60);
    // Nothing tells who is who.
    ping(&mut combat, 6500, &[90, 200]);
    ping(&mut combat, 7000, &[34]);
    fps(&mut combat, 11_000, 30);
    hit_another(&mut combat, 13_000, ODETTE);
    let fight = &combat.fights[0];
    assert_eq!(fight.fps, [(5000, 60), (11_000, 30)]);
    assert_eq!(fight.pings, [(5000, 14), (7000, 34)]);
    // 6 s at 60 then 2 s at 30; 2 s at 14 then 6 s at 34.
    assert_eq!((fight.mean_fps(), fight.mean_ping()), (Some(53), Some(29)));

    let names = Names::load(Lang::English).unwrap();
    let text = fight_file::export(fight, &names, false).unwrap().unwrap();
    assert!(
        text.contains(r#"{"t":6000,"type":"fps","value":30.0}"#),
        "{text}"
    );
    assert!(
        text.contains(r#"{"t":2000,"type":"ping","value":34.0}"#),
        "{text}"
    );
    assert!(!text.contains("700000001"));

    // Too old for the next fight.
    hit_another(&mut combat, 80_000, ODETTE);
    let fight = combat.fights.back().unwrap();
    assert_eq!((fight.mean_fps(), fight.mean_ping()), (None, None));
}

#[test]
fn follows_what_is_left_of_each_element() {
    let mut combat = combat();
    let reports = p().reaction.command;
    let strike = |combat: &mut Combat, at, stamp| {
        let body = hit(ODETTE, SLIME, 100.0, stamp, &[]);
        combat.command(at, p().combat.command, &body);
    };
    let put = |combat: &mut Combat, at, instance, step, element, amount| {
        if let Some((name, value)) = amount {
            combat.command(at, reports, &shared_param(SLIME, name, value));
        }
        let start = buff(SLIME, instance, WORLD, 3, step, &changes(element, &[]));
        combat.command(at, reports, &start);
    };
    // 1U of Hydro, 2 s before the fight.
    let amount = Some(("Ability_StickWater_Durability", 20.0));
    put(&mut combat, 1000, 4, 0, "ElementAbility_StickWater", amount);
    strike(&mut combat, 3000, 1);
    // What was expected, then hits that slow it down.
    combat.command(4000, reports, &timer(SLIME, 4, 13.684, 2.1053));
    combat.command(4000, reports, &timer(SLIME, 4, 13.684, 0.021));
    combat.command(5000, reports, &buff_end(SLIME, 4));
    let amount = Some(("Ability_Freeze_Durability", 36.23));
    put(&mut combat, 5000, 4, 1, "ElementAbility_Freeze", amount);
    combat.command(5100, reports, &buff_end(SLIME, 4));
    // The amount is not told again when it is the same.
    put(&mut combat, 6000, 9, 0, "ElementAbility_StickWater", None);
    put(&mut combat, 6000, 10, 0, "ElementAbility_Burning", None);
    // A shock is not an aura, nor is what the game tells of other effects.
    put(&mut combat, 6000, 11, 2, "ElementAbility_Electric", None);
    combat.command(6000, reports, &timer(SLIME, 11, 99.0, 20.0));
    strike(&mut combat, 7000, 2);

    let file = fight_file::export(
        &combat.fights[0],
        &Names::load(Lang::English).unwrap(),
        false,
    );
    let file: serde_json::Value = serde_json::from_str(&file.unwrap().unwrap()).unwrap();
    let events = file["events"].as_array().unwrap();
    let auras = events.iter().filter(|e| e["type"] == "aura").map(|e| {
        let number = |name: &str| e[name].as_f64();
        let of = e["of"].as_str().unwrap();
        assert_eq!(of, "e1");
        let aura = e["aura"].as_str().unwrap();
        (
            e["t"].as_i64().unwrap(),
            aura,
            number("left"),
            number("rate"),
        )
    });
    assert_eq!(
        auras.collect::<Vec<_>>(),
        [
            (0, "hydro", Some(0.632), Some(0.084)),
            (1000, "hydro", Some(0.547), Some(0.001)),
            (2000, "hydro", Some(0.0), None),
            (2000, "frozen", Some(1.449), Some(0.4)),
            (2100, "frozen", Some(0.0), None),
            (3000, "hydro", Some(0.8), Some(0.084)),
            (3000, "burning", Some(2.0), Some(0.0)),
        ]
    );
}

#[test]
fn follows_the_bond_of_life() {
    const PROP_BOND: u64 = 2004;
    let (c, values) = (&p().change, p().props.command);
    let set = |value: f32| {
        let mut message = props(p().props.prop, &[(PROP_BOND, value)]);
        message.push(int(p().props.entity, ODETTE));
        message.concat()
    };
    let why = |amount: f32, reason| {
        let prop = int(c.prop, PROP_BOND);
        let reason = int(c.bond_reason, reason);
        [prop, int(c.entity, ODETTE), float(c.amount, amount), reason].concat()
    };
    let mut combat = combat();
    combat.command(0, values, &set(0.0));
    combat.command(1000, p().combat.command, &hit(ODETTE, SLIME, 100.0, 1, &[]));
    let changes = [
        (1100, 25090.47, 25090.47, c.bond_given),
        // At the very time of a hit.
        (1200, 23208.686, -1881.784, c.bond_taken),
        // Only a name so far.
        (1300, 23000.0, -208.686, 21),
        (1400, 0.0, -23000.0, c.bond_paid),
    ];
    for (at, value, amount, reason) in changes {
        if at == 1200 {
            let body = hit(ODETTE, SLIME, 100.0, 2, &[]);
            combat.command(at, p().combat.command, &body);
        }
        combat.command(at, values, &set(value));
        combat.command(at, c.command, &why(amount, reason));
    }

    let names = Names::load(Lang::English).unwrap();
    let text = fight_file::export(&combat.fights[0], &names, false);
    let file: serde_json::Value = serde_json::from_str(&text.unwrap().unwrap()).unwrap();
    let events = file["events"].as_array().unwrap();
    let told: Vec<_> = events
        .iter()
        .filter(|e| e["type"] == "bond" || e["type"] == "hit")
        .map(|e| serde_json::json!([e["type"], e["t"], e["value"], e["change"], e["cause"]]))
        .collect();
    let none = serde_json::Value::Null;
    let expected = serde_json::json!([
        ["hit", 0, none, none, none],
        ["bond", 0, 0.0, none, none],
        ["bond", 100, 25090.47, 25090.47, "talent"],
        ["hit", 200, none, none, none],
        ["bond", 200, 23208.686, -1881.784, "drain"],
        ["bond", 300, 23000.0, -208.686, none],
        ["bond", 400, 0.0, -23000.0, "paid"],
    ]);
    assert_eq!(serde_json::Value::from(told), expected);
    assert!(
        combat.fights[0]
            .vitals
            .iter()
            .all(|v| v.gauge != Gauge::Bond)
    );
}

#[test]
fn tells_who_shields_and_what_it_stops() {
    const NOELLE: &str = "Avatar_Noel_Skill_S";
    const BEIDOU: &str = "Avatar_Beidou_ThunderCounter_Handler";
    let effect = |name| changes(name, &[]);
    let reports = p().reaction.command;
    let mut combat = combat();
    let taken = |damage, sent, stamp| {
        let sent = float(p().hit.sent_damage, sent);
        hit(SLIME, ODETTE, damage, stamp, &[sent])
    };
    // On the world: for whoever is on the field. Put twice at once.
    let team = buff(WORLD, 1, DANICA, 3, 6, &effect(NOELLE));
    combat.command(500, reports, &team);
    combat.command(500, reports, &buff_end(WORLD, 1));
    combat.command(500, reports, &team);
    combat.command(1000, p().combat.command, &hit(ODETTE, SLIME, 100.0, 1, &[]));
    combat.command(1100, p().combat.command, &taken(0.0, 900.0, 2));
    // The server's copy does not count twice.
    combat.command(1120, p().combat.command, &taken(0.0, 900.0, 2));
    combat.command(1200, p().combat.command, &taken(300.0, 1000.0, 3));
    combat.command(1200, p().combat.command, &taken(300.0, 1000.0, 3));
    combat.command(1200, reports, &buff_end(WORLD, 1));
    combat.command(1300, p().combat.command, &taken(0.0, 800.0, 4));
    // Only for Danica: it does nothing for Odette.
    let own = buff(DANICA, 2, DANICA, 4, 14, &effect(BEIDOU));
    combat.command(1400, reports, &own);
    combat.command(1500, p().combat.command, &taken(0.0, 700.0, 5));
    // Another step of the same effect.
    combat.command(
        1600,
        reports,
        &buff(WORLD, 3, DANICA, 3, 7, &effect(NOELLE)),
    );
    // Put again and taken off at once.
    combat.command(1700, reports, &team);
    combat.command(1701, reports, &buff_end(WORLD, 1));
    combat.command(2000, p().combat.command, &hit(ODETTE, SLIME, 100.0, 6, &[]));

    let shields: Vec<_> = events(&combat, "shield").collect();
    let expected = serde_json::json!([
        { "t": -500, "type": "shield", "until": 200, "from": "c1", "ability": NOELLE },
        { "t": 400, "type": "shield", "from": "c1", "to": "c1", "ability": BEIDOU },
    ]);
    assert_eq!(serde_json::Value::from(shields), expected);
    let blocked: Vec<_> = events(&combat, "blocked")
        .map(|e| serde_json::json!([e["t"], e["from"], e["to"], e["damage"]]))
        .collect();
    let expected = serde_json::json!([[100, "e1", "c2", 900.0], [200, "e1", "c2", 700.0]]);
    assert_eq!(serde_json::Value::from(blocked), expected);
    assert_eq!(combat.fights[0].total_taken(), 300.0);
}

#[test]
fn tells_the_cooldowns_that_an_effect_starts_resets_or_shortens() {
    const SWORD: &str = "Weapon_Sword_ResetCDWhenSkillHit";
    const YAE: &str = "Avatar_Yae_PermanentSkill_1";
    const BURST: &str = "Avatar_Odette_ElementalBurst";
    const FURY: &str = "Relic_ReactionElectricEnhance";
    let reports = p().reaction.command;
    let mut combat = combat();
    let effect = |name| changes(name, &[]);
    combat.command(100, reports, &buff(ODETTE, 1, ODETTE, 3, 0, &effect(SWORD)));
    combat.command(1000, p().combat.command, &hit(ODETTE, SLIME, 100.0, 1, &[]));
    combat.command(1500, reports, &buff_end(ODETTE, 1));
    // The steps that wait for a hit, and that draw lots.
    for step in [1, 2] {
        let other = buff(ODETTE, 2, ODETTE, 3, step, &effect(SWORD));
        combat.command(1600, reports, &other);
    }
    combat.command(
        1700,
        reports,
        &buff(ODETTE, 4, ODETTE, 3, 0, &effect(SWORD)),
    );
    // Another character's skill, and an enemy.
    combat.command(1800, reports, &buff(ODETTE, 5, ODETTE, 4, 0, &effect(YAE)));
    combat.command(1800, reports, &buff(SLIME, 6, ODETTE, 3, 0, &effect(SWORD)));
    // On someone else, it is not the start of the burst.
    for (number, target) in [(8, ODETTE), (9, DANICA)] {
        let start = buff(target, number, ODETTE, 5, 13, &effect(BURST));
        combat.command(1850, reports, &start);
    }
    combat.command(1900, reports, &buff(ODETTE, 7, ODETTE, 3, 2, &effect(FURY)));
    combat.command(2000, p().combat.command, &hit(ODETTE, SLIME, 100.0, 2, &[]));

    let changes: Vec<_> = events(&combat, "cooldown").collect();
    let reset = |t: i64| {
        serde_json::json!({ "t": t, "type": "cooldown", "of": "c2", "action": "skill",
            "reset": true, "ability": SWORD })
    };
    let shorter = serde_json::json!({ "t": 900, "type": "cooldown", "of": "c2",
        "action": "skill", "seconds": -1.0, "ability": FURY });
    let start = serde_json::json!({ "t": 850, "type": "cooldown", "of": "c2",
        "action": "burst", "skill": 11505, "start": true, "ability": BURST });
    assert_eq!(changes, [reset(-900), reset(700), start, shorter]);

    let names = Names::load(Lang::English).unwrap();
    let records = |fight: &Fight| {
        let text = fight_file::export(fight, &names, false).unwrap().unwrap();
        let file: serde_json::Value = serde_json::from_str(&text).unwrap();
        file.get("records").cloned()
    };
    let mut fight = combat.fights[0].clone();
    assert_eq!(records(&fight), Some(serde_json::json!(["cooldown"])));
    // Saved before the changes were kept.
    fight.cooldowns = None;
    assert_eq!(records(&fight), None);
}
