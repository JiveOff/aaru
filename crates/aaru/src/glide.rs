//! The player between two of the positions that the game gives, about twice a second.

use std::time::Instant;

use aaru_core::map::trail::JUMP;
use aaru_core::map::world::Player;

/// The marker slides from one position to the next. It takes a little longer than the usual
/// gap, to be still moving when the next one comes.
const GLIDE: f32 = 1.25;
const GAPS: (f32, f32) = (0.3, 1.);
/// The character turns at once, and the game tells it at the next position: the marker starts
/// and stops softly. How stiff it is, and when it is in place, in seconds.
const TURN: f32 = 7.;
const TURNED: f32 = 1.3;

/// The player's marker, on its way to the last position known.
#[derive(Clone, Copy)]
pub struct Glide {
    from: [f32; 3],
    pub to: Player,
    pub since: Instant,
    turn: f32,
    /// How fast it was turning then, in degrees a second.
    spin: f32,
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
            spin: near.map_or(0., |p| p.turning().1),
            gap,
        }
    }

    pub fn progress(&self) -> f32 {
        (self.since.elapsed().as_secs_f32() / (self.gap * GLIDE)).min(1.)
    }

    pub fn facing(&self) -> f32 {
        self.turning().0
    }

    pub fn turns(&self) -> bool {
        (self.turn != self.to.facing || self.spin != 0.)
            && self.since.elapsed().as_secs_f32() < TURNED
    }

    /// Its direction and speed, as those of a spring that never goes too far from rest. Turns
    /// by the shortest way.
    fn turning(&self) -> (f32, f32) {
        let time = self.since.elapsed().as_secs_f32();
        let left = (self.turn - self.to.facing + 540.).rem_euclid(360.) - 180.;
        if time >= TURNED {
            return (self.turn - left, 0.);
        }
        let push = self.spin + TURN * left;
        let slows = (-TURN * time).exp();
        let away = (left + push * time) * slows;
        let speed = (self.spin - TURN * push * time) * slows;
        (self.turn - left + away, speed)
    }

    /// In the game's coordinates.
    pub fn at(&self) -> [f32; 3] {
        let done = self.progress();
        [0, 1, 2].map(|axis| self.from[axis] + (self.to.at[axis] - self.from[axis]) * done)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn facing(facing: f32) -> Player {
        Player {
            scene: 3,
            at: [0.; 3],
            facing,
        }
    }

    #[test]
    fn turns_softly_by_the_shortest_way() {
        let mut glide = Glide::new(Some(&Glide::new(None, facing(350.))), facing(80.));
        let start = glide.since;
        let mut last = (350., 0.);
        for step in 1..=100 {
            glide.since = start - Duration::from_millis(step * 14);
            let now = glide.turning();
            assert!(now.0 >= last.0 && now.0 <= 440.01, "{now:?}");
            assert!((now.1 - last.1).abs() < 90.);
            last = now;
        }
        assert_eq!(last, (440., 0.));
        assert!(!glide.turns());

        // Another direction on the way: the same place and speed.
        glide.since = Instant::now() - Duration::from_millis(200);
        let (at, speed) = glide.turning();
        let next = Glide::new(Some(&glide), facing(120.));
        assert!((next.turn - at).abs() < 5. && (next.spin - speed).abs() < 20. && speed > 100.);
        assert!(next.turns());
    }
}
