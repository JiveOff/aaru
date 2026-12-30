//! Where the player went, to draw it on the map. Kept on this computer only.
//!
//! The game gives the position about twice a second. Only the points that change the line
//! are kept, to the metre, in stretches of a few minutes: one per line of a file that only
//! grows.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::map;
use crate::map::world::Player;

/// Further than this between two positions, in metres, it is a teleport.
pub const JUMP: f32 = 60.;
/// A shorter move is not looked at: characters move about during a fight.
const STEP: f32 = 2.;
/// How far from what was walked the line can be, in metres.
const TOLERANCE: f32 = 1.5;
/// A stretch is written once it is over: this is what a crash can lose.
const LONGEST_MS: i64 = 120_000;
const MOST_POINTS: usize = 128;

/// A part of a walk, without a teleport.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stretch {
    pub scene: u64,
    /// When the play session it belongs to started, in Unix seconds.
    pub session: i64,
    /// In Unix milliseconds.
    pub from: i64,
    pub to: i64,
    /// North and west, in metres of the game. In the file, each one is counted from the one
    /// before.
    #[serde(with = "steps")]
    pub path: Vec<[i32; 2]>,
}

impl Stretch {
    /// In metres.
    pub fn length(&self) -> f32 {
        let pairs = self.path.windows(2);
        pairs.map(|p| distance(metres(p[0]), metres(p[1]))).sum()
    }
}

mod steps {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(path: &[[i32; 2]], to: S) -> Result<S::Ok, S::Error> {
        let mut last = [0; 2];
        to.collect_seq(path.iter().flat_map(|at| {
            let step = [at[0].wrapping_sub(last[0]), at[1].wrapping_sub(last[1])];
            last = *at;
            step
        }))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<[i32; 2]>, D::Error> {
        let steps = Vec::<i32>::deserialize(from)?;
        let mut last = [0i32; 2];
        let points = steps.as_chunks::<2>().0.iter().map(|step| {
            last = [last[0].wrapping_add(step[0]), last[1].wrapping_add(step[1])];
            last
        });
        Ok(points.collect())
    }
}

fn metres(at: [i32; 2]) -> [f32; 2] {
    at.map(|v| v as f32)
}

fn distance(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// From a point to the segment between two others.
fn away(point: [f32; 2], from: [f32; 2], to: [f32; 2]) -> f32 {
    let along = [to[0] - from[0], to[1] - from[1]];
    let squared = along[0] * along[0] + along[1] * along[1];
    if squared == 0. {
        return distance(point, from);
    }
    let part = (point[0] - from[0]) * along[0] + (point[1] - from[1]) * along[1];
    let part = (part / squared).clamp(0., 1.);
    let nearest = [from[0] + along[0] * part, from[1] + along[1] * part];
    distance(point, nearest)
}

/// The stretch being walked.
struct Current {
    /// With the points that are sure.
    stretch: Stretch,
    /// Those since the last sure one, which a single line may replace.
    loose: Vec<[f32; 2]>,
}

impl Current {
    fn new(at: i64, session: i64, scene: u64, here: [f32; 2]) -> Self {
        Self {
            stretch: Stretch {
                scene,
                session,
                from: at,
                to: at,
                path: vec![here.map(|v| v.round() as i32)],
            },
            loose: Vec::new(),
        }
    }

    fn corner(&self) -> [f32; 2] {
        self.stretch.path.last().map_or([0.; 2], |at| metres(*at))
    }

    fn last(&self) -> [f32; 2] {
        self.loose.last().copied().unwrap_or_else(|| self.corner())
    }

    fn keep_last(&mut self) {
        if let Some(last) = self.loose.last() {
            self.stretch.path.push(last.map(|v| v.round() as i32));
            self.loose.clear();
        }
    }

    fn add(&mut self, at: i64, here: [f32; 2]) {
        let from = self.corner();
        let straight = |p: &[f32; 2]| away(*p, from, here) <= TOLERANCE;
        if !self.loose.iter().all(straight) || self.loose.len() >= MOST_POINTS {
            self.keep_last();
        }
        self.loose.push(here);
        self.stretch.to = at;
    }

    fn is_long(&self, at: i64) -> bool {
        self.stretch.path.len() >= MOST_POINTS || at - self.stretch.from >= LONGEST_MS
    }
}

#[derive(Default)]
pub struct Trail {
    /// Over, since Aaru was opened.
    done: Vec<Stretch>,
    /// How many of them are in the file.
    written: usize,
    current: Option<Current>,
    /// Changes when everything is forgotten: what was read from the file is too old.
    pub version: u64,
}

impl Trail {
    /// The player is there, or nowhere known.
    pub fn follow(&mut self, at: i64, session: i64, player: Option<Player>) {
        let Some(player) = player.filter(|p| map::of(p.scene).is_some()) else {
            self.cut();
            return;
        };
        let here = [player.at[0], player.at[2]];
        let goes_on = self.current.as_ref().is_some_and(|c| {
            let stretch = (c.stretch.scene, c.stretch.session);
            stretch == (player.scene, session) && distance(c.last(), here) <= JUMP
        });
        if !goes_on {
            self.cut();
        }
        let start = |here| Current::new(at, session, player.scene, here);
        let current = self.current.get_or_insert_with(|| start(here));
        if distance(current.last(), here) < STEP {
            return;
        }
        if current.is_long(at) {
            // The next one starts where this one ends.
            let last = current.last();
            self.cut();
            self.current.insert(start(last)).add(at, here);
        } else {
            current.add(at, here);
        }
    }

    /// Ends the stretch being walked.
    pub fn cut(&mut self) {
        if let Some(mut current) = self.current.take() {
            current.keep_last();
            if current.stretch.path.len() > 1 {
                self.done.push(current.stretch);
            }
        }
    }

    pub fn forget(&mut self) {
        *self = Self {
            version: self.version + 1,
            ..Self::default()
        };
    }

    /// Those that are over, since Aaru was opened.
    pub fn done(&self) -> &[Stretch] {
        &self.done
    }

    /// Start of the last play session walked since Aaru was opened, in Unix seconds, or 0.
    pub fn session(&self) -> i64 {
        let current = self.current.as_ref().map(|c| &c.stretch);
        let last = current.or(self.done.last());
        last.map_or(0, |stretch| stretch.session)
    }

    /// The scene of the one being walked, and its points.
    pub fn current(&self) -> Option<(u64, Vec<[f32; 2]>)> {
        let current = self.current.as_ref()?;
        let sure = current.stretch.path.iter().map(|at| metres(*at));
        let points = sure.chain(current.loose.iter().copied()).collect();
        Some((current.stretch.scene, points))
    }

    /// Adds to the file what it does not have.
    pub fn save(&mut self, path: &Path) -> Result<()> {
        let new = &self.done[self.written..];
        if new.is_empty() {
            return Ok(());
        }
        let mut lines = String::new();
        for stretch in new {
            lines.push_str(&serde_json::to_string(stretch)?);
            lines.push('\n');
        }
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        let mut file = OpenOptions::new().create(true).append(true).open(path)?;
        // Even if it fails: writing half of them again would repeat the others.
        self.written = self.done.len();
        file.write_all(lines.as_bytes())?;
        Ok(())
    }
}

/// What was saved, oldest first. A damaged line is skipped.
pub fn load(path: &Path) -> Vec<Stretch> {
    let text = fs::read(path).unwrap_or_default();
    let lines = text.split(|byte| *byte == b'\n');
    lines
        .filter_map(|line| serde_json::from_slice(line).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn player(scene: u64, x: f32, z: f32) -> Option<Player> {
        Some(Player {
            scene,
            at: [x, 200., z],
            facing: 0.,
        })
    }

    /// Twice a second, at the pace of a sprint.
    fn walk(trail: &mut Trail, from: i64, steps: i64, at: impl Fn(f32) -> [f32; 2]) {
        for step in 0..steps {
            let [x, z] = at(step as f32 * 3.5);
            trail.follow(from + step * 500, 7, player(3, x, z));
        }
    }

    #[test]
    fn a_straight_line_is_two_points() {
        let mut trail = Trail::default();
        walk(&mut trail, 0, 100, |far| [far, 1000.4]);
        // Standing still, or nearly.
        trail.follow(60_000, 7, player(3, 347., 1000.));
        trail.cut();
        assert_eq!(trail.done.len(), 1);
        assert_eq!(trail.done[0].path, [[0, 1000], [347, 1000]]);
        assert_eq!(trail.done[0].to, 49_500);
    }

    #[test]
    fn the_line_stays_close_to_the_walk() {
        let at = |far: f32| [60. * (far / 50.).sin(), far];
        let mut trail = Trail::default();
        walk(&mut trail, 0, 200, at);
        trail.cut();
        let path = &trail.done[0].path;
        assert!(path.len() < 60, "{} points", path.len());
        for step in 0..200 {
            let point = at(step as f32 * 3.5);
            let near = path.windows(2);
            let near = near.map(|p| away(point, metres(p[0]), metres(p[1])));
            // Half a metre lost on each axis by rounding.
            assert!(near.fold(f32::MAX, f32::min) < TOLERANCE + 0.8);
        }
    }

    #[test]
    fn cuts_at_teleports_and_joins_the_rest() {
        let mut trail = Trail::default();
        walk(&mut trail, 0, 10, |far| [far, 0.]);
        // Without a loading screen, then with one, then into a domain.
        walk(&mut trail, 10_000, 10, |far| [500. + far, 0.]);
        trail.follow(20_000, 7, None);
        walk(&mut trail, 21_000, 10, |far| [540. + far, 0.]);
        trail.follow(30_000, 7, player(20001, 571., 0.));
        assert_eq!(trail.done.len(), 3);
        assert!(trail.current().is_none());
        trail.forget();
        // Six minutes on foot.
        walk(&mut trail, 40_000, 720, |far| [far, 0.]);
        trail.cut();
        assert!(trail.done.len() >= 3);
        for pair in trail.done.windows(2) {
            assert_eq!(pair[0].path.last(), pair[1].path.first());
        }
    }

    #[test]
    fn saves_each_stretch_once() {
        let path = std::env::temp_dir().join(format!("trail-{}.jsonl", std::process::id()));
        let _ = fs::remove_file(&path);
        let mut trail = Trail::default();
        walk(&mut trail, 0, 10, |far| [-far, far]);
        trail.save(&path).unwrap();
        assert!(!path.exists());
        trail.cut();
        trail.save(&path).unwrap();
        // Aaru stopped in the middle of a line.
        let mut file = OpenOptions::new().append(true).open(&path).unwrap();
        file.write_all(b"{\"scene\":3,\n").unwrap();
        walk(&mut trail, 10_000, 10, |far| [far, 5.]);
        trail.cut();
        trail.save(&path).unwrap();
        trail.save(&path).unwrap();
        assert_eq!(load(&path), trail.done);
        fs::remove_file(&path).unwrap();
    }
}
