use super::rotation::steps;
use super::*;
use crate::combat::{Cast, Move};
use crate::export::gcsim;

const RAIDEN: u64 = 10000052;

const XINGQIU: u64 = 10000025;

const BENNETT: u64 = 10000032;

/// Opens on Raiden's skill, then loops over the rest every 10 s.
fn rotation() -> Rotation {
    serde_json::from_str(
        r#"{"id":"a","by":"","note":"","team":[10000052,10000025,10000032],
            "cons":[0,0,0],"dps":1000,"loop":[1,100],
            "steps":"0:E:0 1:E:10 1:Q:20 2:Q:40 0:Q:60 0:N3C:80"}"#,
    )
    .unwrap()
}

fn played(steps: &[(i64, u64, &str)]) -> Vec<Step> {
    let step = |&(at, avatar, word): &(i64, u64, &str)| Step {
        avatar,
        word: word.into(),
        at,
    };
    steps.iter().map(step).collect()
}

fn follow(steps: &[(i64, u64, &str)]) -> Progress {
    Progress::follow(&rotation(), &played(steps), true)
}

fn next(progress: &Progress) -> (u64, &str, i64) {
    let next = &progress.next[0];
    (next.avatar, &next.word, next.at)
}

const OPENING: [(i64, u64, &str); 5] = [
    (0, RAIDEN, "E"),
    (1000, XINGQIU, "E"),
    (2000, XINGQIU, "Q"),
    (4000, BENNETT, "Q"),
    (6000, RAIDEN, "Q"),
];

#[test]
fn moves_on_with_each_step_and_starts_over() {
    assert_eq!(next(&follow(&[])), (RAIDEN, "E", 0));
    assert_eq!(next(&follow(&OPENING[..2])), (XINGQIU, "Q", 2000));

    let mut all = OPENING.to_vec();
    all.push((8000, RAIDEN, "N2"));
    assert_eq!(next(&follow(&all)), (RAIDEN, "N3C", 8000), "still going on");
    all[5].2 = "N3CD";
    assert_eq!(next(&follow(&all)), (XINGQIU, "E", 11_000));
    all.push((11_000, XINGQIU, "E"));
    let progress = follow(&all);
    assert_eq!(next(&progress), (XINGQIU, "Q", 12_000));
    assert_eq!(progress.score(), (7, 7));
    assert!(progress.past.iter().all(|p| p.verdict == Verdict::Good));
}

#[test]
fn tells_when_to_play_the_next_step() {
    assert_eq!(follow(&[]).wait, None);
    // Counted from the last step as played, 500 ms late here.
    let wait = follow(&[(0, RAIDEN, "E"), (1500, XINGQIU, "E")]).wait;
    let (from, until) = (1500, 2500);
    assert_eq!(wait, Some(Wait { from, until }));

    let mut steps = OPENING.to_vec();
    assert!(!follow(&steps).ongoing);
    steps.push((8000, RAIDEN, "N1"));
    assert!(follow(&steps).ongoing);
}

#[test]
fn the_wait_is_in_real_time() {
    let press = |at, kind| Cast {
        at,
        avatar: RAIDEN,
        kind,
        paid: false,
        skill: None,
        held: false,
    };
    let fight = Fight {
        casts: vec![press(99_000, Move::Dash), press(100_000, Move::Skill)],
        ..Fight::default()
    };
    let progress = Progress::new(&rotation(), Some(&fight), Some(100_300));
    let (from, until) = (100_000, 101_000);
    assert_eq!(progress.wait, Some(Wait { from, until }));
}

#[test]
fn only_counts_what_is_done_during_a_training() {
    let press = |at| Cast {
        at,
        avatar: RAIDEN,
        kind: Move::Skill,
        paid: false,
        skill: None,
        held: false,
    };
    let fight = |times: &[i64]| Fight {
        casts: times.iter().copied().map(press).collect(),
        ..Fight::default()
    };
    let rotation = Box::leak(Box::new(rotation()));
    let mut session = Session::new(rotation, 10_000);
    let part = |session: &Session, times: &[i64]| {
        let part = session.part(Cow::Owned(fight(times)))?;
        Some(part.casts.iter().map(|c| c.at).collect::<Vec<_>>())
    };
    assert_eq!(part(&session, &[2_000, 9_000]), None);
    // Started in the middle of a fight.
    assert_eq!(part(&session, &[9_000, 11_000]), Some(vec![11_000]));
    session.end = Some(20_000);
    assert_eq!(part(&session, &[12_000, 21_000]), Some(vec![12_000]));
    assert_eq!(part(&session, &[21_000]), None);
    assert!(session.attempt(&Combat::default(), 15_000).is_none());
}

#[test]
fn tells_what_went_wrong() {
    let progress = follow(&[
        (0, RAIDEN, "E"),
        (3500, XINGQIU, "E"),
        (6500, BENNETT, "Q"),
        (8500, RAIDEN, "Q"),
        (10_500, RAIDEN, "N1"),
        (11_000, XINGQIU, "E"),
    ]);
    let verdicts: Vec<_> = progress.past.iter().map(|p| p.verdict).collect();
    assert_eq!(
        verdicts,
        [
            Verdict::Good,
            Verdict::Late(2500),
            Verdict::Skipped,
            Verdict::Good,
            Verdict::Good,
            Verdict::Short,
            Verdict::Good,
        ]
    );
    assert_eq!(progress.score(), (6, 7));
}

#[test]
fn a_stray_button_does_not_lose_the_player() {
    let progress = follow(&[(0, RAIDEN, "E"), (500, BENNETT, "E"), (1000, XINGQIU, "E")]);
    assert_eq!(progress.extra.len(), 1);
    assert_eq!(next(&progress), (XINGQIU, "Q", 2000));
}

#[test]
fn an_attack_that_hits_nothing_is_not_a_mistake() {
    let mut steps = OPENING.to_vec();
    steps.push((11_000, XINGQIU, "E"));
    let progress = follow(&steps);
    assert_eq!(progress.past[5].verdict, Verdict::Unseen);
    assert_eq!(progress.score(), (6, 6));
}

#[cfg(feature = "training")]
#[test]
fn suggests_the_current_team_first() {
    let expected = &all()[0];
    let found = playable(&expected.team, &Roster::default());
    assert_eq!(found.len(), all().len());
    assert!(found[0].is_for(&expected.team));
}

#[test]
fn dashes_belong_to_the_string_before_them() {
    let cast = |at, kind| Cast {
        at,
        avatar: RAIDEN,
        kind,
        paid: false,
        skill: None,
        held: false,
    };
    let fight = Fight {
        casts: vec![
            cast(0, Move::Skill),
            cast(100, Move::Dash),
            cast(1000, Move::Normal(1)),
            cast(1300, Move::Normal(2)),
            cast(1500, Move::Charged),
            cast(1700, Move::Dash),
            cast(2500, Move::Normal(1)),
        ],
        ..Fight::default()
    };
    let words: Vec<_> = steps(&gcsim::rotation(&fight))
        .into_iter()
        .map(|s| s.word)
        .collect();
    assert_eq!(words, ["E", "N2CD", "N1"]);
}

#[cfg(not(feature = "training"))]
#[test]
fn a_normal_build_has_no_catalogue() {
    assert!(all().is_empty());
}

#[cfg(feature = "training")]
#[test]
fn the_whole_catalogue_can_be_read() {
    assert!(all().len() > 1000);
    for (i, rotation) in all().iter().enumerate() {
        let steps = rotation.steps();
        let written = rotation.steps.split(' ').count();
        assert_eq!(steps.len(), written, "{}", rotation.id);
        assert_eq!(rotation.team.len(), rotation.constellations.len());
        assert!(steps.is_sorted_by_key(|s| s.at), "{}", rotation.id);
        // Played exactly as written, there is nothing to say. Checked on some
        // of them only: it is slow without optimization.
        if i % 50 != 0 {
            continue;
        }
        let perfect = Progress::follow(rotation, &steps, false);
        assert_eq!(perfect.past.len(), steps.len(), "{}", rotation.id);
        assert!(perfect.past.iter().all(|p| p.verdict == Verdict::Good));
    }
}
