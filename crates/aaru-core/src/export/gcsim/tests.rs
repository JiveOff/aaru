use super::config::{KNOWN, key, max_level, target};
use super::notation::turns_words;
use super::rotation::{MAVUIKA, SKIRK, VARESA, ends_spin, spins};
use super::*;
use crate::account::gear;
use crate::account::roster::Roster;
use crate::combat::origins::{Origin, hash};
use crate::combat::{
    Cast, Element, Entity, EntityId, Fight, Gait, Hit, Kind, Motion, Move, Source,
};
use crate::lang::Lang;
use crate::names::Names;

const FURINA: u64 = 10000089;

fn fight(casts: &[(i64, u64, Move)]) -> Fight {
    let cast = |&(at, avatar, kind): &(i64, u64, Move)| Cast {
        at,
        avatar,
        kind,
        paid: kind == Move::Burst,
        skill: None,
        held: false,
    };
    Fight {
        casts: casts.iter().map(cast).collect(),
        ..Fight::default()
    }
}

#[test]
fn a_press_repeated_keeps_the_hold() {
    let mut fight = fight(&[(0, FURINA, Move::Skill), (300, FURINA, Move::Skill)]);
    fight.casts[1].held = true;
    let turns = turns(&rotation(&fight), true);
    assert_eq!(turns[0].words, ["hE"]);
}

fn walked(casts: &[(i64, Move)], motions: &[(i64, Gait)]) -> String {
    let casts: Vec<_> = casts.iter().map(|(at, kind)| (*at, SKIRK, *kind)).collect();
    let mut fight = fight(&casts);
    let motion = |&(at, gait): &(i64, Gait)| Motion {
        at,
        avatar: SKIRK,
        gait,
    };
    fight.motions = motions.iter().map(motion).collect();
    turns_words(&rotation(&fight), true).join(" ")
}

#[test]
fn a_short_walk_cuts_an_attack_or_a_dash() {
    use Gait::{Busy, Run, Sprint, Still};
    use Move::{Charged, Dash, Normal, Press, Skill};
    let casts = [
        (0, Normal(3)),
        // Pressed too early, then again.
        (200, Press),
        (400, Press),
        (600, Normal(1)),
        (800, Normal(2)),
        (830, Dash),
        (1200, Normal(1)),
    ];
    let walks = [
        (-400, Busy),
        (250, Run),
        (420, Busy),
        (830, Gait::Dash),
        (950, Run),
        (1030, Busy),
    ];
    assert_eq!(walked(&casts, &walks), "N3W N2DW N1");
    // Without a walk after the dash, or with a sprint.
    assert_eq!(walked(&casts, &walks[..4]), "N3W N2D N1");
    let sprint = [(830, Gait::Dash), (950, Sprint), (1030, Busy)];
    assert_eq!(walked(&casts, &sprint), "N3 N2D N1");
    // Nothing is known of the fights saved without it.
    assert_eq!(walked(&casts, &[]), "N3 N2D N1");

    let two = [(0, Normal(3)), (1200, Normal(1))];
    let gap = |first, second| walked(&two, &[(-400, Busy), first, second, (900, Busy)]);
    // Standing still first, or going somewhere.
    assert_eq!(gap((300, Still), (700, Run)), "N3 N1");
    assert_eq!(gap((200, Run), (400, Still)), "N3 N1");
    assert_eq!(
        walked(&two, &[(-400, Busy), (200, Run), (900, Busy)]),
        "N3 N1"
    );

    // What comes next is not part of the same string, and a skill is not cut.
    let charged = [
        (0, Normal(3)),
        (700, Charged),
        (900, Skill),
        (1500, Normal(1)),
    ];
    let walks = [
        (-400, Busy),
        (200, Run),
        (400, Busy),
        (1000, Run),
        (1100, Busy),
    ];
    assert_eq!(walked(&charged, &walks), "N3W C E N1");
}

#[test]
fn walks_can_be_left_out() {
    let action = |kind, walk| Action {
        avatar: SKIRK,
        kind,
        at: 0,
        until: 0,
        held: false,
        by_attack: false,
        walk,
    };
    let actions = [
        action(Move::Normal(3), Some(1)),
        action(Move::Normal(3), None),
        action(Move::Dash, Some(1)),
        action(Move::Charged, None),
    ];
    assert_eq!(turns_words(&actions, true), ["N3W", "N3DW", "C"]);
    // Exactly what is written when no walk is read.
    let without = actions.map(|a| Action { walk: None, ..a });
    assert_eq!(turns_words(&actions, false), ["N3", "N3DC"]);
    assert_eq!(turns_words(&without, true), ["N3", "N3DC"]);
}

fn pressed(avatar: u64, presses: &[(i64, u64)]) -> Fight {
    let casts: Vec<_> = presses.iter().map(|p| (p.0, avatar, Move::Skill)).collect();
    let mut fight = fight(&casts);
    for (cast, (_, skill)) in fight.casts.iter_mut().zip(presses) {
        cast.skill = Some(*skill);
    }
    fight
}

fn skills(avatar: u64, presses: &[(i64, u64)], hits: &[i64]) -> String {
    let mut fight = pressed(avatar, presses);
    let source = Source::Avatar {
        entity: 1,
        avatar,
        team: true,
    };
    let ability = gear::cast(presses[0].1).and_then(|c| c.ability.as_deref());
    let hits = hits.iter().map(|at| Hit {
        ability: ability.map(hash),
        ..hit(*at, source, Origin::Skill)
    });
    // Taken by a shield: it counts too.
    fight.absorbed = hits.collect();
    turns_words(&rotation_so_far(&fight, i64::MAX), true).join(" ")
}

#[test]
fn counts_each_stage_of_a_skill() {
    let doom = |presses: &[i64], hits: &[i64]| {
        let presses: Vec<_> = presses.iter().map(|at| (*at, 11498)).collect();
        skills(10000149, &presses, hits)
    };
    // A tester's fight, 2026-12-29: "EEE".
    let hits = [14725, 14834, 14958, 15052, 15147, 15239, 15816, 17428];
    assert_eq!(doom(&[14695, 15411, 16177], &hits), "3E");
    // Mashed all along: during the first stage, which hits at once, then the others.
    let mashed: Vec<i64> = (14695..16400).step_by(150).collect();
    assert_eq!(doom(&mashed, &hits), "3E");
    // Pressed too early, then again. Seen in game, 2026-12-29.
    let hits = [22443, 22536, 22645, 22739, 22769, 22940, 25183];
    assert_eq!(doom(&[22334, 23954, 24765], &hits), "2E");
}

#[test]
fn counts_each_tap_that_feeds_lumi() {
    let linnea = |presses: &[(i64, u64)]| skills(10000130, presses, &[]);
    assert_eq!(linnea(&[(0, 11302), (190, 11306), (300, 11306)]), "3E");
    assert_eq!(linnea(&[(0, 11302), (450, 11306), (600, 11306)]), "3E");
    // Her first skill mashed is still one.
    assert_eq!(linnea(&[(0, 11302), (150, 11302)]), "E");
}

#[test]
fn counts_each_thing_thrown_by_a_skill() {
    // Presses of Clorinde's lunge after her skill, then who hit and when.
    let clorinde = |first: i64, lunges: &[i64], hits: &[(i64, EntityId)]| {
        let lunges = lunges.iter().map(|at| (*at, 10983));
        let presses: Vec<_> = std::iter::once((first, 10982)).chain(lunges).collect();
        let mut fight = pressed(10000098, &presses);
        let ability = Some(hash("Avatar_Clorinde_ElementalArt_Dodge"));
        let source = Source::Avatar {
            entity: 1,
            avatar: 10000098,
            team: true,
        };
        let hits = hits.iter().map(|(at, attacker)| Hit {
            ability,
            attacker: *attacker,
            indirect: true,
            ..hit(*at, source, Origin::Skill)
        });
        fight.hits = hits.collect();
        turns_words(&rotation_so_far(&fight, i64::MAX), true).join(" ")
    };
    // Mashed against two enemies on 2026-12-29: four lunges hit. Two more were made in
    // the void, at 3054 and 5072, which nothing in the fight tells.
    let mashed = [
        1092, 1795, 1997, 2153, 2339, 2494, 2774, 2976, 3194, 4008, 4242, 5071,
    ];
    let hits = [
        (2168, 1517),
        (2386, 1518),
        (2820, 1519),
        (4336, 1527),
        (4336, 1527),
    ];
    assert_eq!(clorinde(733, &mashed, &hits), "5E");
    // Against a boss, one at a time, each hitting several times.
    let hits = [(4812, 1581), (6948, 1590), (7104, 1590), (8971, 1595)];
    assert_eq!(clorinde(2586, &[4563, 6777, 8801], &hits), "4E");
    // Pressed twice for one lunge, long after the skill.
    assert_eq!(clorinde(0, &[2000, 2200], &[(2380, 7)]), "2E");
    // Nothing hit: mashed, as far as can be told.
    assert_eq!(clorinde(0, &[300, 500, 700], &[]), "E");
}

#[test]
fn counts_each_charge_of_a_skill() {
    let yae = |presses: &[i64]| {
        let presses: Vec<_> = presses.iter().map(|at| (*at, 10582)).collect();
        skills(10000058, &presses, &[])
    };
    // Seen in game on 2026-12-27, with as many totems.
    assert_eq!(yae(&[0, 592, 1290]), "3E");
    assert_eq!(yae(&[0, 575]), "2E");
    assert_eq!(yae(&[0, 188, 892, 1516]), "3E");
    // No charge left.
    assert_eq!(yae(&[0, 600, 1200, 1800, 2400]), "3E");
    // Nefer, mashed: one hit each time, seen in game on 2026-12-28.
    for last in [528, 481] {
        let nefer = [0, 155, 310, last].map(|at| (at, 11222));
        assert_eq!(skills(10000122, &nefer, &[]), "E");
    }
    // One charge, even when it hurts.
    let furina = [(0, 10892), (600, 10892)];
    assert_eq!(skills(FURINA, &furina, &[300]), "E");
    // Two for Xiao.
    let xiao = [0, 400, 800].map(|at| (at, 10262));
    assert_eq!(skills(10000026, &xiao, &[]), "2E");
}

#[test]
fn tells_which_button_ends_durins_skill() {
    let durin = |presses: &[(i64, u64)]| skills(10000123, presses, &[]);
    // Each followed by one hit of `Avatar_Durin_ElementalArt_White` in game.
    assert_eq!(durin(&[(0, 11232), (141, 11233), (312, 11233)]), "2E");
    assert_eq!(durin(&[(0, 11232), (218, 11233)]), "2E");
    assert_eq!(durin(&[(0, 11232), (202, 11233), (358, 11233)]), "2E");
    // The attack button, mashed, then later.
    assert_eq!(durin(&[(0, 11232), (180, 11234), (350, 11234)]), "EN");
    assert_eq!(durin(&[(0, 11232), (1500, 11234)]), "EN");
    // Both buttons: only one skill comes.
    assert_eq!(
        durin(&[(0, 11232), (31, 11234), (187, 11233), (249, 11234)]),
        "EN"
    );
    assert_eq!(durin(&[(0, 11232), (150, 11232)]), "E");
}

#[test]
fn varesas_held_skill_is_not_a_dash() {
    use Move::{Charged, Dash, Plunge, Skill};
    let played = |avatar, dash| {
        let fight = fight(&[
            (0, avatar, Skill),
            (dash, avatar, Dash),
            (1720, avatar, Charged),
            (2509, avatar, Plunge),
            (3400, avatar, Dash),
        ]);
        turns_words(&rotation_so_far(&fight, i64::MAX), true).join(" ")
    };
    // A player's fight, 2027-01-02.
    assert_eq!(played(VARESA, 209), "hE CPD");
    assert_eq!(played(VARESA, 650), "E DCPD");
    assert_eq!(played(SKIRK, 209), "E DCPD");
}

#[test]
fn a_skill_that_follows_another_counts() {
    let odette = |presses: &[(i64, u64)]| skills(10000150, presses, &[]);
    // The same fight: "EE".
    assert_eq!(odette(&[(-406, 11502), (316, 11503)]), "2E");
    // Mashed, until after the end.
    let mashed = [
        (0, 11502),
        (200, 11502),
        (700, 11503),
        (900, 11503),
        (1100, 11502),
    ];
    assert_eq!(odette(&mashed), "2E");
    // Three numbers of Diluc.
    let diluc = [(0, 10161), (600, 10162), (1200, 10163)];
    assert_eq!(skills(10000016, &diluc, &[]), "3E");
    // Kazuha, in a saved fight: too close to be three uses.
    let kazuha = [(0, 10472), (170, 10473), (420, 10474)];
    assert_eq!(skills(10000047, &kazuha, &[]), "E");
}

#[test]
fn writes_what_was_played() {
    use Move::{Burst, Charged, Dash, Jump, Normal, Press, Skill};
    let fight = fight(&[
        (1000, FURINA, Dash),
        (5000, FURINA, Skill),
        // Attack with no hit coming out.
        (5700, FURINA, Press),
        // Skill button mashed.
        (7800, SKIRK, Skill),
        (7950, SKIRK, Skill),
        (8000, SKIRK, Press),
        (8100, SKIRK, Skill),
        (8400, SKIRK, Normal(1)),
        (8700, SKIRK, Normal(2)),
        // The third hit lands twice.
        (9000, SKIRK, Normal(3)),
        (9200, SKIRK, Normal(3)),
        (9500, SKIRK, Normal(1)),
        (9800, SKIRK, Normal(3)),
        (10100, SKIRK, Normal(1)),
        (10500, SKIRK, Charged),
        (10700, SKIRK, Charged),
        (11000, SKIRK, Dash),
        (11200, SKIRK, Burst),
        (12000, SKIRK, Jump),
    ]);
    let names = Names::load(Lang::English).unwrap();
    assert_eq!(
        notation(&fight, &names, true),
        "Furina E > Skirk E 2N3 N1CD Q J"
    );
    let first = rotation(&fight)[2];
    assert_eq!((first.kind, first.at), (Normal(3), 3000));
    assert_eq!(
        config(&fight, &Roster::default(), &names),
        Err(Problem::Incomplete)
    );
}

#[test]
fn a_shield_that_takes_everything_does_not_end_the_rotation() {
    use Move::{Burst, Skill};
    let mut fight = fight(&[
        (0, FURINA, Skill),
        (1000, FURINA, Burst),
        (9000, SKIRK, Skill),
        (20_000, FURINA, Burst),
    ]);
    let source = Source::Avatar {
        entity: 1,
        avatar: FURINA,
        team: true,
    };
    fight.hits = vec![hit(1500, source, Origin::Burst)];
    fight.absorbed = vec![hit(21_000, source, Origin::Burst)];
    let names = Names::load(Lang::English).unwrap();
    assert_eq!(
        notation(&fight, &names, true),
        "Furina E Q > Skirk E > Furina Q"
    );
    // The page ends the buffs and its axis there too.
    assert_eq!(fight.dealt(), Some((1500, 21_000)));
}

#[test]
fn follows_who_is_on_the_field() {
    use Move::{Normal, Skill};
    let mut fight = fight(&[
        (1000, FURINA, Skill),
        // Sent just before the swap.
        (2950, SKIRK, Skill),
        (3400, SKIRK, Normal(1)),
    ]);
    let told = |fight: &Fight| {
        let stays = stays(fight, true).into_iter();
        let stays = stays.map(|s| (s.from, s.to, s.avatar, s.words.join(" ")));
        stays.collect::<Vec<_>>()
    };
    let (never, e) = (i64::MAX, "E".to_owned());
    let guessed = [
        (1000, 2950, FURINA, e.clone()),
        (2950, never, SKIRK, "E N1".into()),
    ];
    assert_eq!(told(&fight), guessed);
    fight.own = [(1, FURINA), (2, SKIRK)].into();
    fight.field = vec![(0, 1), (3000, 2), (5000, 1)];
    let known = [
        (0, 3000, FURINA, e),
        (3000, 5000, SKIRK, "E N1".into()),
        (5000, never, FURINA, String::new()),
    ];
    assert_eq!(told(&fight), known);
    // Saved without who was there before the first hit: only the actions tell.
    fight.field = vec![(3000, 2)];
    let late = [
        (1000, 2950, FURINA, "E".into()),
        (2950, never, SKIRK, "E N1".into()),
    ];
    assert_eq!(told(&fight), late);
}

#[test]
fn a_step_landing_after_a_burst_or_a_dash_is_not_a_new_string() {
    use Move::{Burst, Dash, Normal};
    let fight = fight(&[
        (0, SKIRK, Normal(1)),
        (700, SKIRK, Normal(3)),
        (800, SKIRK, Burst),
        (900, SKIRK, Normal(3)),
        (1700, SKIRK, Normal(1)),
        (2000, SKIRK, Dash),
        (2200, SKIRK, Normal(1)),
        (2800, SKIRK, Normal(3)),
        (3000, SKIRK, Dash),
        // Long enough after the dash for three new hits.
        (4200, SKIRK, Normal(3)),
    ]);
    let names = Names::load(Lang::English).unwrap();
    assert_eq!(notation(&fight, &names, true), "Skirk N3 Q N1D N3D N3");
}

#[test]
fn tells_when_skirk_held_her_skill() {
    use Move::{Burst, Normal, Skill};
    let mut fight = fight(&[
        (5000, SKIRK, Skill),
        (6000, SKIRK, Burst),
        (6800, SKIRK, Normal(1)),
        (20_000, SKIRK, Skill),
        (21_000, SKIRK, Burst),
    ]);
    fight.casts[1].paid = false;
    let source = Source::Avatar {
        entity: 2,
        avatar: SKIRK,
        team: true,
    };
    fight.hits = vec![
        hit(6800, source, Origin::Attack),
        hit(23_000, source, Origin::Burst),
    ];
    let names = Names::load(Lang::English).unwrap();
    assert_eq!(notation(&fight, &names, true), "Skirk E Q N1 hE Q");
}

#[test]
fn counts_the_turns_of_mavuika_on_her_bike() {
    use Move::{Charged, Dash, Skill};
    let mut fight = fight(&[
        (0, MAVUIKA, Skill),
        (1000, MAVUIKA, Charged),
        // The hit that ends it.
        (4000, MAVUIKA, Charged),
        (6000, MAVUIKA, Charged),
        (7500, MAVUIKA, Dash),
        (9000, SKIRK, Charged),
    ]);
    let source = |avatar| Source::Avatar {
        entity: 2,
        avatar,
        team: true,
    };
    let attack = |at, avatar| hit(at, source(avatar), Origin::Attack);
    fight.hits = vec![
        attack(1000, MAVUIKA),
        attack(1700, MAVUIKA),
        hit(1900, source(MAVUIKA), Origin::Skill),
        attack(2000, SKIRK),
        attack(2400, MAVUIKA),
        attack(4000, MAVUIKA),
        attack(6000, MAVUIKA),
        attack(9000, SKIRK),
        attack(9600, SKIRK),
    ];
    let actions = rotation(&fight);
    let start = rotation_start(&fight, i64::MAX).unwrap();
    let turns = |i: usize| {
        (
            spins(&fight, start, &actions[i..]),
            ends_spin(&actions[i..]),
        )
    };
    assert_eq!(turns(1), (3, true));
    assert_eq!(turns(3), (1, false));
    assert_eq!(turns(5), (1, false));
}

fn hit(at: i64, source: Source, origin: Origin) -> Hit {
    Hit {
        at,
        attacker: 2,
        owner: 2,
        source,
        indirect: false,
        target: 1,
        damage: 1.0,
        crit: false,
        element: Element::Cryo,
        origin,
        ability: None,
        gadget: None,
        boost: None,
        direct: None,
        on_cryo: false,
        event: None,
        step: None,
        impact: None,
    }
}

#[test]
fn leaves_out_bursts_pressed_without_energy() {
    use Move::{Burst, Skill};
    let mut fight = fight(&[
        (0, FURINA, Skill),
        // Mashed until the energy comes, much later.
        (1000, FURINA, Burst),
        (1500, FURINA, Burst),
        (9000, FURINA, Burst),
        (12_000, SKIRK, Skill),
        // In her stance: free, and no damage of its own.
        (13_000, SKIRK, Burst),
        // Out of it, without enough energy, then with.
        (20_000, SKIRK, Burst),
        (30_000, SKIRK, Burst),
    ]);
    fight.casts[5].paid = false;
    let names = Names::load(Lang::English).unwrap();
    let burst = |at, avatar| {
        let source = Source::Avatar {
            entity: 2,
            avatar,
            team: true,
        };
        hit(at, source, Origin::Burst)
    };
    // Skirk's burst never hurt anyone: nothing to tell her presses apart.
    fight.hits = vec![burst(10_500, FURINA), burst(40_000, FURINA)];
    assert_eq!(notation(&fight, &names, true), "Furina E Q > Skirk E 3Q");
    // During the fight, a burst just pressed may still land.
    let bursts = |now| {
        let actions = rotation_so_far(&fight, now);
        actions.iter().filter(|a| a.kind == Burst).count()
    };
    assert_eq!((bursts(1600), bursts(8000)), (5, 4));
    fight.hits.insert(1, burst(32_000, SKIRK));
    assert_eq!(notation(&fight, &names, true), "Furina E Q > Skirk E 2Q");
    let at: Vec<i64> = rotation(&fight).iter().map(|a| a.at).collect();
    assert_eq!(at, [0, 9000, 12_000, 13_000, 30_000]);
}

#[test]
fn only_bosses_resist_freezing() {
    let names = Names::load(Lang::English).unwrap();
    let line = |monster| {
        let mut fight = fight(&[]);
        let enemy = Entity {
            kind: Kind::Monster(monster),
            level: Some(100),
            hp: None,
            max_hp: None,
            resists: None,
        };
        fight.enemies.insert(1, enemy);
        fight.hits.push(hit(0, Source::Unattributed, Origin::Other));
        target(&fight, &names)
    };
    // All-Devouring Narwhal, then a slime.
    assert!(line(29090101).contains(" freeze_resist=1 "));
    assert!(line(20011001).contains(" freeze_resist=0 "));
}

#[test]
fn copies_the_resistances_read_in_the_game() {
    let names = Names::load(Lang::English).unwrap();
    let line = |resists| {
        let mut fight = fight(&[]);
        // The table says 30% Physical, the game says otherwise.
        let enemy = Entity {
            kind: Kind::Monster(84102022),
            level: Some(100),
            hp: None,
            max_hp: None,
            resists,
        };
        fight.enemies.insert(1, enemy);
        fight.hits.push(hit(0, Source::Unattributed, Origin::Other));
        target(&fight, &names)
    };
    let read = line(Some([-0.2, 0.1, 0.5, 0.15, 0.25, 0.7, 0.3, 0.0]));
    let expected = "target lvl=100 physical=-0.2 pyro=0.1 hydro=0.5 dendro=0.15 \
                        electro=0.25 cryo=0.7 anemo=0.3 geo=0 ";
    assert!(read.starts_with(expected), "{read}");
    assert!(line(None).starts_with("target lvl=100 physical=0.3 pyro=0.1 "));
}

#[test]
fn writes_names_the_way_gcsim_expects() {
    let names = Names::load(Lang::English).unwrap();
    assert!(KNOWN.characters.contains(&key(&names.avatar(SKIRK))));
    assert_eq!(key("Mistsplitter Reforged"), "mistsplitterreforged");
    assert_eq!((max_level(80, 5), max_level(90, 6)), (80, 90));
    assert_eq!(max_level(95, 6), 95);
}
