//! Short animations when what is on display changes.
//!
//! GPUI places everything on whole pixels: a slow movement looks like a low
//! frame rate, whatever the real one is. So movements here are short and quick,
//! and anything slow only changes in light or opacity.

use std::io::Write as _;

use super::overview::shown_team;
use gpui_kit::base::{ReduceMotionPreference, set_reduce_motion_preference};

use super::*;

/// Length of a movement, in seconds.
const LENGTH: f32 = 0.24;
/// Between two blocks that appear one after the other.
const STAGGER: f32 = 0.035;
/// Blocks further down arrive with this one.
const LAST_STEP: usize = 10;
const DISTANCE: f32 = 14.;
/// Length of a slide in the menu. Short: it follows the mouse.
const SLIDE: f32 = 0.18;
/// A page starts with this opacity.
const FAINTEST: f32 = 0.3;
/// Time that a movement goes through in one frame, at most.
const LONGEST_FRAME: Duration = Duration::from_millis(34);

/// Progress from 0 to 1 of a motion (start, duration), fast then gentle.
pub(crate) fn smooth(time: f32, (start, length): (f32, f32)) -> f32 {
    let t = ((time - start) / length).clamp(0., 1.);
    1. - (1. - t).powi(3)
}

/// The same, from 0 to 1 of the time, for what leaves one place for another: it
/// starts gently too, and slows down for most of the way.
pub(crate) fn glide(time: f32) -> f32 {
    1. - (1. - time.clamp(0., 1.).powf(1.5)).powi(4)
}

/// Something that has just appeared, and for how many seconds. `None`: nothing
/// moves any more.
#[derive(Clone, Copy)]
pub(super) struct Entrance(Option<f32>);

impl Entrance {
    const STARTS: Self = Self(Some(0.));
    const OVER: Self = Self(None);

    fn after(delay: f32) -> Self {
        Self(Some(-delay))
    }

    /// Progress, from 0 to 1, of the block in this place.
    pub(super) fn step(self, place: usize) -> f32 {
        let delay = place.min(LAST_STEP) as f32 * STAGGER;
        self.0.map_or(1., |time| smooth(time, (delay, LENGTH)))
    }

    /// Forgets what is over: without this, frames would be drawn for nothing.
    fn advance(&mut self, by: f32) {
        self.0 = self.0.map(|time| time + by);
        if self.step(LAST_STEP) >= 1. {
            *self = Self::OVER;
        }
    }

    fn moving(self) -> bool {
        self.0.is_some()
    }
}

/// Measures how smooth the animations really are, on request: with
/// `AARU_FRAMES=<file>`, each one adds a line there. Numbers only.
struct Measure {
    file: std::path::PathBuf,
    /// Time between two frames.
    gaps: Vec<Duration>,
}

impl Measure {
    fn asked() -> Option<Self> {
        let file = std::env::var_os("AARU_FRAMES")?.into();
        let gaps = Vec::new();
        Some(Self { file, gaps })
    }

    fn finish(&mut self) {
        let gaps = std::mem::take(&mut self.gaps);
        let (Some(line), Ok(mut file)) = (
            summary(&gaps),
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&self.file),
        ) else {
            return;
        };
        let _ = writeln!(file, "{line}");
    }
}

/// The first gap is told apart: it is the frame with everything new.
fn summary(gaps: &[Duration]) -> Option<String> {
    let ms = |gap: &Duration| gap.as_secs_f64() * 1e3;
    let (first, others) = gaps.split_first()?;
    let worst = others.iter().map(ms).fold(0., f64::max);
    let average = others.iter().map(ms).sum::<f64>() / others.len().max(1) as f64;
    Some(format!(
        "{} frames, first {:.1} ms, then {average:.1} ms on average, {worst:.1} at worst",
        gaps.len(),
        ms(first)
    ))
}

/// What is moving in the window, outside the loading screen.
pub(super) struct Motion {
    /// When the last frame was drawn, if something was moving.
    frame: Option<Instant>,
    page: Entrance,
    /// The blocks and lists inside the page.
    blocks: Entrance,
    /// The character's details.
    sheet: Entrance,
    /// In the menu, then in the list of the settings.
    pub(super) menu: Marks,
    pub(super) tabs: Marks,
    pub(super) team: Team,
    measure: Option<Measure>,
}

impl Motion {
    pub(super) fn new() -> Self {
        Self {
            frame: None,
            page: Entrance::OVER,
            blocks: Entrance::OVER,
            sheet: Entrance::OVER,
            menu: Marks::default(),
            tabs: Marks::default(),
            team: Team::default(),
            measure: Measure::asked(),
        }
    }

    pub(super) fn change_page(&mut self) {
        self.page = Entrance::STARTS;
        self.blocks = Entrance::STARTS;
    }

    /// A frame is about to be drawn, this long after the previous one. A slow
    /// frame delays the movement instead of cutting it short: the first one of
    /// a page, with new pictures and text, is the slowest.
    /// Returns the time that everything goes through.
    fn advance(&mut self, since: Duration) -> f32 {
        let by = since.min(LONGEST_FRAME).as_secs_f32();
        let own = [&mut self.page, &mut self.blocks, &mut self.sheet];
        for entrance in own.into_iter().chain(self.team.entrances()) {
            entrance.advance(by);
        }
        self.menu.advance(by);
        self.tabs.advance(by);
        by
    }

    fn moving(&self) -> bool {
        [self.page, self.blocks, self.sheet]
            .iter()
            .any(|e| e.moving())
            || self.menu.moving()
            || self.tabs.moving()
            || self.team.moving()
    }
}

/// A row that the background and the mark go to.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Spot {
    /// `Page::Settings` is the row at the bottom.
    Page(Page),
    Help,
    Tab(Tab),
}

/// Where a row starts. It holds together however the list scrolls and the window is resized,
/// so that a mark can go from any row to any other: everything in between is a mix of both.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Place {
    y: f32,
    /// 1 for a row that scrolls, 0 for one that stays.
    scrolls: f32,
    /// 1 when `y` counts from the bottom, over the end of the list.
    bottom: f32,
    /// 1 for the square at the end of a row, and 1 for the row that leaves room for it.
    square: f32,
    short: f32,
}

impl Place {
    fn mix(self, to: Self, done: f32) -> Self {
        let mix = |from: f32, to: f32| from + (to - from) * done;
        Self {
            y: mix(self.y, to.y),
            scrolls: mix(self.scrolls, to.scrolls),
            bottom: mix(self.bottom, to.bottom),
            square: mix(self.square, to.square),
            short: mix(self.short, to.short),
        }
    }
}

/// Behind the rows of a list: a background that goes to the one under the mouse, and back to
/// the one on display when the mouse leaves; a mark that stays on the latter.
#[derive(Clone, Default)]
pub(super) struct Marks {
    /// The row under the mouse.
    pub(super) pointed: Option<Spot>,
    /// The row whose context menu is open, and that menu. It stays lit wherever the mouse goes.
    pub(super) held: Option<(Spot, EntityId)>,
    /// That menu has just closed: nothing tells which row is under a mouse that is still.
    pub(super) released: bool,
    background: Marker,
    mark: Marker,
}

impl Marks {
    pub(super) fn is_lit(&self, spot: Spot) -> bool {
        self.held.map(|(held, _)| held).or(self.pointed) == Some(spot)
    }

    fn aim(&mut self, shown: Option<Spot>, place: impl Fn(Spot) -> Option<Place>, animated: bool) {
        let target = |spot: Option<Spot>| spot.and_then(|spot| Some((spot, place(spot)?)));
        let shown = target(shown);
        let held = target(self.held.map(|(held, _)| held));
        let lit = held.or_else(|| target(self.pointed)).or(shown);
        self.background.aim(lit, animated);
        self.mark.aim(shown, animated);
    }

    fn advance(&mut self, by: f32) {
        self.background.advance(by);
        self.mark.advance(by);
    }

    fn moving(&self) -> bool {
        self.background.moving() || self.mark.moving()
    }

    /// `rows`: the whole list, with this margin on its sides. `share`: how much of a mark in
    /// this place is drawn here.
    fn paint(
        &self,
        rows: Bounds<Pixels>,
        margin: Pixels,
        scrolled: Pixels,
        share: impl Fn(Place) -> f32,
        window: &mut Window,
    ) {
        let scale = window.scale_factor();
        let area = |place: Place| {
            let height = rows.size.height * place.bottom;
            let y = rows.top() + px(place.y) + scrolled * place.scrolls + height;
            // On whole pixels of the screen, as the rows.
            let y = px((y.as_f32() * scale).round() / scale);
            let aside = rows.size.width - margin * 2. - px(MENU_ROW);
            let left = rows.left() + margin + aside * place.square;
            let right = rows.right() - margin - px(MENU_ROW + SETTINGS_GAP) * place.short;
            Bounds::from_corners(point(left, y), point(right, y + px(MENU_ROW)))
        };
        let (place, opacity) = self.background.now();
        let color = theme::selected().opacity(opacity * share(place));
        window.paint_quad(fill(area(place), color).corner_radii(px(6.)));
        let (place, opacity) = self.mark.now();
        let (width, height) = (px(3.), px(14.));
        let row = area(place);
        let corner = point(row.left(), row.top() + (row.size.height - height) / 2.);
        let color = theme::accent().opacity(opacity * share(place));
        let mark = Bounds::new(corner, size(width, height));
        window.paint_quad(fill(mark, color).corner_radii(width / 2.));
    }
}

/// What slides from one row to another.
#[derive(Clone, Default)]
struct Marker {
    /// Where it goes, if it is shown at all.
    target: Option<Spot>,
    /// Place and opacity at the start and at the end of the movement.
    from: (Place, f32),
    to: (Place, f32),
    /// Seconds since the start. `None`: arrived.
    time: Option<f32>,
}

impl Marker {
    /// A new target takes over from wherever the marker is.
    fn aim(&mut self, target: Option<(Spot, Place)>, animated: bool) {
        let spot = target.map(|(spot, _)| spot);
        if self.target != spot {
            let (place, opacity) = self.now();
            self.to = target.map_or((place, 0.), |(_, to)| (to, 1.));
            // Out of sight, it comes in where it is wanted.
            self.from = if opacity > 0. {
                (place, opacity)
            } else {
                (self.to.0, 0.)
            };
            self.target = spot;
            self.time = Some(0.);
        } else if let Some((_, place)) = target {
            // A new fight pushed the row down: the marker stays on it.
            self.to.0 = place;
        }
        if !animated {
            self.time = None;
        }
    }

    /// Its place and its opacity.
    fn now(&self) -> (Place, f32) {
        let done = self.time.map_or(1., |time| smooth(time, (0., SLIDE)));
        let (from, to) = (self.from, self.to);
        (from.0.mix(to.0, done), from.1 + (to.1 - from.1) * done)
    }

    fn advance(&mut self, by: f32) {
        self.time = self.time.map(|time| time + by).filter(|time| *time < SLIDE);
    }

    fn moving(&self) -> bool {
        self.time.is_some()
    }
}

/// What changes in the team on display, in the overview.
#[derive(Default)]
pub(super) struct Team {
    members: Vec<(u64, Entrance)>,
    /// The character on the field, the one before, and the change.
    on_field: Option<u64>,
    before: Option<u64>,
    turn: Entrance,
}

impl Default for Entrance {
    fn default() -> Self {
        Self::OVER
    }
}

impl Team {
    /// Compares the team with the one of the previous frame.
    fn follow(&mut self, team: &[u64], on_field: Option<u64>) {
        // The page has its own entrance.
        let first = self.members.is_empty();
        let known = std::mem::take(&mut self.members);
        self.members = team
            .iter()
            .map(|id| {
                let known = known.iter().find(|(known, _)| known == id);
                let new = if first {
                    Entrance::OVER
                } else {
                    Entrance::STARTS
                };
                (*id, known.map_or(new, |(_, entrance)| *entrance))
            })
            .collect();
        if self.on_field != on_field {
            self.before = self.on_field;
            self.on_field = on_field;
            self.turn = if first {
                Entrance::OVER
            } else {
                Entrance::STARTS
            };
        }
    }

    fn entrances(&mut self) -> impl Iterator<Item = &mut Entrance> {
        let members = self.members.iter_mut().map(|(_, entrance)| entrance);
        std::iter::once(&mut self.turn).chain(members)
    }

    fn moving(&self) -> bool {
        self.turn.moving() || self.members.iter().any(|(_, entrance)| entrance.moving())
    }

    /// Arrival of a character in the team, from 0 to 1.
    pub(super) fn arrival(&self, id: u64) -> f32 {
        let member = self.members.iter().find(|(member, _)| *member == id);
        member.map_or(1., |(_, entrance)| entrance.step(0))
    }

    /// How much a card is lit, from 0 to 1, for being on the field.
    pub(super) fn light(&self, id: u64) -> f32 {
        let turn = self.turn.step(0);
        if self.on_field == Some(id) {
            turn
        } else if self.before == Some(id) {
            1. - turn
        } else {
            0.
        }
    }

    /// A brief glow on the card of the character who has just come in.
    pub(super) fn glow(&self, id: u64) -> f32 {
        if self.on_field == Some(id) {
            1. - self.turn.step(LAST_STEP)
        } else {
            0.
        }
    }
}

impl Page {
    /// The pages with a fixed place in the menu, by group. The first one never scrolls,
    /// the others have a heading.
    pub(super) const MENU: [&'static [Self]; 4] = [
        &[Self::Overview, Self::Goals],
        &[
            Self::Characters,
            Self::Artifacts,
            Self::Inventory,
            Self::Achievements,
            Self::Quests,
            Self::Wishes,
        ],
        &[Self::Exploration, Self::Map],
        &[Self::Fights, Self::Live, Self::Training],
    ];

    /// Nothing to see there without the game: its row is hidden until then. These pages
    /// come last in the menu, so that no other row moves.
    pub(super) fn needs_game(self) -> bool {
        matches!(self, Self::Live | Self::Training)
    }

    /// Whether this version has it at all.
    pub(super) fn exists(self) -> bool {
        TRAINING || self != Self::Training
    }
}

impl Stats {
    /// Asks for the next frame as long as something moves, and only then.
    pub(super) fn animate(&mut self, model: &Model, window: &mut Window) {
        let now = Instant::now();
        let since = self.motion.frame.map(|frame| now.duration_since(frame));
        let by = self.motion.advance(since.unwrap_or_default());
        self.map_view.moves.advance(by);
        self.follow_team(model);
        self.aim_marks(model, window);
        let moving = self.motion.moving() || self.map_view.moves.moving();
        if let Some(measure) = &mut self.motion.measure {
            measure.gaps.extend(since);
            if !moving {
                measure.finish();
            }
        }
        self.motion.frame = moving.then_some(now);
        if moving || self.entering() {
            window.request_animation_frame();
        }
    }

    fn follow_team(&mut self, model: &Model) {
        if self.page != Page::Overview {
            self.motion.team = Team::default();
            return;
        }
        let team = shown_team(model);
        let team_motion = &mut self.motion.team;
        team_motion.follow(&team, model.combat.on_field);
        if !self.animated {
            team_motion.entrances().for_each(|e| *e = Entrance::OVER);
        }
    }

    /// The blocks and lists of the page on display.
    pub(super) fn blocks(&self) -> Entrance {
        self.motion.blocks
    }

    /// The details of the character on display.
    pub(super) fn sheet_blocks(&self) -> Entrance {
        self.motion.sheet
    }

    /// The page slides in a little, from left to right.
    pub(super) fn turn(&self, content: impl IntoElement) -> Div {
        let shown = self.motion.page.step(0);
        // Never quite empty: a blank frame between two pages reads as a blink.
        slide(shown, content)
            .size_full()
            .opacity(FAINTEST + (1. - FAINTEST) * shown)
    }

    fn aim_marks(&mut self, model: &Model, window: &Window) {
        let (rows, animated) = (self.menu_rows(model), self.animated);
        let still = MENU_MARGIN + Page::MENU[0].len() as f32 * MENU_PITCH;
        let place = |spot: Spot| {
            let bottom = Place {
                y: SETTINGS_PADDING - SETTINGS_ROW,
                bottom: 1.,
                ..Place::default()
            };
            Some(match spot {
                Spot::Page(Page::Settings) => Place {
                    short: 1.,
                    ..bottom
                },
                Spot::Help => Place {
                    square: 1.,
                    ..bottom
                },
                Spot::Page(page) => {
                    let first = Page::MENU[0].iter().position(|first| *first == page);
                    if let Some(at) = first {
                        let y = MENU_MARGIN + at as f32 * MENU_PITCH;
                        return Some(Place {
                            y,
                            ..Place::default()
                        });
                    }
                    let at = rows.iter().position(|row| row.page() == Some(page))?;
                    Place {
                        y: still + at as f32 * MENU_PITCH,
                        scrolls: 1.,
                        ..Place::default()
                    }
                }
                Spot::Tab(_) => return None,
            })
        };
        let shown = if self.page == Page::Settings && self.tab == Tab::Help {
            Spot::Help
        } else {
            Spot::Page(self.page)
        };
        let menu = &mut self.motion.menu;
        // The wheel moves the rows under a mouse that is still: nothing else tells it.
        let mut wheel = false;
        let list = self.menu.0.borrow().base_handle.clone();
        // The wheel can go past the ends: the list only comes back when it is drawn.
        let scrolled = list.offset().y.clamp(-list.max_offset().y, px(0.));
        let mouse = window.mouse_position();
        let y = mouse.y - list.bounds().top() - scrolled;
        let row = rows.get((y.as_f32() / MENU_PITCH).max(0.) as usize);
        let under = row.and_then(|row| row.page());
        if std::mem::take(&mut menu.released) {
            let mut seen = list.bounds();
            seen.size.height -= px(SETTINGS_ROW);
            if seen.contains(&mouse) {
                menu.pointed = under.map(Spot::Page);
            }
        }
        if let Some(Spot::Page(page)) = menu.pointed
            && rows.iter().any(|row| row.page() == Some(page))
            && let Some(under) = under
            && under != page
        {
            menu.pointed = Some(Spot::Page(under));
            wheel = true;
        }
        menu.aim(Some(shown), place, animated);
        if wheel {
            menu.background.time = None;
        }

        if self.page != Page::Settings {
            self.motion.tabs = Marks::default();
            return;
        }
        let place = |spot: Spot| {
            let at = Tab::MENU.iter().position(|tab| spot == Spot::Tab(*tab))?;
            Some(Place {
                y: at as f32 * MENU_PITCH,
                ..Place::default()
            })
        };
        let shown = Some(Spot::Tab(self.tab));
        self.motion.tabs.aim(shown, place, animated);
    }

    /// Behind all the rows of the menu. What is on its way to the bottom is drawn less and
    /// less here, and more and more by `menu_marks_above`.
    pub(super) fn menu_marks(&self) -> impl IntoElement + use<> {
        let marks = self.motion.menu.clone();
        let scroll = self.menu.0.borrow().base_handle.clone();
        // Painted once the list has updated its position.
        let paint = move |menu: Bounds<Pixels>, (), window: &mut Window, _: &mut App| {
            // The margin of `menu_slot`.
            let margin = rems(0.5).to_pixels(window.rem_size());
            let scrolled = scroll.offset().y;
            let edge = menu.top() + px(MENU_MARGIN + Page::MENU[0].len() as f32 * MENU_PITCH);
            let list = Bounds::from_corners(point(menu.left(), edge), menu.bottom_right());
            let still = Bounds::from_corners(menu.origin, point(menu.right(), edge));
            let below = |place: Place| 1. - place.bottom;
            window.with_content_mask(Some(ContentMask { bounds: list }), |window| {
                marks.paint(menu, margin, scrolled, below, window);
            });
            // A row that has scrolled away does not show between those that stay.
            let share = |place: Place| below(place) * (2. - 2. * place.scrolls).min(1.);
            window.with_content_mask(Some(ContentMask { bounds: still }), |window| {
                marks.paint(menu, margin, scrolled, share, window);
            });
        };
        canvas(|_, _, _| (), paint).absolute().inset_0()
    }

    /// Over the end of the list, where it fades out, and behind the settings row.
    pub(super) fn menu_marks_above(&self) -> impl IntoElement + use<> {
        let marks = self.motion.menu.clone();
        let scroll = self.menu.0.borrow().base_handle.clone();
        let paint = move |list: Bounds<Pixels>, (), window: &mut Window, _: &mut App| {
            let margin = rems(0.5).to_pixels(window.rem_size());
            let above = px(MENU_MARGIN + Page::MENU[0].len() as f32 * MENU_PITCH);
            let top = point(list.left(), list.top() - above);
            let menu = Bounds::from_corners(top, list.bottom_right());
            let scrolled = scroll.offset().y;
            window.with_content_mask(Some(ContentMask { bounds: list }), |window| {
                marks.paint(menu, margin, scrolled, |place| place.bottom, window);
            });
        };
        canvas(|_, _, _| (), paint).absolute().inset_0()
    }

    /// Behind the list of the settings.
    pub(super) fn tab_marks(&self) -> impl IntoElement + use<> {
        let marks = self.motion.tabs.clone();
        let paint = move |rows: Bounds<Pixels>, (), window: &mut Window, _: &mut App| {
            marks.paint(rows, px(0.), px(0.), |_| 1., window);
        };
        canvas(|_, _, _| (), paint).absolute().inset_0()
    }

    /// The inside of the page comes in again.
    pub(super) fn change_blocks(&mut self) {
        self.bring_blocks(0.);
    }

    /// The same, in that many seconds.
    pub(super) fn bring_blocks(&mut self, delay: f32) {
        if self.animated {
            self.motion.blocks = Entrance::after(delay);
        }
    }

    /// Another character is on display.
    pub(super) fn change_sheet(&mut self) {
        if self.animated {
            self.motion.sheet = Entrance::STARTS;
        }
    }

    /// Whether things move: the setting allows it, and so does the system.
    pub fn animated(&self) -> bool {
        self.animated
    }

    /// The ready-made components follow the same choice.
    pub(super) fn follow_animations(&mut self, cx: &mut App) {
        follow(self.settings.animations, cx);
        self.animated = !cx.reduce_motion();
    }

    pub(super) fn set_animations(&mut self, on: bool, cx: &mut Context<Self>) {
        self.settings.animations = on;
        self.motion = Motion::new();
        self.follow_animations(cx);
        self.save();
        cx.notify();
    }
}

/// Whether the ready-made components move: `wanted` in the settings, and by the system.
pub(super) fn follow(wanted: bool, cx: &mut App) {
    let preference = if wanted {
        ReduceMotionPreference::System
    } else {
        ReduceMotionPreference::Reduce
    };
    set_reduce_motion_preference(preference, cx);
}

/// A block that comes from the left.
pub(super) fn slide(shown: f32, child: impl IntoElement) -> Div {
    div()
        .flex_shrink_0()
        .relative()
        .left(px((shown - 1.) * DISTANCE))
        .opacity(shown)
        .child(child)
}

/// A row, or a block of details, that comes up into place.
pub(super) fn rise(shown: f32, child: impl IntoElement) -> Div {
    div()
        .flex_shrink_0()
        .relative()
        .top(px((1. - shown) * DISTANCE))
        .opacity(shown)
        .child(child)
}

#[cfg(test)]
mod tests {
    // Not everything: `gpui_kit::test` would replace the usual `#[test]`.
    use super::{
        Duration, LAST_STEP, LENGTH, LONGEST_FRAME, Marker, Marks, Motion, Page, Place, SLIDE,
        STAGGER, Spot, Team, summary,
    };

    #[test]
    fn everything_arrives_then_stops() {
        let mut motion = Motion::new();
        assert!(!motion.moving());
        motion.change_page();
        assert!(motion.moving() && motion.blocks.step(0) == 0.);
        // A slow frame does not skip the movement.
        motion.advance(Duration::from_secs(1));
        assert!(motion.moving() && motion.page.step(0) < 0.5);
        assert!(motion.blocks.step(3) <= motion.blocks.step(0));
        // Long lists wait no longer than the last step.
        let length = LAST_STEP as f32 * STAGGER + LENGTH;
        assert!(length < 0.6);
        for _ in 0..=(length / LONGEST_FRAME.as_secs_f32()) as usize {
            motion.advance(LONGEST_FRAME);
        }
        assert!(!motion.moving());
        assert_eq!(motion.blocks.step(1000), 1.);
    }

    #[test]
    fn the_menu_background_follows_the_mouse() {
        let at = |y: f32| Place {
            y,
            ..Place::default()
        };
        let row = |page, y| Some((Spot::Page(page), at(y)));
        let mut marker = Marker::default();
        // It comes in on the page on display, without sliding there.
        marker.aim(row(Page::Goals, 2.), true);
        assert_eq!(marker.now(), (at(2.), 0.));
        marker.advance(SLIDE);
        assert_eq!((marker.now(), marker.moving()), ((at(2.), 1.), false));
        // Halfway, another row takes over: no jump.
        marker.aim(row(Page::Map, 6.), true);
        marker.advance(SLIDE / 4.);
        let halfway = marker.now();
        assert!(halfway.0.y > 2. && halfway.0.y < 6.);
        marker.aim(row(Page::Overview, 1.), true);
        assert_eq!(marker.now(), halfway);
        marker.advance(SLIDE);
        assert_eq!(marker.now(), (at(1.), 1.));
        // The page on display is not in the menu: it fades where it is.
        marker.aim(None, true);
        marker.advance(SLIDE);
        assert_eq!(marker.now(), (at(1.), 0.));
        // Without animations, it is there at once.
        marker.aim(row(Page::Live, 4.), false);
        assert_eq!((marker.now(), marker.moving()), ((at(4.), 1.), false));
    }

    #[test]
    fn a_row_stays_lit_while_its_context_menu_is_open() {
        let place = |spot| {
            let y = match spot {
                Spot::Page(Page::Past(at)) => at as f32,
                _ => 0.,
            };
            Some(Place {
                y,
                ..Place::default()
            })
        };
        let (fight, other) = (Spot::Page(Page::Past(5)), Spot::Page(Page::Past(7)));
        let shown = Some(Spot::Page(Page::Map));
        let mut marks = Marks {
            held: Some((fight, 1.into())),
            ..Marks::default()
        };
        // The mouse is on the context menu, then on another row.
        for pointed in [None, Some(other)] {
            marks.pointed = pointed;
            marks.aim(shown, place, false);
            assert_eq!(marks.background.now().0.y, 5.);
            assert!(marks.is_lit(fight) && !marks.is_lit(other));
        }
        marks.held = None;
        marks.aim(shown, place, false);
        assert_eq!(marks.background.now().0.y, 7.);
        // The fight has just been deleted.
        marks.held = Some((fight, 1.into()));
        marks.pointed = None;
        let place = |spot| place(spot).filter(|_| spot != fight);
        marks.aim(shown, place, false);
        assert_eq!(marks.background.now().0.y, 0.);
    }

    #[test]
    fn a_new_fight_carries_the_mark_along() {
        let row = |y: f32| {
            let place = Place {
                y,
                scrolls: 1.,
                ..Place::default()
            };
            Some((Spot::Page(Page::Past(7)), place))
        };
        let mut marker = Marker::default();
        marker.aim(row(30.), false);
        marker.aim(row(60.), true);
        assert!(!marker.moving() && marker.now().0.y == 60.);
    }

    #[test]
    fn hidden_rows_come_last() {
        let pages = Page::MENU.concat();
        let first = pages.iter().position(|page| page.needs_game());
        assert!(pages[first.unwrap()..].iter().all(|page| page.needs_game()));
    }

    #[test]
    fn a_change_of_character_shows() {
        let mut team = Team::default();
        team.follow(&[1, 2], Some(1));
        // Already there when the page opens.
        assert!(!team.moving());
        assert_eq!((team.light(1), team.light(2)), (1., 0.));
        team.follow(&[1, 2], Some(2));
        assert_eq!((team.light(1), team.light(2)), (1., 0.));
        assert_eq!(team.glow(2), 1.);
        team.turn.advance(LENGTH);
        assert_eq!((team.light(1), team.light(2)), (0., 1.));
        team.turn.advance(1.);
        assert!(!team.moving());
        // Only the new character arrives.
        team.follow(&[3, 1], Some(2));
        assert_eq!((team.arrival(3), team.arrival(1)), (0., 1.));
    }

    #[test]
    fn frames_are_summed_up() {
        assert_eq!(summary(&[]), None);
        let gaps = [30, 6, 8].map(Duration::from_millis);
        let line = "3 frames, first 30.0 ms, then 7.0 ms on average, 8.0 at worst";
        assert_eq!(summary(&gaps).as_deref(), Some(line));
    }
}
