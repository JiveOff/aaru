//! The names on the map: the nations from afar, then their regions, then the places.

use std::cell::Cell;

use aaru_core::map::regions::{Name, Rank};

use super::letters::{Line, shape};
use super::*;

/// Zooms from which the regions take the place of the nations, then the places theirs.
const REGIONS: f32 = 0.064;
const PLACES: f32 = 0.285;
const GAP: f32 = 2.;
/// How long a name takes to come or to go, in seconds. Never tied to the zoom, which can stop
/// anywhere: a name would stay half there.
const TURN: f32 = 0.15;
const LONGEST: usize = 24;
/// Under a name, how much of it is explored: size of the letters, height of the line.
const FIGURE: (f32, f32) = (12.5, 17.);
/// About the width of one of its letters.
const FIGURE_LETTER: f32 = 6.8;

pub(super) enum Names {
    Asked,
    Found(Vec<Name>),
    Laid(Rc<[Label]>),
}

/// Under a name.
struct Figure {
    before: &'static str,
    figure: SharedString,
    width: f32,
    on: f32,
}

/// How much of a name shows, from 0 to 1.
pub(super) struct Shown {
    on: f32,
    figure: Option<Figure>,
}

/// Something that comes or goes: which of the two, and since when.
#[derive(Default)]
struct Turn(Cell<Option<(bool, Instant)>>);

impl Turn {
    /// From 0 to 1. At once the first time.
    fn follow(&self, on: bool, now: Instant, animated: bool) -> f32 {
        let part = |on: bool, since: Instant| {
            let done = (now.duration_since(since).as_secs_f32() / TURN).min(1.);
            if on { done } else { 1. - done }
        };
        let settled = now.checked_sub(Duration::from_secs(1)).unwrap_or(now);
        let since = match self.0.get() {
            Some((was, since)) if was == on => since,
            // It turns back from where it was.
            Some((was, since)) if animated => {
                let there = part(was, since);
                let done = if on { there } else { 1. - there };
                let done = Duration::from_secs_f32(done * TURN);
                now.checked_sub(done).unwrap_or(now)
            }
            _ => settled,
        };
        self.0.set(Some((on, since)));
        part(on, since)
    }
}

pub(super) struct Label {
    lines: Vec<SharedString>,
    rank: Rank,
    at: [f32; 2],
    /// Half its width and half its height, in pixels of the screen.
    half: [f32; 2],
    explored: Vec<u64>,
    /// The zoom from which no name before it is in its way.
    room: f32,
    turn: Turn,
    figure_turn: Turn,
}

/// Size of the letters, height of a line.
fn style(rank: Rank) -> (f32, f32) {
    match rank {
        Rank::Nation => (25., 30.),
        Rank::Region | Rank::Whole => (19., 23.),
        Rank::Place => (15., 18.),
    }
}

/// In as few lines as it takes, as even as they can be.
fn cut(text: &str) -> Vec<SharedString> {
    // French puts a space before a colon, which stays with its word.
    let text = &text.replace(" :", "\u{a0}:");
    let longest = lines(text, LONGEST);
    let mut limits = (1..LONGEST).map(|limit| lines(text, limit));
    let even = limits.find(|even| even.len() == longest.len());
    let cut = even.unwrap_or(longest).into_iter();
    cut.map(SharedString::from).collect()
}

fn lines(text: &str, limit: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split(' ') {
        match lines.last_mut() {
            Some(line) if line.chars().count() + word.chars().count() < limit => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    lines
}

impl Label {
    fn new(name: &Name, letters: &Font, window: &mut Window) -> Self {
        let lines = cut(&name.text);
        let widths = lines.iter().map(|line| {
            let line = [(line.clone(), white())];
            let line = shape(&line, style(name.rank).0, letters, window);
            line.width.as_f32()
        });
        let width = widths.fold(0., f32::max);
        let height = lines.len() as f32 * style(name.rank).1;
        Self {
            lines,
            rank: name.rank,
            at: name.at,
            half: [width / 2., height / 2.],
            explored: name.explored.clone(),
            room: 0.,
            turn: Turn::default(),
            figure_turn: Turn::default(),
        }
    }

    /// Whether both can be on display at the same zoom.
    fn meets(&self, other: &Self) -> bool {
        let with = |rank| match rank {
            Rank::Nation => [true, false, false],
            Rank::Region => [false, true, false],
            Rank::Whole => [false, true, true],
            Rank::Place => [false, false, true],
        };
        let (a, b) = (with(self.rank), with(other.rank));
        a.iter().zip(b).any(|(a, b)| *a && b)
    }

    /// The zoom from which they no longer touch.
    fn apart(&self, other: &Self) -> f32 {
        self.clear(other, self.half, [GAP; 2])
    }

    fn clear(&self, other: &Self, half: [f32; 2], gap: [f32; 2]) -> f32 {
        let zoom = |axis: usize| {
            let away = (self.at[axis] - other.at[axis]).abs();
            (half[axis] + other.half[axis] + gap[axis]) / away.max(0.01)
        };
        zoom(0).min(zoom(1))
    }

    /// Whether there is room for the figure under this name: it gives way to all of the other
    /// names on display.
    fn shows_figure(&self, width: f32, labels: &[Self], zoom: f32) -> bool {
        let [_, height] = self.half;
        let others = labels.iter().filter(|other| !std::ptr::eq(*other, self));
        let mut others = others.filter(|other| other.meets(self) && zoom >= other.room);
        others.all(|other| {
            let below = other.at[1] > self.at[1];
            let height = if below { height + FIGURE.1 } else { height };
            zoom >= self.clear(other, [self.width_with(width), height], [GAP, 0.])
        })
    }

    /// Half of it, once the figure is there.
    fn width_with(&self, figure: f32) -> f32 {
        self.half[0].max(figure / 2.)
    }

    fn shows(&self, zoom: f32, nations: bool) -> bool {
        let (regions, places) = (!nations || zoom >= REGIONS, zoom >= PLACES);
        let rank = match self.rank {
            Rank::Nation => !regions,
            Rank::Region => regions && !places,
            Rank::Whole => regions,
            Rank::Place => places,
        };
        rank && zoom >= self.room
    }
}

/// The widest first: the others wait for room around them. This only depends on the zoom, so
/// that no name comes or goes while the map is dragged.
fn give_room(labels: &mut [Label]) {
    for i in 1..labels.len() {
        let (before, rest) = labels.split_at_mut(i);
        let label = &mut rest[0];
        let others = before.iter().filter(|other| other.meets(label));
        label.room = others.map(|other| other.apart(label)).fold(0., f32::max);
    }
}

fn lay(names: &mut [Name], letters: &Font, window: &mut Window) -> Rc<[Label]> {
    names.sort_by(|a, b| a.rank.cmp(&b.rank).then(b.area.total_cmp(&a.area)));
    let mut labels: Vec<Label> = names
        .iter()
        .map(|n| Label::new(n, letters, window))
        .collect();
    give_room(&mut labels);
    labels.into()
}

impl MapView {
    /// Those of the map shown, once they are known.
    pub(super) fn names(&mut self, window: &mut Window) -> Option<Rc<[Label]>> {
        // Laid out once: with the letters that they keep.
        if !self.letters.ready() {
            return None;
        }
        let letters = self.letters.font();
        let names = self.names.get_mut(&self.map.scene)?;
        if let Names::Found(found) = names {
            *names = Names::Laid(lay(found, &letters, window));
        }
        match names {
            Names::Laid(labels) => Some(labels.clone()),
            _ => None,
        }
    }
}

impl Stats {
    /// What shows of each of these names, in the same order.
    pub(super) fn shown_names(
        &self,
        names: Option<&Rc<[Label]>>,
        zoom: f32,
        model: &Model,
        window: &Window,
    ) -> Vec<Shown> {
        let names = names.map_or(&[][..], |names| names);
        let nations = names.iter().any(|label| label.rank == Rank::Nation);
        let (now, animated) = (Instant::now(), self.animated());
        let before = self.text().exploration.progress;
        let shown = names.iter().map(|label| {
            let shows = label.shows(zoom, nations);
            let on = label.turn.follow(shows, now, animated);
            let explored = self.explored_there(model, &label.explored);
            let figure = explored.map(|explored| {
                let letters = before.chars().count() + explored.figure.chars().count();
                let width = letters as f32 * FIGURE_LETTER;
                let shows = label.shows_figure(width, names, zoom);
                let on = label.figure_turn.follow(shows, now, animated);
                Figure {
                    before,
                    figure: explored.figure,
                    width,
                    on,
                }
            });
            Shown { on, figure }
        });
        let shown: Vec<Shown> = shown.collect();
        let turns = |on: f32| on > 0. && on < 1.;
        let mut all = shown.iter();
        if all.any(|s| turns(s.on) || s.figure.as_ref().is_some_and(|f| turns(f.on))) {
            window.request_animation_frame();
        }
        shown
    }

    /// Where the player is, otherwise all of the map shown.
    pub(super) fn explored_here(&self, model: &Model) -> Option<AnyElement> {
        let view = &self.map_view;
        let area = model.place.as_ref().and_then(|place| place.area);
        let area = area.filter(|_| view.on_map().is_some());
        let zone = area.and_then(|area| Some((area, self.zones.zone(area)?)));
        let (name, explored) = match zone {
            Some((area, zone)) => (zone.name.as_str(), self.explored_there(model, &[area])?),
            None => {
                let Some(Names::Laid(names)) = view.names.get(&view.map.scene) else {
                    return None;
                };
                let areas = names
                    .iter()
                    .flat_map(|label| label.explored.iter().copied());
                let areas: Vec<u64> = areas.collect();
                let name = self.text().map.world(view.map);
                (name, self.explored_there(model, &areas)?)
            }
        };
        let heading = h_flex()
            .gap(px(6.))
            .font(view.letters.font())
            .text_size(px(15.))
            .child(div().flex_1().min_w_0().truncate().child(name.to_owned()))
            .child(
                div()
                    .flex_shrink_0()
                    .text_color(theme::accent())
                    .child(explored.figure.clone()),
            )
            .when(explored.with_max, |this| {
                this.child(self.not_official("map-max"))
            });
        let element = v_flex()
            .w(px(280.))
            .px_3()
            .py(px(10.))
            .gap_2()
            .child(heading)
            .child(h_flex().child(bar(explored.filled, theme::accent())));
        Some(element.into_any_element())
    }

    /// Asked once for each world, like its points.
    pub(super) fn ask_names(&mut self, cx: &mut Context<Self>) {
        let map = self.map_view.map;
        let lang = self.settings.language;
        let view = &mut self.map_view;
        if !self.settings.images || view.names.contains_key(&map.scene) {
            return;
        }
        view.names.insert(map.scene, Names::Asked);
        cx.spawn(async move |this, cx| {
            let asked = cx.background_executor();
            let found = asked.spawn(async move { map.ask_names(lang) }).await;
            let _ = this.update(cx, |this, cx| match found {
                Ok(names) if this.settings.language == lang => {
                    let view = &mut this.map_view;
                    view.names.insert(map.scene, Names::Found(names));
                    cx.notify();
                }
                Ok(_) => {}
                Err(e) => eprintln!("no names for the map: {e:#}"),
            });
        })
        .detach();
    }
}

impl Scene {
    pub(super) fn paint_names(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            for (label, shown, place) in self.names_in(bounds) {
                label.paint(place, shown, &self.letters, window, cx);
            }
        });
    }

    /// Those in sight, and the place that each one takes.
    pub(super) fn names_in(
        &self,
        bounds: Bounds<Pixels>,
    ) -> impl Iterator<Item = (&Label, &Shown, Bounds<Pixels>)> {
        let names = self.names.as_deref().unwrap_or_default();
        let shown = names.iter().zip(&self.shown).filter(|(_, s)| s.on > 0.);
        let placed = shown.map(move |(label, shown)| {
            let middle = self.camera.place(label.at, bounds, self.scale);
            (label, shown, label.place(shown, middle))
        });
        placed.filter(move |(.., place)| place.intersects(&bounds))
    }
}

impl Label {
    /// With its figure, once it is there.
    fn place(&self, shown: &Shown, middle: Point<Pixels>) -> Bounds<Pixels> {
        let [mut x, y] = self.half;
        let mut below = 0.;
        if let Some(figure) = &shown.figure {
            x += (self.width_with(figure.width) - x) * figure.on;
            below = FIGURE.1 * figure.on;
        }
        Bounds::from_corners(
            middle - point(px(x), px(y)),
            middle + point(px(x), px(y + below)),
        )
    }

    fn paint(
        &self,
        place: Bounds<Pixels>,
        shown: &Shown,
        letters: &Font,
        window: &mut Window,
        cx: &mut App,
    ) {
        let (size, height) = style(self.rank);
        let mut top = point(place.center().x, place.origin.y);
        for line in &self.lines {
            let parts = [(line.clone(), theme::text())];
            let line = Line {
                parts: &parts,
                size,
                height,
                on: shown.on,
            };
            line.paint(top, letters, window, cx);
            top.y += px(height);
        }
        if let Some(figure) = &shown.figure {
            let parts = [
                (figure.before.into(), theme::text()),
                (figure.figure.clone(), theme::accent()),
            ];
            let line = Line {
                parts: &parts,
                size: FIGURE.0,
                height: FIGURE.1,
                on: shown.on.min(figure.on),
            };
            line.paint(top, letters, window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{Label, Rank, TURN, Turn, cut, give_room};

    fn label(rank: Rank, x: f32) -> Label {
        Label {
            lines: Vec::new(),
            rank,
            at: [x, 0.],
            half: [48., 10.],
            explored: Vec::new(),
            room: 0.,
            turn: Turn::default(),
            figure_turn: Turn::default(),
        }
    }

    #[test]
    fn a_figure_gives_way_to_the_name_below() {
        let mut labels = [label(Rank::Region, 0.), label(Rank::Region, 0.)];
        labels[1].at[1] = 100.;
        give_room(&mut labels);
        assert_eq!(labels.each_ref().map(|l| l.room), [0., 0.22]);
        let shown = |i: usize, width, zoom| labels[i].shows_figure(width, &labels, zoom);
        // There is room for both names, not for what is under the first one.
        assert_eq!((shown(0, 100., 0.3), shown(1, 100., 0.3)), (false, true));
        assert!(shown(0, 100., 0.4));
        // The second name is not there yet.
        assert!(shown(0, 100., 0.2));
    }

    #[test]
    fn a_name_waits_for_room() {
        let mut labels = [
            label(Rank::Region, 0.),
            label(Rank::Region, 1000.),
            label(Rank::Place, 500.),
            label(Rank::Place, 700.),
        ];
        give_room(&mut labels);
        assert_eq!(labels.each_ref().map(|l| l.room), [0., 0.098, 0., 0.49]);
        assert!(!labels[1].shows(0.09, true) && labels[1].shows(0.1, true));
        assert!(!labels[3].shows(0.45, true));
    }

    #[test]
    fn each_height_has_its_names() {
        let shown = |zoom| {
            [Rank::Nation, Rank::Region, Rank::Whole, Rank::Place]
                .map(|rank| label(rank, 0.).shows(zoom, true))
        };
        assert_eq!(shown(0.03), [true, false, false, false]);
        assert_eq!(shown(0.15), [false, true, true, false]);
        assert_eq!(shown(1.), [false, false, true, true]);
        assert!(label(Rank::Region, 0.).shows(0.03, false));
    }

    #[test]
    fn a_name_comes_in_time_and_turns_back_from_where_it_was() {
        let turn = Turn::default();
        let start = Instant::now();
        let at = |part: f32| start + Duration::from_secs_f32(TURN * part);
        assert_eq!(turn.follow(false, at(0.), true), 0.);
        assert_eq!(turn.follow(true, at(0.), true), 0.);
        assert!((turn.follow(true, at(0.75), true) - 0.75).abs() < 0.01);
        assert!((turn.follow(false, at(0.75), true) - 0.75).abs() < 0.01);
        assert!((turn.follow(false, at(1.), true) - 0.5).abs() < 0.01);
        assert_eq!(turn.follow(true, at(1.), false), 1.);
    }

    #[test]
    fn a_long_name_is_cut_between_words() {
        assert_eq!(
            cut("Fontaine Research Institute of Kinetic Energy Engineering Region"),
            [
                "Fontaine Research",
                "Institute of",
                "Kinetic Energy",
                "Engineering Region"
            ]
        );
        assert_eq!(
            cut("Vallon Chenyu : Mont du sud"),
            ["Vallon Chenyu\u{a0}:", "Mont du sud"]
        );
        assert_eq!(cut("Mondstadt"), ["Mondstadt"]);
    }
}
