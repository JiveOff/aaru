//! The names on the map: the nations from afar, then their regions, then the places.

use aaru_core::map::regions::{Name, Rank};

use super::*;

/// Zooms between which the regions take the place of the nations, then the places theirs.
const REGIONS: [f32; 2] = [0.06, 0.067];
const PLACES: [f32; 2] = [0.27, 0.3];
/// Between two names, in pixels.
const GAP: f32 = 4.;
/// How much closer to come for a name that has room to be there in full.
const COMES: f32 = 1.06;
/// Longer names go on another line, in characters.
const LONGEST: usize = 20;

pub(super) enum Names {
    Asked,
    Found(Vec<Name>),
    Laid(Rc<[Label]>),
}

pub(super) struct Label {
    lines: Vec<SharedString>,
    rank: Rank,
    at: [f32; 2],
    /// Half its width and half its height, in pixels of the screen.
    half: [f32; 2],
    /// The zoom from which no name before it is in its way.
    room: f32,
}

/// Size of the letters, height of a line, weight.
fn style(rank: Rank) -> (f32, f32, FontWeight) {
    match rank {
        Rank::Nation => (22., 26., FontWeight::SEMIBOLD),
        Rank::Region | Rank::Whole => (15., 18., FontWeight::SEMIBOLD),
        Rank::Place => (13., 16., FontWeight::SEMIBOLD),
    }
}

/// From 0 to 1 between these zooms.
fn ramp(zoom: f32, [from, to]: [f32; 2]) -> f32 {
    ((zoom / from).ln() / (to / from).ln()).clamp(0., 1.)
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
            let line = shape(line, name.rank, white(), window);
            line.width.as_f32()
        });
        let width = widths.fold(0., f32::max);
        let height = lines.len() as f32 * style(name.rank).1;
        Self {
            lines,
            rank: name.rank,
            at: name.at,
            half: [width / 2., height / 2.],
            room: 0.,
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
        let zoom = |axis: usize| {
            let away = (self.at[axis] - other.at[axis]).abs();
            (self.half[axis] + other.half[axis] + GAP) / away.max(0.01)
        };
        zoom(0).min(zoom(1))
    }

    fn strength(&self, zoom: f32, nations: bool) -> f32 {
        let (regions, places) = (ramp(zoom, REGIONS), ramp(zoom, PLACES));
        let regions = if nations { regions } else { 1. };
        let rank = match self.rank {
            Rank::Nation => 1. - regions,
            Rank::Region => regions.min(1. - places),
            Rank::Whole => regions,
            Rank::Place => places,
        };
        let room = if self.room > 0. {
            ramp(zoom, [self.room, self.room * COMES])
        } else {
            1.
        };
        rank.min(room)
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

fn lay(names: &mut [Name], window: &mut Window) -> Rc<[Label]> {
    names.sort_by(|a, b| a.rank.cmp(&b.rank).then(b.area.total_cmp(&a.area)));
    let mut labels: Vec<Label> = names.iter().map(|n| Label::new(n, window)).collect();
    give_room(&mut labels);
    labels.into()
}

fn shape(line: &SharedString, rank: Rank, color: Hsla, window: &mut Window) -> ShapedLine {
    let (size, _, weight) = style(rank);
    let mut font = window.text_style().font();
    font.weight = weight;
    let run = TextRun {
        len: line.len(),
        font,
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let system = window.text_system();
    system.shape_line(line.clone(), px(size), &[run], None)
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
    /// Asked once for each world, like its points.
    pub(super) fn ask_names(&mut self, cx: &mut Context<Self>) {
        let map = self.map_view.map;
        let lang = self.settings.language;
        let view = &mut self.map_view;
        if !self.settings.images || !view.filters.names || view.names.contains_key(&map.scene) {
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
        let Some(names) = &self.names else {
            return;
        };
        let nations = names.iter().any(|label| label.rank == Rank::Nation);
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            for label in names.iter() {
                let strength = label.strength(self.camera.zoom, nations);
                let middle = self.camera.place(label.at, bounds, self.scale);
                let [x, y] = label.half.map(px);
                let place = Bounds::from_corners(middle - point(x, y), middle + point(x, y));
                if strength > 0. && place.intersects(&bounds) {
                    label.paint(place, strength, window, cx);
                }
            }
        });
    }
}

impl Label {
    fn paint(&self, place: Bounds<Pixels>, strength: f32, window: &mut Window, cx: &mut App) {
        let height = px(style(self.rank).1);
        for (i, line) in self.lines.iter().enumerate() {
            let shade = shape(line, self.rank, black().opacity(0.5 * strength), window);
            let text = shape(line, self.rank, white().opacity(strength), window);
            let start = point(
                place.center().x - text.width / 2.,
                place.origin.y + height * i as f32,
            );
            let around = [(-1., -1.), (1., -1.), (-1., 1.), (1., 1.), (0., 1.5)];
            let around = around.map(|(x, y)| (point(px(x), px(y)), &shade));
            for (by, line) in around.into_iter().chain([(Point::default(), &text)]) {
                let _ = line.paint(start + by, height, TextAlign::Left, None, window, cx);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Label, Rank, cut, give_room};

    fn label(rank: Rank, x: f32) -> Label {
        Label {
            lines: Vec::new(),
            rank,
            at: [x, 0.],
            half: [48., 10.],
            room: 0.,
        }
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
        assert_eq!(labels.each_ref().map(|l| l.room), [0., 0.1, 0., 0.5]);
        assert_eq!(labels[1].strength(0.1, true), 0.);
        assert_eq!(labels[1].strength(0.11, true), 1.);
        assert_eq!(labels[3].strength(0.45, true), 0.);
    }

    #[test]
    fn each_height_has_its_names() {
        let shown = |zoom| {
            [Rank::Nation, Rank::Region, Rank::Whole, Rank::Place]
                .map(|rank| label(rank, 0.).strength(zoom, true))
        };
        assert_eq!(shown(0.03), [1., 0., 0., 0.]);
        assert_eq!(shown(0.15), [0., 1., 1., 0.]);
        assert_eq!(shown(1.), [0., 0., 1., 1.]);
        assert_eq!(label(Rank::Region, 0.).strength(0.03, false), 1.);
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
