//! The names on the map: the nations from afar, then their regions, then the places.

use std::cell::Cell;

use aaru_core::map::regions::{Name, Rank};

use super::letters::{Line, shape};
use super::*;

/// Zooms from which the regions take the place of the nations, then the places theirs.
const REGIONS: f32 = 0.064;
const PLACES: f32 = 0.285;
/// A small world is already past it from afar: its region shows at first there too.
const FROM_AFAR: f32 = 1.3;
const GAP: f32 = 2.;
/// How long a name takes to come or to go, in seconds. Never tied to the zoom, which can stop
/// anywhere: a name would stay half there.
const TURN: f32 = 0.15;
const LONGEST: usize = 24;
/// Under a name, how much of it is explored: size of the letters, height of the line.
const FIGURE: (f32, f32) = (12.5, 17.);
/// About the width of one of its letters.
const FIGURE_LETTER: f32 = 6.5;
/// Kept free under a name for "109.0 / 112.4%", at least.
const FIGURE_ALONE: f32 = 96.;

pub(super) enum Names {
    Asked,
    /// Until the page is left: asked again next time.
    Failed,
    Found(Vec<Name>),
    Laid(Rc<[Label]>),
}

/// Under a name.
struct Figure {
    /// Empty while there is only room for the figure.
    before: &'static str,
    figure: SharedString,
    width: f32,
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
    fn new(name: &Name, window: &mut Window) -> Self {
        let lines = cut(&name.text);
        let widths = lines.iter().map(|line| {
            let line = [(line.clone(), white())];
            let line = shape(&line, style(name.rank).0, window);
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

    /// The zoom from which they no longer touch, each with a line of this width under it if it
    /// has one.
    fn apart(&self, other: &Self, figure: f32) -> f32 {
        let upper = if self.at[1] < other.at[1] {
            self
        } else {
            other
        };
        let below = if upper.explored.is_empty() {
            0.
        } else {
            FIGURE.1
        };
        let sides = [
            self.half_with(figure) + other.half_with(figure),
            self.half[1] + other.half[1] + below,
        ];
        let zoom = |axis: usize| {
            let away = (self.at[axis] - other.at[axis]).abs();
            (sides[axis] + GAP) / away.max(0.01)
        };
        zoom(0).min(zoom(1))
    }

    /// Whether the whole line fits, not the figure alone.
    fn has_room(&self, line: f32, labels: &[Self], zoom: f32) -> bool {
        let others = labels.iter().filter(|other| !std::ptr::eq(*other, self));
        let mut others = others.filter(|other| other.meets(self) && zoom >= other.room);
        others.all(|other| zoom >= self.apart(other, line))
    }

    /// Half its width, with what is under it.
    fn half_with(&self, figure: f32) -> f32 {
        if self.explored.is_empty() {
            self.half[0]
        } else {
            self.half[0].max(figure / 2.)
        }
    }

    /// `places`: the zoom from which they show.
    fn shows(&self, zoom: f32, nations: bool, places: f32) -> bool {
        let (regions, places) = (!nations || zoom >= REGIONS, zoom >= places);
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
        label.room = others
            .map(|other| other.apart(label, FIGURE_ALONE))
            .fold(0., f32::max);
    }
}

fn lay(names: &mut [Name], window: &mut Window) -> Rc<[Label]> {
    names.sort_by(|a, b| a.rank.cmp(&b.rank).then(b.area.total_cmp(&a.area)));
    let mut labels: Vec<Label> = names.iter().map(|n| Label::new(n, window)).collect();
    give_room(&mut labels);
    labels.into()
}

impl MapView {
    /// Those of the map shown, once they are known.
    pub(super) fn names(&mut self, window: &mut Window) -> Option<Rc<[Label]>> {
        let names = self.names.get_mut(&self.map.scene)?;
        if let Names::Found(found) = names {
            *names = Names::Laid(lay(found, window));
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
        let places = PLACES.max(farthest(self.map_view.map) * FROM_AFAR);
        let (now, animated) = (Instant::now(), self.animated());
        let before = self.text().exploration.progress;
        let shown = names.iter().map(|label| {
            let shows = label.shows(zoom, nations, places);
            let on = label.turn.follow(shows, now, animated);
            let explored = self.explored_there(model, &label.explored);
            let figure = explored.map(|explored| {
                let figure = explored.figure;
                let width = |text: &str| text.chars().count() as f32 * FIGURE_LETTER;
                let line = width(before) + width(&figure);
                let whole = label.has_room(line, names, zoom);
                Figure {
                    before: if whole { before } else { "" },
                    width: if whole { line } else { width(&figure) },
                    figure,
                }
            });
            Shown { on, figure }
        });
        let shown: Vec<Shown> = shown.collect();
        if shown.iter().any(|s| s.on > 0. && s.on < 1.) {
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
            .child(div().flex_1().min_w_0().truncate().child(name.to_owned()))
            .child(
                div()
                    .flex_shrink_0()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(explored.color())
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
            .child(h_flex().child(bar(explored.filled, explored.color())));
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
                Err(e) => {
                    eprintln!("no names for the map: {e:#}");
                    this.map_view.names.insert(map.scene, Names::Failed);
                }
            });
        })
        .detach();
    }
}

impl Scene {
    pub(super) fn paint_names(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            for (label, shown, place) in self.names_in(bounds) {
                label.paint(place, shown, window, cx);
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
    /// With its figure.
    fn place(&self, shown: &Shown, middle: Point<Pixels>) -> Bounds<Pixels> {
        let [mut x, y] = self.half;
        let mut below = 0.;
        if let Some(figure) = &shown.figure {
            x = self.half_with(figure.width);
            below = FIGURE.1;
        }
        Bounds::from_corners(
            middle - point(px(x), px(y)),
            middle + point(px(x), px(y + below)),
        )
    }

    fn paint(&self, place: Bounds<Pixels>, shown: &Shown, window: &mut Window, cx: &mut App) {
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
            line.paint(top, window, cx);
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
                on: shown.on,
            };
            line.paint(top, window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{Label, PLACES, Rank, TURN, Turn, cut, give_room};

    fn label(rank: Rank, x: f32) -> Label {
        Label {
            lines: Vec::new(),
            rank,
            at: [x, 0.],
            half: [48., 10.],
            explored: Vec::new(),
            room: 0.,
            turn: Turn::default(),
        }
    }

    #[test]
    fn a_figure_keeps_its_room() {
        let mut labels = [label(Rank::Region, 0.), label(Rank::Region, 0.)];
        labels[1].at[1] = 100.;
        give_room(&mut labels);
        assert_eq!(labels[1].room, 0.22);
        labels[0].explored.push(1);
        give_room(&mut labels);
        // The second name waits for the figure too.
        assert_eq!(labels[1].room, 0.39);
    }

    #[test]
    fn a_line_is_whole_once_it_fits() {
        let mut labels = [label(Rank::Region, 0.), label(Rank::Region, 1000.)];
        labels[0].explored.push(1);
        give_room(&mut labels);
        let whole = |zoom| labels[0].has_room(250., &labels, zoom);
        assert!(!whole(0.15) && whole(0.18));
        // The second name is not there yet.
        assert!(whole(0.05));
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
        assert!(!labels[1].shows(0.09, true, PLACES) && labels[1].shows(0.1, true, PLACES));
        assert!(!labels[3].shows(0.45, true, PLACES));
    }

    #[test]
    fn each_height_has_its_names() {
        let shown = |zoom| {
            [Rank::Nation, Rank::Region, Rank::Whole, Rank::Place]
                .map(|rank| label(rank, 0.).shows(zoom, true, PLACES))
        };
        assert_eq!(shown(0.03), [true, false, false, false]);
        assert_eq!(shown(0.15), [false, true, true, false]);
        assert_eq!(shown(1.), [false, false, true, true]);
        assert!(label(Rank::Region, 0.).shows(0.03, false, PLACES));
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
