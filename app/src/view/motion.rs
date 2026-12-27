//! Short animations when what is on display changes.
//!
//! GPUI places everything on whole pixels: a slow movement looks like a low
//! frame rate, whatever the real one is. So movements here are short and quick,
//! and anything slow only changes in light or opacity.

use std::collections::HashMap;
use std::io::Write as _;

use super::overview::shown_team;
use super::*;

/// Length of a movement, in seconds.
const LENGTH: f32 = 0.24;
/// Between two blocks that appear one after the other.
const STAGGER: f32 = 0.035;
/// Blocks further down arrive with this one.
const LAST_STEP: usize = 10;
const DISTANCE: f32 = 14.;
/// A page starts with this opacity.
const FAINTEST: f32 = 0.3;
/// Time that a movement goes through in one frame, at most.
const LONGEST_FRAME: Duration = Duration::from_millis(34);

/// Progress from 0 to 1 of a motion (start, duration), fast then gentle.
pub(crate) fn smooth(time: f32, (start, length): (f32, f32)) -> f32 {
    let t = ((time - start) / length).clamp(0., 1.);
    1. - (1. - t).powi(3)
}

/// Something that has just appeared, and for how many seconds. `None`: nothing
/// moves any more.
#[derive(Clone, Copy)]
pub(super) struct Entrance(Option<f32>);

impl Entrance {
    const STARTS: Self = Self(Some(0.));
    const OVER: Self = Self(None);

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
    /// The menu's highlight comes from this page.
    before: Option<Page>,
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
            before: None,
            team: Team::default(),
            measure: Measure::asked(),
        }
    }

    pub(super) fn change_page(&mut self, from: Page) {
        self.page = Entrance::STARTS;
        self.blocks = Entrance::STARTS;
        self.before = Some(from);
    }

    /// A frame is about to be drawn, this long after the previous one. A slow
    /// frame delays the movement instead of cutting it short: the first one of
    /// a page, with new pictures and text, is the slowest.
    fn advance(&mut self, since: Duration) {
        let by = since.min(LONGEST_FRAME).as_secs_f32();
        let own = [&mut self.page, &mut self.blocks, &mut self.sheet];
        for entrance in own.into_iter().chain(self.team.entrances()) {
            entrance.advance(by);
        }
        if !self.page.moving() {
            self.before = None;
        }
    }

    fn moving(&self) -> bool {
        [self.page, self.blocks, self.sheet]
            .iter()
            .any(|e| e.moving())
            || self.team.moving()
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
    /// Artworks: `None` until they can be drawn.
    arts: HashMap<u64, Option<Entrance>>,
}

impl Default for Entrance {
    fn default() -> Self {
        Self::OVER
    }
}

impl Team {
    /// Compares the team with the one of the previous frame.
    fn follow(&mut self, team: &[u64], on_field: Option<u64>, ready: impl Fn(u64) -> bool) {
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
        self.arts.retain(|id, _| team.contains(id));
        for id in team {
            let ready = ready(*id);
            match self.arts.get_mut(id) {
                Some(art) if art.is_none() && ready => *art = Some(Entrance::STARTS),
                Some(_) => {}
                None => {
                    self.arts.insert(*id, ready.then_some(Entrance::OVER));
                }
            }
        }
    }

    fn entrances(&mut self) -> impl Iterator<Item = &mut Entrance> {
        let members = self.members.iter_mut().map(|(_, entrance)| entrance);
        let arts = self.arts.values_mut().flatten();
        std::iter::once(&mut self.turn).chain(members).chain(arts)
    }

    fn moving(&self) -> bool {
        self.turn.moving()
            || self.members.iter().any(|(_, entrance)| entrance.moving())
            || self.arts.values().flatten().any(|art| art.moving())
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

    /// Opacity of the artwork, which comes in once it is ready.
    pub(super) fn art(&self, id: u64) -> f32 {
        match self.arts.get(&id) {
            Some(art) => art.map_or(0., |entrance| entrance.step(0)),
            None => 1.,
        }
    }
}

impl Page {
    /// The pages with a fixed place at the top of the menu.
    const MENU: [Self; 10] = [
        Self::Overview,
        Self::Live,
        Self::Training,
        Self::Characters,
        Self::Artifacts,
        Self::Inventory,
        Self::Goals,
        Self::Achievements,
        Self::Wishes,
        Self::Exploration,
    ];

    pub(super) fn place(self) -> Option<usize> {
        Self::MENU.iter().position(|page| *page == self)
    }
}

impl Stats {
    /// Asks for the next frame as long as something moves, and only then.
    pub(super) fn animate(&mut self, model: &Model, window: &mut Window, cx: &mut App) {
        let now = Instant::now();
        let since = self.motion.frame.map(|frame| now.duration_since(frame));
        self.motion.advance(since.unwrap_or_default());
        self.follow_team(model, window, cx);
        let moving = self.motion.moving();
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

    fn follow_team(&mut self, model: &Model, window: &mut Window, cx: &mut App) {
        if self.page != Page::Overview {
            self.motion.team = Team::default();
            return;
        }
        let team = shown_team(model);
        // Those already loaded are found at once. The others draw this view
        // again when they are.
        let ready: Vec<u64> = team
            .iter()
            .copied()
            .filter(|id| {
                let art = Resource::Embedded(image("splash", id).into());
                let art = window.use_asset::<ImgResourceLoader>(&art, cx);
                art.is_some_and(|art| art.is_ok())
            })
            .collect();
        let team_motion = &mut self.motion.team;
        team_motion.follow(&team, model.combat.on_field, |id| ready.contains(&id));
        if !self.settings.animations {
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

    /// The highlight behind the menu's current page, `pitch` apart. It slides
    /// from the previous one.
    pub(super) fn menu_highlight(&self, pitch: f32) -> Option<Div> {
        let to = self.page.place()? as f32;
        let shown = self.motion.page.step(0);
        let from = self.motion.before.and_then(Page::place);
        let place = from.map_or(to, |from| from as f32 + (to - from as f32) * shown);
        Some(
            div()
                .absolute()
                .top(px(8. + place * pitch))
                .left_2()
                .right_2()
                .h(px(MENU_ROW))
                .rounded(px(6.))
                .bg(theme::selected())
                .when(from.is_none(), |this| this.opacity(shown)),
        )
    }

    /// The inside of the page comes in again.
    pub(super) fn change_blocks(&mut self) {
        if self.settings.animations {
            self.motion.blocks = Entrance::STARTS;
        }
    }

    /// Another character is on display.
    pub(super) fn change_sheet(&mut self) {
        if self.settings.animations {
            self.motion.sheet = Entrance::STARTS;
        }
    }

    pub(super) fn set_animations(&mut self, on: bool, cx: &mut Context<Self>) {
        self.settings.animations = on;
        self.motion = Motion::new();
        // The ready-made components follow this one.
        cx.set_reduce_motion(!on);
        self.save();
        cx.notify();
    }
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
    use super::{Duration, LAST_STEP, LENGTH, LONGEST_FRAME, Motion, Page, STAGGER, Team, summary};

    #[test]
    fn everything_arrives_then_stops() {
        let mut motion = Motion::new();
        assert!(!motion.moving());
        motion.change_page(Page::Overview);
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
        assert!(!motion.moving() && motion.before.is_none());
        assert_eq!(motion.blocks.step(1000), 1.);
    }

    #[test]
    fn a_change_of_character_shows() {
        let mut team = Team::default();
        team.follow(&[1, 2], Some(1), |id| id == 1);
        // Already there when the page opens.
        assert!(!team.moving());
        assert_eq!((team.light(1), team.light(2)), (1., 0.));
        assert_eq!((team.art(1), team.art(2)), (1., 0.));
        team.follow(&[1, 2], Some(2), |id| id == 1);
        assert_eq!((team.light(1), team.light(2)), (1., 0.));
        assert_eq!(team.glow(2), 1.);
        team.turn.advance(LENGTH);
        assert_eq!((team.light(1), team.light(2)), (0., 1.));
        team.turn.advance(1.);
        // The artwork comes in when it is there, not before.
        assert!(!team.moving());
        team.follow(&[1, 2], Some(2), |_| true);
        assert!(team.moving() && team.art(2) == 0.);
        // Only the new character arrives.
        team.follow(&[3, 1], Some(2), |_| true);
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
