use aaru_core::lang::Lang;
use aaru_core::map::guide::{Guide, Source};
use aaru_core::map::routes::Step;
use aaru_core::map::{MAPS, Place};

use super::{
    Board, Display, Goal, Keys, Lead, Model, OVER_MS, Player, Settings, dots, piles, px, size, span,
};
use crate::overlay::nearby::{Nearby, Shape};

#[test]
fn the_disc_zooms_little_by_little() {
    assert_eq!([5., 60., 200., 900.].map(span), [18., 100., 250., 400.]);
    for far in 1..320 {
        let (near, next) = (span(far as f32), span(far as f32 + 1.));
        assert!(
            near <= next && next - near < 6.5 && near > far as f32,
            "{far}"
        );
    }
}

fn settings() -> Settings {
    let mut settings = Settings {
        language: Lang::French,
        ..Settings::default()
    };
    settings.overlay_chests.on = true;
    settings
}

/// On a route of three stops, 40 m apart, the first one at the player's feet.
fn on_a_route() -> Model {
    let map = &MAPS[0];
    let stops = [0., 40., 80.].map(|north: f32| Place {
        id: north as u64,
        at: map.place([1000. + north, 0., 1000.]),
        floor: 0,
    });
    let step = Step {
        start: None,
        locked: None,
        stops: stops.to_vec(),
        length: 80.,
    };
    let name = "Qingxin".to_owned();
    let steps = vec![step];
    let guide = Guide::new(
        map,
        Default::default(),
        Source::Label(32),
        Some(100_031),
        name,
        None,
        steps,
    );
    let mut model = Model::new(&settings()).unwrap();
    model.guide = Some(guide);
    model
}

fn walk_to(model: &mut Model, north: f32) {
    let player = Player {
        scene: 3,
        at: [1000. + north, 200., 1000.],
        facing: 90.,
    };
    model.world.player = Some(player);
    model.guide.as_mut().unwrap().follow(Some(player));
}

fn html(lead: Lead) -> String {
    let mut board = Board::default();
    let display = Display::default().with(None, Some(lead));
    board.update(Some(display), Keys::default(), &settings(), true);
    board.draw(size(px(1920.), px(1080.))).html(px(16.))
}

#[test]
fn says_where_to_go_then_what_comes_next() {
    let mut model = on_a_route();
    let lead = |model: &Model| Lead::new(model, &settings(), 0);
    let drawn = html(lead(&model).unwrap());
    for text in ["Va à cet endroit", "3 à prendre", "Étape 1 sur 1", "0 / 3"] {
        assert!(drawn.contains(&format!(">{text}</div>")), "{text}");
    }
    // In a scene that the model does not know: as in a domain.
    walk_to(&mut model, -30.);
    assert!(lead(&model).is_none());
    model.world = in_teyvat();
    walk_to(&mut model, -30.);
    let drawn = html(lead(&model).unwrap());
    for text in ["Prochain arrêt", "encore 2 dans cette étape", "30 m"] {
        assert!(drawn.contains(&format!(">{text}</div>")), "{text}");
    }
    assert_eq!(
        drawn.matches("<div").count(),
        drawn.matches("</div>").count()
    );
}

#[test]
fn names_what_comes_next_on_a_player_s_route() {
    use aaru_core::map::guide::{Need, Target};
    let mut model = on_a_route();
    model.world = in_teyvat();
    let target = |need, name: &str, note: Option<&str>| Target {
        need,
        name: name.to_owned(),
        image: Some("materials/100031".into()),
        note: note.map(str::to_owned),
    };
    let targets = [
        (0, target(Need::Gather(100_031, 3), "Qingxin", None)),
        (40, target(Need::Reach, "Custom", Some("Climb here"))),
        (80, target(Need::Pass(2), "Slime", None)),
    ];
    model.guide.as_mut().unwrap().targets = std::sync::Arc::new(targets.into());
    walk_to(&mut model, -30.);
    let lead = |model: &Model| html(Lead::new(model, &settings(), 0).unwrap());
    let drawn = lead(&model);
    assert!(drawn.contains(">Qingxin × 3</div>") && drawn.contains(">0 / 5</div>"));
    walk_to(&mut model, 0.);
    walk_to(&mut model, 28.);
    assert!(lead(&model).contains(">Climb here</div>"));
    walk_to(&mut model, 38.);
    assert!(lead(&model).contains(">Slime × 2</div>"));
}

#[test]
fn what_was_already_gathered_stays_in_gray() {
    let mut model = on_a_route();
    model.world = in_teyvat();
    let guide = model.guide.as_mut().unwrap();
    guide.leave_out([0].into());
    walk_to(&mut model, -20.);
    let lead = |model: &Model, now| Lead::new(model, &settings(), now).unwrap();
    let shown = lead(&model, 0);
    assert!(matches!(&shown.goal, Goal::Walk { next, done, empty, .. }
        if (next.len(), done.len(), empty.len()) == (2, 0, 1)));
    assert!(html(shown).contains(">1 / 3</div>"));
    let guide = model.guide.as_mut().unwrap();
    guide.look_around(1000, &[], |_| true);
    assert!(guide.look_around(7000, &[], |_| true));
    assert!(html(lead(&model, 7500)).contains(">1 déjà cueilli</div>"));
    assert!(html(lead(&model, 13_000)).contains(">Étape 1 sur 1</div>"));
}

fn in_teyvat() -> aaru_core::map::world::World {
    let mut world = aaru_core::map::world::World::default();
    let received = aaru_core::capture::decoder::Direction::Received;
    world.command(0, received, 9390, &[8 << 3, 3, 2 << 3, 1, 13 << 3, 1]);
    world
}

#[test]
fn the_circle_shows_the_route_and_not_the_chests() {
    let mut model = on_a_route();
    model.world = in_teyvat();
    walk_to(&mut model, -30.);
    let mut settings = settings();
    assert!(Nearby::of_route(&model, &settings).is_none());
    settings.overlay_chests.shape = Shape::Both;
    settings.overlay_chests.range = 100;
    // The third one, at 110 m, is out of the range.
    let circle = Nearby::of_route(&model, &settings);
    let mut board = Board::default();
    let lead = Lead::new(&model, &settings, 0);
    let display = Display::default().with(circle, lead);
    board.update(Some(display), Keys::default(), &settings, true);
    let drawn = board.draw(size(px(1920.), px(1080.))).html(px(16.));
    // On the panel, then on the circle.
    assert_eq!(drawn.matches(">30 m</div>").count(), 2);
    assert_eq!(drawn.matches(">70 m</div>").count(), 1);
    assert_eq!(drawn.matches(">110 m</div>").count(), 0);
}

#[test]
fn nothing_of_a_route_shows_once_turned_off() {
    let mut model = on_a_route();
    model.world = in_teyvat();
    walk_to(&mut model, -30.);
    let mut settings = settings();
    settings.overlay_chests.shape = Shape::Both;
    let shown = |settings: &Settings| {
        let lead = Lead::new(&model, settings, 0).is_some();
        [lead, Nearby::of_route(&model, settings).is_some()]
    };
    assert_eq!(shown(&settings), [true; 2]);
    // The switch of the DPS changes nothing to it.
    settings.overlay_chests.on = false;
    settings.overlay = true;
    assert_eq!(shown(&settings), [false; 2]);
    settings.overlay_chests.on = true;
    settings.overlay = false;
    assert_eq!(shown(&settings), [true; 2]);
}

#[test]
fn the_end_stays_a_little() {
    let mut model = on_a_route();
    let guide = model.guide.as_mut().unwrap();
    guide.steps[0].stops.clear();
    guide.over = Some(1000);
    let lead = |now| Lead::new(&model, &settings(), now);
    let end = lead(1000 + OVER_MS).unwrap();
    assert_eq!(end.goal, Goal::Over);
    assert!(html(end).contains(">Route terminée</div>"));
    assert!(lead(1001 + OVER_MS).is_none());
}

#[test]
fn close_stops_are_one_and_dots_stay_between_them() {
    let stops = piles([([0., 0.], 'a'), ([5., 5.], 'b'), ([80., 0.], 'c')].into_iter());
    assert_eq!(stops, [([0., 0.], 'a', 2), ([80., 0.], 'c', 1)]);
    assert!(dots([0., 0.], [80., 0.]).all(|at| at[0] > 13. && at[0] < 67.));
    assert_eq!(dots([0., 0.], [20., 0.]).count(), 0);
}
