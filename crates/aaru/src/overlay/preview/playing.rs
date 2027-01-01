//! The examples of the first launch, which play on their own, over and over.

use std::time::{Duration, Instant};

use super::*;
use crate::overlay::motion::Fade;
use crate::overlay::pity;
use crate::view::motion::{glide, smooth};

const FADE: f32 = 0.35;

/// When each thing is played in the fight: the place in `DEMO`, and the word.
const PLAYED: [(f32, usize, &str); 11] = [
    (0.5, 2, "E"),
    (1., 2, "N2"),
    (1.9, 1, "E"),
    (2.4, 1, "Q"),
    (3.2, 3, "E"),
    (3.7, 3, "Q"),
    (4.6, 0, "Q"),
    (5.7, 0, "N2C"),
    (6.6, 0, "1N1D"),
    (7.4, 0, "2N1D"),
    (8.2, 0, "3N1D"),
];

/// From when to when each one of `DEMO` deals damage.
const DEALT: [[f32; 2]; 4] = [[4.9, 9.8], [2.1, 9.8], [0.7, 2.6], [3.4, 6.]];

/// When each buff of the example comes.
const BUFFED: [f32; 6] = [0.6, 0.9, 4.7, 2., 2.5, 3.8];

const FIGHT: f32 = 11.;

/// Everything has been played.
const FOUGHT: f32 = 9.8;

/// The chests on the way: when the walk begins and when it ends.
const WALKS: [[f32; 2]; 2] = [[1., 3.4], [4.9, 7.7]];

const TURN: f32 = 0.45;

/// From the end of a walk until it is taken, then until the radar is as wide as before.
const TAKES: f32 = 0.5;

const WIDENS: f32 = 0.7;

const EXPLORING: f32 = 8.9;

/// Ten wishes at once, each time: when, how many since the last 5-star, and the 50/50s lost.
const WISHED: [(f32, u32, u32); 5] = [
    (0., 41, 2),
    (1.3, 51, 2),
    (3., 61, 2),
    (6.2, 71, 2),
    (8., 4, 3),
];

/// The one for which Pepe comes.
const LUCKY: usize = 2;

const WISHING: f32 = 11.5;

/// Where an example is, and how clear it is as it ends and begins again.
fn turn(time: f32, length: f32) -> (f32, f32) {
    let now = time.rem_euclid(length);
    let begins = if time < length {
        1.
    } else {
        smooth(now, (0., FADE))
    };
    (now, begins - smooth(now, (length - FADE, FADE)))
}

fn ago(seconds: f32) -> Option<Instant> {
    Instant::now().checked_sub(Duration::from_secs_f32(seconds.max(0.)))
}

impl Preview {
    fn still(text: &'static Text, display: Display) -> Self {
        Self {
            text,
            display,
            motion: Motion::default(),
            span: None,
            light: 1.,
        }
    }

    /// A made-up fight, for someone who has not played yet. `None`: once it has been played.
    pub fn fighting(text: &'static Text, names: &Names, time: Option<f32>) -> Self {
        let (now, light) = time.map_or((FOUGHT, 1.), |time| turn(time, FIGHT));
        let since = now - DEALT[2][0];
        let team = |now: f32| {
            let length = f64::from(FOUGHT - DEALT[2][0]);
            let seconds = f64::from(now - DEALT[2][0]).max(1.);
            let members = DEMO.into_iter().zip(DEALT);
            let mut team: Vec<_> = members
                .map(|((avatar, element, dps), [from, to])| {
                    let share = ((now - from) / (to - from)).clamp(0., 1.);
                    let damage = dps * length * f64::from(share);
                    Member {
                        avatar,
                        color: theme::element(element),
                        dps: damage / seconds,
                        damage,
                    }
                })
                .collect();
            team.sort_by(|a, b| b.dps.total_cmp(&a.dps));
            team
        };
        let mut motion = Motion::default();
        // The bars come from where they were a second ago.
        let steps = if time.is_some() { 60 } else { 0 };
        motion.bars.approach(&team(now - 1.), 1.);
        for step in 1..=steps {
            let at = now - 1. + step as f32 / 60.;
            motion.bars.approach(&team(at), 1. - (-14_f32 / 60.).exp());
        }
        // The bars slide, but the numbers have to be readable.
        let team = team(if time.is_some() {
            (now * 4.).floor() / 4.
        } else {
            now
        });
        if steps == 0 {
            motion.bars.approach(&team, 1.);
        }
        let mut turns: Vec<Played> = vec![];
        let mut came = 0.;
        for (at, place, word) in PLAYED.into_iter().filter(|(at, ..)| *at <= now) {
            let (avatar, element, _) = DEMO[place];
            match turns.last_mut().filter(|turn| turn.avatar == avatar) {
                // One more dash of the same chain.
                Some(turn) if word.ends_with("N1D") && !word.starts_with('1') => {
                    turn.words.pop();
                    turn.words.push(word.into());
                }
                Some(turn) => turn.words.push(word.trim_start_matches('1').into()),
                None => {
                    came = at;
                    turns.push(Played {
                        avatar,
                        name: names.avatar(avatar),
                        color: theme::element(element),
                        words: vec![word.into()],
                        index: turns.len(),
                        current: true,
                    });
                }
            }
        }
        let last = turns.len().saturating_sub(1);
        for turn in &mut turns {
            turn.current = turn.index == last;
        }
        if time.is_some() {
            motion.turn = ago(now - came);
            motion.log = Fade::since(now - PLAYED[0].0);
        }
        let buffs = Buffs::example(text, false, Ring::Element).arriving(now, BUFFED);
        let display = Display {
            damage: Some(Damage {
                live: true,
                seconds: since.max(0.) as i64,
                dps: team.iter().map(|m| m.dps).sum(),
                total: team.iter().map(|m| m.damage).sum(),
                enemy: None,
                team,
            }),
            log: (!turns.is_empty()).then(|| Log::fitting(turns)),
            buffs,
            ..Display::default()
        };
        Self {
            motion,
            light,
            ..Self::still(text, display)
        }
    }

    /// The character walks to two of the chests around. `None`: before.
    pub fn exploring(settings: &Settings, shape: Shape, time: Option<f32>) -> Self {
        let settings = Settings {
            language: settings.language,
            images: settings.images,
            overlay_chests: Chests {
                on: true,
                shape,
                ..Chests::default()
            },
            ..Settings::default()
        };
        let (now, light) = time.map_or((0., 1.), |time| turn(time, EXPLORING));
        let around = Nearby::example(&settings);
        let after = |now: f32| around.as_ref()?.walking(now, WALKS, TURN, TAKES);
        let nearby = after(now);
        let span = |now: f32| after(now).map(|nearby| nearby.span(nearby.player));
        let taken = WALKS.iter().map(|[_, end]| end + TAKES);
        let taken = taken.take_while(|at| *at <= now).last();
        let wide =
            span(now).map(
                |target| match taken.and_then(|at| Some((at, span(at - 0.01)?))) {
                    Some((at, from)) => from * (target / from).powf(glide((now - at) / WIDENS)),
                    None => target,
                },
            );
        let display = Display {
            nearby,
            ..Display::default()
        };
        Self {
            span: wide.filter(|_| time.is_some()),
            light,
            ..Self::still(Text::of(settings.language), display)
        }
    }

    /// The pity and the count of Radiance, or one of them, over a wish screen, through a few
    /// wishes. `None`: before.
    pub fn wishing(text: &'static Text, [pity, radiance]: [bool; 2], time: Option<f32>) -> Self {
        let settings = Settings {
            overlay_pity: Some(pity),
            overlay_radiance: Some(radiance),
            ..Settings::default()
        };
        let (now, light) = time.map_or((0., 1.), |time| turn(time, WISHING));
        let counts = |wish: usize| {
            let (at, since, losses) = WISHED[wish];
            let lucky = (wish == LUCKY && now - at < pity::GAMBA).then_some(0);
            Pity::example()
                .since(since, losses, lucky)
                .wanted(&settings)
        };
        let wish = WISHED.iter().rposition(|(at, ..)| *at <= now);
        let wish = wish.unwrap_or_default();
        let mut motion = Motion::default();
        if let Some(before) = wish.checked_sub(1).and_then(counts) {
            let lucky = wish == LUCKY;
            let since = now - WISHED[wish].0;
            motion.gamba = ago(since).filter(|_| lucky && since < pity::GAMBA);
            let wait = if lucky { pity::GAMBA_HIDES } else { 0. };
            motion.rolled = ago(since - wait).map(|at| (before, at));
        }
        let display = Display {
            pity: counts(wish),
            ..Display::default()
        };
        Self {
            motion,
            light,
            ..Self::still(text, display)
        }
    }

    /// How golden the wish screen is, for the 5-star.
    pub fn golden(time: f32) -> f32 {
        let since = time.rem_euclid(WISHING) - WISHED[WISHED.len() - 1].0 + 0.25;
        smooth(since, (0., 0.25)) - smooth(since, (0.35, 1.4))
    }
}

#[cfg(test)]
mod tests {
    use aaru_core::names::Names;

    use super::{DEMO, EXPLORING, FIGHT, Preview, Shape, TAKES, WALKS, WISHING, turn};
    use crate::settings::Settings;
    use crate::text::Text;

    #[test]
    fn examples_end_as_they_begin() {
        for length in [FIGHT, EXPLORING, WISHING] {
            assert_eq!(turn(0., length), (0., 1.));
            assert!(turn(length - 0.001, length).1 < 0.01);
            assert!(turn(length + 0.001, length).1 < 0.02);
            assert_eq!(turn(length * 1.5, length).1, 1.);
        }
    }

    #[test]
    fn the_fight_builds_up() {
        let text = Text::of(aaru_core::lang::Lang::English);
        let names = Names::load(aaru_core::lang::Lang::English).unwrap();
        let at = |time| Preview::fighting(text, &names, time).display;
        let turns = |time| at(Some(time)).log.map_or(0, |log| log.turns.len());
        assert_eq!([0., 1., 2.5, 4., 9.].map(turns), [0, 1, 2, 3, 4]);
        let end = at(None);
        assert_eq!(end.log.unwrap().turns[3].words, ["Q", "N2C", "3N1D"]);
        let dps = end.damage.unwrap().dps;
        let wanted: f64 = DEMO.iter().map(|(.., dps)| dps).sum();
        assert!((dps - wanted).abs() < 1.);
        assert!(at(Some(0.)).buffs.is_none());
    }

    #[test]
    fn the_walk_takes_what_it_reaches() {
        let settings = Settings::default();
        let at = |time| {
            let preview = Preview::exploring(&settings, Shape::Both, time);
            preview.display.nearby.map(|nearby| nearby.nearest())
        };
        assert_eq!(at(None).unwrap().round(), 56.);
        assert!(at(Some(WALKS[0][1])).unwrap() < 4.);
        assert!(at(Some(WALKS[0][1] + TAKES)).unwrap() > 100.);
        // Nothing left around.
        assert!(at(Some(WALKS[1][1] + TAKES)).is_none());
    }
}
