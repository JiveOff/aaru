//! Made-up content, for the settings and the first launch.

use aaru_core::combat::training::{Rotation, Verdict};
use aaru_core::combat::{Element as Affinity, training};
use aaru_core::names::Names;
use chrono::Local;
use gpui_kit::*;

use super::buffs::{Buffs, Ring};
use super::content::{Damage, Display, Log, Member, Moment, Played, Training, color, toughest};
use super::drawing::{Drawing, Ui};
use super::guide::Lead;
use super::layout::{Element as Part, Layout, Scene};
use super::motion::Motion;
use super::nearby::{Chests, Nearby, Shape};
use super::node::{Node, div};
use super::pity::Pity;
use super::{ACTION, Keys, LOG, SHOWN_AFTER, SHOWN_BEFORE, nearby};
use crate::engine::Model;
use crate::settings::Settings;
use crate::text::Text;
use crate::theme;

/// Length of the made-up fight, in seconds.
const DEMO_SECONDS: i64 = 29;

/// Team of the made-up fight: avatar, element and DPS.
pub const DEMO: [(u64, Affinity, f64); 4] = [
    (10000106, Affinity::Pyro, 61_200.),
    (10000107, Affinity::Cryo, 14_900.),
    (10000103, Affinity::Geo, 11_800.),
    (10000032, Affinity::Pyro, 8_500.),
];

/// Their actions.
const DEMO_WORDS: [&[&str]; 4] = [
    &["Q", "N2C", "3N1D"],
    &["E", "Q"],
    &["E", "Q", "N1"],
    &["E", "N2"],
];

/// The overlay as the settings show it, on a small screen.
pub struct Preview {
    pub(super) text: &'static Text,
    pub(super) display: Display,
    pub(super) motion: Motion,
}

impl Preview {
    /// Made-up numbers, for the current team and the rotation chosen.
    pub fn new(model: &Model, settings: &Settings, names: &Names) -> Self {
        let text = Text::of(settings.language);
        let rotation = settings.rotation.as_deref().and_then(training::by_id);
        let rotation = rotation.or_else(|| training::all().first());
        let mut team = model.combat.team_avatars();
        if team.is_empty() {
            team = match rotation {
                Some(rotation) => rotation.team.clone(),
                None => DEMO.map(|(avatar, ..)| avatar).to_vec(),
            };
        }
        let turns = team.iter().zip(DEMO_WORDS).enumerate();
        let turns = turns.map(|(index, (avatar, words))| Played {
            avatar: *avatar,
            name: names.avatar(*avatar),
            color: color(model, *avatar),
            words: words.iter().map(|word| (*word).into()).collect(),
            index,
            current: index + 1 == team.len(),
        });
        let log = Log::fitting(turns.collect());
        let team = team.iter().zip([61_200., 14_900., 11_800., 8_500.]);
        let team: Vec<_> = team
            .map(|(avatar, dps)| Member {
                avatar: *avatar,
                color: color(model, *avatar),
                dps,
                damage: dps * DEMO_SECONDS as f64,
            })
            .collect();
        let mut motion = Motion::default();
        motion.bars.approach(&team, 1.);
        // On the page for OBS, they are always there.
        let fights = settings.overlay || settings.streaming.on;
        let steps = rotation.map(Rotation::steps).unwrap_or_default();
        let lead = Lead::new(model, settings, Local::now().timestamp_millis());
        let mut steps = steps.into_iter();
        let past: Vec<_> = steps.by_ref().take(SHOWN_BEFORE).collect();
        let now = steps.next().filter(|_| fights && settings.overlay_training);
        Self {
            text,
            display: Display {
                damage: fights.then(|| Damage {
                    live: true,
                    seconds: DEMO_SECONDS,
                    dps: team.iter().map(|m| m.dps).sum(),
                    total: team.iter().map(|m| m.damage).sum(),
                    enemy: model.combat.fights.back().and_then(toughest),
                    team,
                }),
                log: settings.shows_actions(fights).then_some(log),
                buffs: settings.shows_buffs().then(|| {
                    Buffs::example(
                        text,
                        settings.overlay_buff_amounts,
                        settings.overlay_buff_ring,
                    )
                }),
                training: now.map(|now| Training {
                    past: past.into_iter().map(|s| (s, Verdict::Good)).collect(),
                    now,
                    moment: Moment::Soon(8, 0.6),
                    switch: None,
                    next: steps.take(SHOWN_AFTER).collect(),
                }),
                nearby: match &lead {
                    Some(_) => Nearby::of_route(model, settings),
                    None => Nearby::example(settings),
                },
                lead,
                pity: Pity::example().wanted(settings),
                in_fight: false,
            },
            motion,
        }
    }

    /// The elements of a scene of the settings.
    pub fn of_scene(scene: Scene, model: &Model, settings: &Settings, names: &Names) -> Self {
        let in_fights = settings.overlay_chests.in_fights;
        let preview = Self::new(model, settings, names);
        let mut preview = preview.keep(|part| match part {
            Part::Radar if scene == Scene::Fight => in_fights,
            part => scene.elements().contains(&part),
        });
        preview.display.in_fight = scene == Scene::Fight;
        preview
    }

    /// A made-up fight that goes on, for someone who has not played yet.
    pub fn fighting(text: &'static Text, names: &Names, time: f32) -> Self {
        let team = |time: f32| {
            let members = DEMO.into_iter().enumerate();
            let members = members.map(|(i, (avatar, element, dps))| {
                let dps = dps * f64::from(1. + 0.09 * (time * 1.3 + i as f32 * 2.).sin());
                Member {
                    avatar,
                    color: theme::element(element),
                    dps,
                    damage: dps * (DEMO_SECONDS as f64 + f64::from(time)),
                }
            });
            members.collect::<Vec<_>>()
        };
        // The bars slide, but the numbers have to be readable.
        let mut motion = Motion::default();
        motion.bars.approach(&team(time), 1.);
        let team = team((time * 3.).floor() / 3.);
        let turns = DEMO.into_iter().zip(DEMO_WORDS).enumerate();
        let turns = turns.map(|(index, ((avatar, element, _), words))| Played {
            avatar,
            name: names.avatar(avatar),
            color: theme::element(element),
            words: words.iter().map(|word| (*word).into()).collect(),
            index,
            current: index + 1 == DEMO.len(),
        });
        Self {
            text,
            display: Display {
                damage: Some(Damage {
                    live: true,
                    seconds: DEMO_SECONDS + time as i64,
                    dps: team.iter().map(|m| m.dps).sum(),
                    total: team.iter().map(|m| m.damage).sum(),
                    enemy: None,
                    team,
                }),
                log: Some(Log::fitting(turns.collect())),
                buffs: Some(Buffs::example(text, false, Ring::Element).after(time)),
                ..Display::default()
            },
            motion,
        }
    }

    /// Without its other elements.
    pub fn only(self, part: Part) -> Self {
        self.keep(|other| other == part)
    }

    /// The nearby chests and the guide count as `Part::Radar`.
    fn keep(self, wanted: impl Fn(Part) -> bool) -> Self {
        let all = self.display;
        Self {
            display: Display {
                damage: all.damage.filter(|_| wanted(Part::Damage)),
                log: all.log.filter(|_| wanted(Part::Log)),
                buffs: all.buffs.filter(|_| wanted(Part::Buffs)),
                training: all.training.filter(|_| wanted(Part::Action)),
                nearby: all.nearby.filter(|_| wanted(Part::Radar)),
                lead: all.lead.filter(|_| wanted(Part::Radar)),
                pity: all.pity.filter(|_| wanted(Part::Pity)),
                in_fight: all.in_fight,
            },
            ..self
        }
    }

    /// The nearby chests alone, around a made-up player.
    pub fn exploring(settings: &Settings, shape: Shape) -> Self {
        let settings = Settings {
            language: settings.language,
            images: settings.images,
            overlay_chests: Chests {
                on: true,
                shape,
                ..Chests::default()
            },
            ..Settings::default()
        };
        Self {
            text: Text::of(settings.language),
            display: Display {
                nearby: Nearby::example(&settings),
                ..Display::default()
            },
            motion: Motion::default(),
        }
    }

    /// The pity and the count of Radiance, or one of them, over a wish screen.
    pub fn wishing(text: &'static Text, [pity, radiance]: [bool; 2]) -> Self {
        let settings = Settings {
            overlay_pity: Some(pity),
            overlay_radiance: Some(radiance),
            ..Settings::default()
        };
        Self {
            text,
            display: Display {
                pity: Pity::example().wanted(&settings),
                ..Display::default()
            },
            motion: Motion::default(),
        }
    }

    /// Its size, if it is on display.
    pub fn size(&self, part: Part) -> Option<[f32; 2]> {
        let display = &self.display;
        match part {
            Part::Damage => display.damage.as_ref().map(Damage::size),
            Part::Action => display.training.is_some().then_some(ACTION),
            Part::Log => display.log.is_some().then_some(LOG),
            Part::Buffs => display.buffs.as_ref().map(Buffs::size),
            Part::Pity => display.pity.as_ref().map(Pity::size),
            Part::Radar | Part::FightRadar => {
                if let Some(lead) = &display.lead {
                    return Some(lead.size());
                }
                let radar = display.nearby.as_ref().filter(|n| n.shape.has_radar());
                radar.is_some().then_some(nearby::RADAR)
            }
        }
    }

    /// Where its elements go.
    pub fn arranged(&self, layout: Layout) -> Layout {
        self.display.arranged(layout)
    }

    /// `layout`: as from `arranged`. `scale`: of a screen of this size, usually `FULL_SIZE`.
    pub fn draw(&self, layout: Layout, screen: [f32; 2], scale: f32) -> Node {
        let ui = Ui { scale, density: 1. };
        let drawing = Drawing {
            text: self.text,
            keys: Keys::default(),
            motion: &self.motion,
            layout,
            radar: [layout.radar; 2],
            crossed: 0.,
            ui,
            screen,
        };
        // As far as chosen, without the zoom.
        let span = self.display.nearby.as_ref().map(|nearby| nearby.range);
        div()
            .absolute()
            .inset_0()
            .text_color(theme::text())
            .text_size(ui.px(13.))
            .children(drawing.elements(&self.display, None, span))
    }
}
