use std::time::{Duration, Instant};

use aaru_core::combat::training::{Progress, Step, Verdict, Wait};
use aaru_core::lang::Lang;
use aaru_core::names::Names;

use super::board::{Board, POINTER, Pointer};
use super::content::{CUT, Display, Log, Member, Moment, Played, Talent, Training, button, color};
use super::drawing::{SMALLEST, Ui};
use super::layout::{Element as Part, Layout, Scene};
use super::motion::{Bars, CROSS};
use super::nearby::{Chests, Nearby, Shape};
use super::preview::{DEMO, Preview};
use super::{Keys, LOG, px, size};
use crate::engine::Model;
use crate::glide::Glide;
use crate::settings::Settings;
use crate::theme;

fn played(index: usize, words: &[&str]) -> Played {
    Played {
        avatar: 1,
        name: "Mavuika".into(),
        color: theme::text(),
        words: words.iter().map(|word| (*word).into()).collect(),
        index,
        current: false,
    }
}

#[test]
fn waits_for_the_pointer_to_stay() {
    let (mut pointer, start) = (Pointer::default(), Instant::now());
    let short = Duration::from_millis(1);
    // Never seen hidden: the system may not tell the truth.
    assert!(!pointer.stays(Some(true), start));
    assert!(!pointer.stays(Some(true), start + POINTER));
    let start = start + POINTER * 2;
    assert!(!pointer.stays(Some(false), start));
    assert!(!pointer.stays(Some(true), start));
    assert!(!pointer.stays(Some(true), start + POINTER - short));
    assert!(pointer.stays(Some(true), start + POINTER));
    // Back at once.
    assert!(!pointer.stays(Some(false), start + POINTER + short));
    assert!(!pointer.stays(Some(true), start + POINTER * 2));
    // The game is no longer in front.
    assert!(!pointer.stays(None, start + POINTER * 4));
}

#[test]
fn by_default_no_element_hides_the_pity() {
    let settings = Settings {
        overlay: true,
        overlay_buff_amounts: true,
        overlay_chests: Chests {
            on: true,
            ..Chests::default()
        },
        ..Settings::default()
    };
    let model = Model::new(&settings).unwrap();
    let preview = Preview::new(&model, &settings, &Names::load(Lang::English).unwrap());
    let layout = preview.arranged(settings.overlay_layout);
    // 16:10, 16:9, 21:9 and 32:9.
    for width in [1728., 1920., 2520., 2580., 3840.] {
        let area = |part| {
            let size = preview.size(part)?;
            let [left, top] = layout.place(part).position(size, [width, 1080.]);
            Some([left, top, left + size[0], top + size[1]])
        };
        let pity = area(Part::Pity).unwrap();
        assert_eq!([width - pity[2], pity[1]], [28., 92.]);
        let others = [Scene::Exploration, Scene::Fight].map(Scene::elements);
        for part in others.concat() {
            let Some(other) = area(part) else { continue };
            let apart = (0..2).any(|i| pity[i] >= other[i + 2] || other[i] >= pity[i + 2]);
            assert!(apart, "{part:?} at {width}");
        }
    }
}

#[test]
fn keeps_the_last_actions_that_fit() {
    let short = |index| played(index, &["E", "Q", "N1"]);
    let shown = |turns| {
        let log = Log::fitting(turns);
        assert!(log.turns.iter().map(Played::width).sum::<f32>() <= LOG[0]);
        log
    };
    assert_eq!(shown((0..4).map(short).collect()).turns.len(), 4);
    let long = ["E", "N5CD"].repeat(6);
    let log = shown(vec![short(0), short(1), played(2, &long)]);
    assert_eq!(log.newest(), Some(2));
    assert_eq!(log.turns.len(), 1);
    // Its last actions are the ones that stay.
    let endless = ["E", "N5CD"].repeat(20);
    let log = shown(vec![played(0, &endless)]);
    let words = &log.turns[0].words;
    assert_eq!(words[0], CUT);
    assert_eq!(words.last().unwrap(), "N5CD");
    assert!(words.len() > 5);
}

#[test]
fn colors_characters_that_are_not_in_the_account() {
    let model = Model::new(&Settings::default()).unwrap();
    for (avatar, element, _) in DEMO {
        assert_eq!(color(&model, avatar), theme::element(element));
    }
    // The Traveler's element is not known without the account.
    assert_eq!(color(&model, 10000005), theme::secondary());
}

#[test]
fn tells_talents_from_attacks() {
    assert_eq!(button("E"), Some(Talent::Skill { held: false }));
    assert_eq!(button("hE"), Some(Talent::Skill { held: true }));
    assert_eq!(button("2hE"), Some(Talent::Skill { held: true }));
    assert_eq!(button("Q"), Some(Talent::Burst));
    assert_eq!(button("3N1D"), None);
}

fn moment(from: i64, until: i64, ongoing: bool, now: i64) -> Moment {
    let progress = Progress {
        wait: Some(Wait { from, until }),
        ongoing,
        ..Progress::default()
    };
    Moment::new(&progress, now)
}

#[test]
fn counts_down_then_tells_the_delay() {
    assert_eq!(Moment::new(&Progress::default(), 0), Moment::Ready);
    assert_eq!(moment(1000, 3000, false, 1500), Moment::Soon(15, 0.25));
    assert_eq!(moment(1000, 3000, false, 3000), Moment::Now);
    // As lenient as the review of the fight.
    assert_eq!(moment(1000, 3000, false, 4000), Moment::Now);
    assert_eq!(moment(1000, 3000, false, 4200), Moment::Late(12));
    // Already playing it.
    assert_eq!(moment(1000, 3000, true, 6000), Moment::Now);
    // Played much too late: the next one was already due.
    assert_eq!(moment(1000, 1000, false, 1000), Moment::Now);
}

#[test]
fn bars_grow_and_change_places() {
    let member = |avatar, dps| Member {
        avatar,
        color: theme::text(),
        dps,
        damage: dps,
    };
    let mut bars = Bars::default();
    assert!(!bars.approach(&[member(1, 100.), member(2, 50.)], 0.5));
    assert_eq!((bars.shown[0].row, bars.shown[0].length), (0., 0.5));
    assert!(bars.approach(&[member(1, 100.), member(2, 50.)], 1.));
    // The second one takes the lead: halfway, both are between the rows.
    let team = [member(2, 200.), member(1, 100.)];
    assert!(!bars.approach(&team, 0.5));
    assert_eq!((bars.shown[0].row, bars.shown[0].length), (0.5, 0.75));
    assert_eq!((bars.shown[1].row, bars.shown[1].length), (0.5, 0.75));
    while !bars.approach(&team, 0.3) {}
    assert_eq!((bars.shown[1].row, bars.shown[1].length), (1., 0.5));
}

#[test]
fn the_radar_follows_the_player_then_fades() {
    let mut settings = Settings::default();
    settings.overlay_chests.on = true;
    let mut nearby = Nearby::example(&settings);
    let mut board = Board::default();
    let show = |board: &mut Board, nearby| {
        let display = Display {
            nearby,
            ..Display::default()
        };
        board.update(Some(display), Keys::default(), &settings, true)
    };
    assert!(show(&mut board, nearby.clone()));
    // In place at once.
    assert!(!show(&mut board, nearby.clone()));
    let [north, up, west] = nearby.as_ref().unwrap().player.at;
    assert_eq!(board.walk.unwrap().at(), [north, up, west]);
    nearby.as_mut().unwrap().player.at = [north + 4., up, west];
    assert!(show(&mut board, nearby));
    assert!(board.walking() && board.walk.unwrap().at()[0] < north + 1.);
    // Next to the nearest one, a chest: the radar goes there little by little.
    let mut close = Nearby::example(&settings).unwrap();
    close.player.at = [north + 42., up, west - 37.5];
    assert!(show(&mut board, Some(close.clone())));
    board.walk = Some(Glide::new(None, close.player));
    board.zoom = Some((150., Instant::now()));
    assert!(close.span(close.player) < 19. && board.walking());
    while board.walking() {
        std::thread::sleep(Duration::from_millis(2));
        board.advance();
    }
    assert_eq!(board.zoom.unwrap().0, close.span(close.player));
    assert!(show(&mut board, None));
    assert!(!board.walking() && board.advance());
    // Out of sight, nothing is left of it.
    board.update(None, Keys::default(), &settings, true);
    assert!(!board.advance() && board.walk.is_none());
}

#[test]
fn the_chests_do_without_the_dps_and_the_dps_without_them() {
    let parts = |overlay: bool, chests: bool, obs: bool| {
        let mut settings = Settings {
            overlay,
            ..Settings::default()
        };
        settings.overlay_chests.on = chests;
        settings.streaming.on = obs;
        let model = Model::new(&settings).unwrap();
        let names = Names::load(settings.language).unwrap();
        let display = Preview::new(&model, &settings, &names).display;
        let fight = [display.damage.is_some(), display.log.is_some()];
        assert_eq!(settings.over_game(), overlay || chests);
        (fight, display.nearby.is_some())
    };
    assert_eq!(parts(true, false, false), ([true; 2], false));
    assert_eq!(parts(false, true, false), ([false; 2], true));
    assert_eq!(parts(false, true, true), ([true; 2], true));
}

#[test]
fn a_scene_of_the_settings_has_its_own_elements() {
    let names = Names::load(Lang::English).unwrap();
    let settings = Settings::default().with_all_elements();
    let model = Model::new(&settings).unwrap();
    let scene = |scene, settings: &Settings| {
        let preview = Preview::of_scene(scene, &model, settings, &names);
        let parts = [
            Part::Damage,
            Part::Log,
            Part::Buffs,
            Part::Radar,
            Part::Pity,
        ];
        parts.map(|part| preview.size(part).is_some())
    };
    let exploration = scene(Scene::Exploration, &settings);
    assert_eq!(exploration, [false, false, false, true, false]);
    let fight = scene(Scene::Fight, &settings);
    assert_eq!(fight, [true, true, true, true, false]);
    let wishes = scene(Scene::Wishes, &settings);
    assert_eq!(wishes, [false, false, false, false, true]);
    let mut settings = settings;
    settings.overlay_chests.in_fights = false;
    assert!(!scene(Scene::Fight, &settings)[3] && scene(Scene::Exploration, &settings)[3]);
}

#[test]
fn the_chests_change_place_during_a_fight() {
    let mut layout = Layout::default();
    layout.place_mut(Part::FightRadar).x.gap = 500;
    let place = |in_fight| {
        let display = Display {
            in_fight,
            ..Display::default()
        };
        display.arranged(layout).radar.x.gap
    };
    assert_eq!([place(false), place(true)], [60, 500]);
}

#[test]
fn the_chests_slide_to_their_place_in_fights() {
    let mut settings = Settings::default();
    settings.overlay_chests.on = true;
    let chests = Nearby::example(&settings);
    let show = |board: &mut Board, settings: &Settings, nearby: bool, in_fight, animated| {
        let display = Display {
            nearby: chests.clone().filter(|_| nearby),
            in_fight,
            ..Display::default()
        };
        board.update(Some(display), Keys::default(), settings, animated);
        board.motion.crossed(board.display.in_fight)
    };
    // The same place: nothing to draw again.
    let mut board = Board::default();
    show(&mut board, &settings, true, false, true);
    show(&mut board, &settings, true, true, true);
    assert!(board.motion.crossing.is_none());
    settings.overlay_layout.place_mut(Part::FightRadar).x.gap = 500;
    // In place at once when they appear, wherever that is.
    let mut board = Board::default();
    assert_eq!(show(&mut board, &settings, true, true, true), 1.);
    assert!(show(&mut board, &settings, true, false, true) > 0.9);
    // A new fight halfway: back from where they are.
    let half = Duration::from_secs_f32(CROSS / 4.);
    board.motion.crossing.as_mut().unwrap().at -= half;
    let before = board.motion.crossed(false);
    assert!(before > 0.05 && before < 0.95);
    assert!((show(&mut board, &settings, true, true, true) - before).abs() < 0.05);
    board.motion.crossing.as_mut().unwrap().at -= half * 4;
    assert_eq!(board.motion.crossed(true), 1.);
    board.advance();
    assert!(board.motion.crossing.is_none());
    // The last one is taken during the fight: it fades there.
    assert_eq!(show(&mut board, &settings, false, false, true), 1.);
    assert!(board.motion.crossing.is_none());
    // Without animations.
    show(&mut board, &settings, true, true, false);
    assert_eq!(show(&mut board, &settings, true, false, false), 0.);
}

#[test]
fn the_buffs_follow_the_dps_until_their_switch_is_used() {
    let shown = |overlay, overlay_buffs| {
        let settings = Settings {
            overlay,
            overlay_buffs,
            ..Settings::default()
        };
        let model = Model::new(&settings).unwrap();
        let names = Names::load(settings.language).unwrap();
        let display = Preview::new(&model, &settings, &names).display;
        assert_eq!(display.damage.is_some(), overlay);
        assert_eq!(settings.over_game(), overlay || display.buffs.is_some());
        display.buffs.is_some()
    };
    assert!(shown(true, None) && !shown(false, None));
    assert!(shown(false, Some(true)) && !shown(true, Some(false)));
}

/// Fails if the drawing uses a style that `node` does not write in HTML.
#[test]
fn the_whole_drawing_exists_in_html() {
    let mut settings = Settings {
        language: Lang::French,
        overlay: true,
        ..Settings::default()
    };
    settings.overlay_chests.on = true;
    settings.overlay_chests.shape = Shape::Both;
    settings.overlay_chests.range = 100;
    let model = Model::new(&settings).unwrap();
    let names = Names::load(settings.language).unwrap();
    let mut display = Preview::new(&model, &settings, &names).display;
    let turn = &mut display.log.as_mut().unwrap().turns[0];
    turn.name = "<b>&".into();
    turn.words[0] = "hE".into();
    let step = |word: &str| Step {
        avatar: 10000106,
        word: word.into(),
        at: 0,
    };
    display.training = Some(Training {
        past: vec![(step("N3C"), Verdict::Good)],
        now: step("hE"),
        moment: Moment::Soon(8, 0.6),
        switch: Some(1),
        next: vec![step("Q"), step("N1")],
    });
    let mut board = Board::default();
    board.update(Some(display), Keys::default(), &settings, true);
    let html = |width, height| board.draw(size(px(width), px(height))).html(px(16.));
    let full = html(1920., 1080.);
    for text in [
        "96\u{202f}400",
        "&lt;b&gt;&amp;",
        "hE",
        "N3C",
        "Coffre délicat",
        "12 m plus haut",
        "38 m",
    ] {
        assert!(full.contains(&format!(">{text}</div>")), "{text}");
    }
    assert_eq!(full.matches("<div").count(), full.matches("</div>").count());
    // The arrow, and the challenge's icon with the color of its marks.
    assert!(full.contains("<polygon fill=\"rgba(76,194,255,1)\""));
    assert!(full.contains("<svg style=\"display:block;width:"));
    assert_eq!(full.matches("<svg").count(), full.matches("</svg>").count());
    // Twice as large, down to the text.
    assert!(full.contains("font-size:13px;line-height:21px;"));
    assert!(html(3840., 2160.).contains("font-size:26px;line-height:42px;"));
}

#[test]
fn follows_the_size_of_the_window() {
    let scale = |w, h| Ui::new(size(px(w), px(h))).scale;
    assert_eq!(scale(1920., 1200.), 1.);
    assert_eq!(scale(3440., 1440.), 1440. / 1080.);
    assert_eq!(scale(800., 600.), SMALLEST);
}
