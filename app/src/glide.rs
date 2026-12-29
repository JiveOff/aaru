//! The player between two of the positions that the game gives, about twice a second.

use std::time::Instant;

use aaru_core::world::Player;

/// The marker slides from one position to the next. It takes a little longer than the usual
/// gap, to be still moving when the next one comes.
const GLIDE: f32 = 1.25;
const GAPS: (f32, f32) = (0.3, 1.);
/// Further than this, in metres, it is a teleport.
const JUMP: f32 = 60.;

/// The player's marker, on its way to the last position known.
#[derive(Clone, Copy)]
pub struct Glide {
    from: [f32; 3],
    pub to: Player,
    pub since: Instant,
    turn: f32,
    /// Usual time between two positions, in seconds.
    gap: f32,
}

impl Glide {
    /// `before`: where the marker was going, to leave from there.
    pub fn new(before: Option<&Self>, to: Player) -> Self {
        let near = before.filter(|p| {
            let at = p.at();
            let away = (at[0] - to.at[0]).hypot(at[2] - to.at[2]);
            p.to.scene == to.scene && away < JUMP
        });
        let gap = near.map_or(0.5, |p| {
            // A pause says nothing of the pace.
            let last = p.since.elapsed().as_secs_f32().clamp(GAPS.0, GAPS.1);
            p.gap * 0.7 + last * 0.3
        });
        Self {
            from: near.map_or(to.at, Self::at),
            to,
            since: Instant::now(),
            turn: near.map_or(to.facing, Self::facing),
            gap,
        }
    }

    pub fn progress(&self) -> f32 {
        (self.since.elapsed().as_secs_f32() / (self.gap * GLIDE)).min(1.)
    }

    /// Turns by the shortest way.
    pub fn facing(&self) -> f32 {
        let by = (self.to.facing - self.turn + 540.).rem_euclid(360.) - 180.;
        // Done just when the next direction comes: a long turn goes on without a stop.
        self.turn + by * (self.progress() * GLIDE).min(1.)
    }

    /// In the game's coordinates.
    pub fn at(&self) -> [f32; 3] {
        let done = self.progress();
        [0, 1, 2].map(|axis| self.from[axis] + (self.to.at[axis] - self.from[axis]) * done)
    }
}
