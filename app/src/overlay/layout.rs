//! Where the elements of the overlay go. Lengths are those of the game's own
//! interface, on a 1920 × 1080 screen, and each place is counted from the
//! nearest edge: it holds in a window of another size or shape.

use serde::{Deserialize, Serialize};

/// Distances from the edges that dragging catches: left or right, and top or
/// bottom.
const MARGINS: [f32; 2] = [28., 20.];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Element {
    /// DPS and team.
    Damage,
    /// Next action of the rotation. Its place is that of the action to play:
    /// the steps before and after it go around.
    Action,
    /// Last actions played.
    Log,
    /// Chests around the player, or the guide of a route.
    Radar,
    /// The same during a fight, where it can have another place.
    FightRadar,
    /// Buffs on the character played.
    Buffs,
    /// Over the wish screen.
    Pity,
}

/// When elements are on display: only how the settings are sorted. Each element decides by itself
/// when it shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scene {
    Exploration,
    #[default]
    Fight,
    Wishes,
}

impl Scene {
    pub const ALL: [Self; 3] = [Self::Exploration, Self::Fight, Self::Wishes];

    /// The last one is on top.
    pub const fn elements(self) -> &'static [Element] {
        match self {
            Self::Exploration => &[Element::Radar],
            Self::Fight => &[
                Element::FightRadar,
                Element::Damage,
                Element::Log,
                Element::Buffs,
                Element::Action,
            ],
            Self::Wishes => &[Element::Pity],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    pub damage: Place,
    pub action: Place,
    pub log: Place,
    pub radar: Place,
    /// During a fight. `None`: the same place.
    pub fight_radar: Option<Place>,
    pub buffs: Place,
    pub pity: Place,
}

/// Horizontally, then vertically.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub x: Spot,
    pub y: Spot,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spot {
    pub from: Edge,
    pub gap: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Edge {
    /// Left or top.
    Start,
    /// From the middle of the screen to the middle of the element.
    Middle,
    /// Right or bottom.
    End,
}

impl Default for Layout {
    /// DPS and team over the game's chat button, next action under the
    /// character, the buffs at the same place, last actions under the life of a boss and the
    /// timer. Chests in the middle of the left edge, with room for what the game shows there.
    /// Pity on the right, between the primogems of the wish screen and where the team is.
    fn default() -> Self {
        let place = |x, left, bottom| Place {
            x: Spot { from: x, gap: left },
            y: Spot {
                from: Edge::End,
                gap: bottom,
            },
        };
        Self {
            damage: place(Edge::Start, 28, 20),
            action: place(Edge::Middle, 0, 142),
            log: Place {
                x: Spot {
                    from: Edge::Middle,
                    gap: 0,
                },
                y: Spot {
                    from: Edge::Start,
                    gap: 200,
                },
            },
            radar: Place {
                x: Spot {
                    from: Edge::Start,
                    gap: 60,
                },
                y: Spot {
                    from: Edge::Middle,
                    gap: 0,
                },
            },
            fight_radar: None,
            buffs: place(Edge::Middle, 0, 142),
            pity: Place {
                x: Spot {
                    from: Edge::End,
                    gap: 28,
                },
                y: Spot {
                    from: Edge::Start,
                    gap: 92,
                },
            },
        }
    }
}

impl Layout {
    /// The buffs have the same place as the next action, which few players show: there, they go
    /// above it, unless one of the two was moved.
    pub fn above_action(self) -> Self {
        let usual = Self::default();
        let mut layout = self;
        if (self.buffs, self.action) == (usual.buffs, usual.action) {
            layout.buffs.y.gap = 244;
        }
        layout
    }

    /// Puts back the elements of a scene where they are by default.
    pub fn reset(&mut self, scene: Scene) {
        for element in scene.elements() {
            match element {
                Element::FightRadar => self.fight_radar = None,
                element => *self.place_mut(*element) = Self::default().place(*element),
            }
        }
    }

    pub fn place(&self, element: Element) -> Place {
        match element {
            Element::Damage => self.damage,
            Element::Action => self.action,
            Element::Log => self.log,
            Element::Radar => self.radar,
            Element::FightRadar => self.fight_radar.unwrap_or(self.radar),
            Element::Buffs => self.buffs,
            Element::Pity => self.pity,
        }
    }

    pub fn place_mut(&mut self, element: Element) -> &mut Place {
        match element {
            Element::Damage => &mut self.damage,
            Element::Action => &mut self.action,
            Element::Log => &mut self.log,
            Element::Radar => &mut self.radar,
            Element::FightRadar => self.fight_radar.get_or_insert(self.radar),
            Element::Buffs => &mut self.buffs,
            Element::Pity => &mut self.pity,
        }
    }
}

impl Place {
    /// Left and top of an element of this size.
    pub fn position(self, size: [f32; 2], screen: [f32; 2]) -> [f32; 2] {
        [
            self.x.position(size[0], screen[0]),
            self.y.position(size[1], screen[1]),
        ]
    }

    pub fn nearest(position: [f32; 2], size: [f32; 2], screen: [f32; 2]) -> Self {
        Self {
            x: Spot::nearest(position[0], size[0], screen[0]),
            y: Spot::nearest(position[1], size[1], screen[1]),
        }
    }
}

impl Spot {
    /// Never out of the screen.
    fn position(self, size: f32, screen: f32) -> f32 {
        let gap = self.gap as f32;
        let room = (screen - size).max(0.);
        let position = match self.from {
            Edge::Start => gap,
            Edge::Middle => room / 2. + gap,
            Edge::End => room - gap,
        };
        position.clamp(0., room)
    }

    fn nearest(position: f32, size: f32, screen: f32) -> Self {
        let room = (screen - size).max(0.);
        let position = position.clamp(0., room);
        let spots = [
            (Edge::Start, position),
            (Edge::Middle, position - room / 2.),
            (Edge::End, room - position),
        ];
        let nearest = spots
            .into_iter()
            .min_by(|a, b| a.1.abs().total_cmp(&b.1.abs()));
        let (from, gap) = nearest.expect("three spots");
        Self {
            from,
            gap: gap.round() as i32,
        }
    }
}

/// An element being dragged.
pub struct Dragged {
    pub size: [f32; 2],
    /// Place it has by default.
    pub usual: Place,
    /// Position and size of the other elements on display.
    pub others: Vec<([f32; 2], [f32; 2])>,
    pub screen: [f32; 2],
}

impl Dragged {
    /// Where the element goes when dragged to this position, and the vertical
    /// and horizontal lines it caught. A line catches from as far as `reach`.
    pub fn catch(&self, position: [f32; 2], reach: f32) -> (Place, [Option<f32>; 2]) {
        let usual = self.usual.position(self.size, self.screen);
        let caught = [0, 1].map(|axis| {
            let (size, screen) = (self.size[axis], self.screen[axis]);
            let position = position[axis].clamp(0., (screen - size).max(0.));
            // The line, and what part of the element comes on it: 0 for its
            // left or top, 1 for its right or bottom.
            let mut lines = vec![
                (screen / 2., 0.5),
                (MARGINS[axis], 0.),
                (screen - MARGINS[axis], 1.),
                (0., 0.),
                (screen, 1.),
            ];
            let usual = usual[axis];
            lines.push(if usual + size / 2. < screen / 2. {
                (usual, 0.)
            } else {
                (usual + size, 1.)
            });
            for (start, length) in &self.others {
                let (start, end) = (start[axis], start[axis] + length[axis]);
                lines.extend([(start, 0.), (end, 1.), ((start + end) / 2., 0.5)]);
            }
            let caught = lines
                .into_iter()
                .map(|(line, part)| (line, line - part * size))
                .filter(|(_, to)| (0. ..=screen - size).contains(to))
                .map(|(line, to)| (line, to, (to - position).abs()))
                .filter(|(_, _, away)| *away <= reach)
                .min_by(|a, b| a.2.total_cmp(&b.2));
            caught.map_or((position, None), |(line, to, _)| (to, Some(line)))
        });
        let place = Place::nearest(caught.map(|(to, _)| to), self.size, self.screen);
        (place, caught.map(|(_, line)| line))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: [f32; 2] = [1920., 1080.];
    const DAMAGE: [f32; 2] = [270., 218.];
    const ACTION: [f32; 2] = [236., 92.];

    fn spot(from: Edge, gap: i32) -> Spot {
        Spot { from, gap }
    }

    fn dragged() -> Dragged {
        let layout = Layout::default();
        Dragged {
            size: DAMAGE,
            usual: layout.damage,
            others: vec![(layout.action.position(ACTION, SCREEN), ACTION)],
            screen: SCREEN,
        }
    }

    #[test]
    fn keeps_its_distance_to_the_edge_in_another_window() {
        let place = Layout::default().damage;
        assert_eq!(place.position(DAMAGE, SCREEN), [28., 842.]);
        assert_eq!(place.position(DAMAGE, [2580., 1200.]), [28., 962.]);
        let right = Place {
            x: spot(Edge::End, 28),
            ..place
        };
        assert_eq!(right.position(DAMAGE, SCREEN)[0], 1622.);
        assert_eq!(right.position(DAMAGE, [2580., 1080.])[0], 2282.);
    }

    #[test]
    fn the_chests_have_their_own_place_in_fights_once_moved() {
        let mut layout = Layout::default();
        layout.radar.x.gap = 100;
        assert_eq!(layout.place(Element::FightRadar), layout.radar);
        layout.place_mut(Element::FightRadar).x.gap = 300;
        layout.damage.x.gap = 50;
        assert_eq!((layout.radar.x.gap, layout.radar.y.gap), (100, 0));
        assert_eq!(layout.place(Element::FightRadar).x.gap, 300);
        // One scene leaves the others alone.
        layout.reset(Scene::Fight);
        assert_eq!(layout.place(Element::FightRadar), layout.radar);
        assert_eq!((layout.damage.x.gap, layout.radar.x.gap), (28, 100));
        layout.reset(Scene::Exploration);
        assert_eq!(layout, Layout::default());
    }

    #[test]
    fn never_leaves_the_screen() {
        let place = Place {
            x: spot(Edge::Start, 5000),
            y: spot(Edge::End, -300),
        };
        assert_eq!(place.position(DAMAGE, SCREEN), [1650., 862.]);
        assert_eq!(place.position(DAMAGE, [200., 100.]), [0., 0.]);
        let (place, _) = dragged().catch([-400., 5000.], 0.);
        assert_eq!(place.position(DAMAGE, SCREEN), [0., 862.]);
    }

    #[test]
    fn catches_edges_middle_and_the_other_element() {
        // The right margin, and the middle of the screen.
        let (place, lines) = dragged().catch([1615., 440.], 20.);
        assert_eq!(place.x, spot(Edge::End, 28));
        assert_eq!(place.y, spot(Edge::Middle, 0));
        assert_eq!(lines, [Some(1892.), Some(540.)]);
        // The bottom of the next action.
        let (place, lines) = dragged().catch([400., 715.], 20.);
        assert_eq!(place.y, spot(Edge::End, 142));
        assert_eq!(lines, [None, Some(938.)]);
    }

    #[test]
    fn stays_where_it_is_dropped_far_from_any_line() {
        let (place, lines) = dragged().catch([300., 200.], 20.);
        assert_eq!(place.position(DAMAGE, SCREEN), [300., 200.]);
        assert_eq!(lines, [None, None]);
        // Dropped again at the same place, nothing moves.
        let again = Place::nearest([300., 200.], DAMAGE, SCREEN);
        assert_eq!(again, place);
    }
}
