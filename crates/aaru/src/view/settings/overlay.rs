//! Settings of the overlay, scene by scene.

use super::{choices, setting, with_choices};
use crate::overlay::buffs::Ring;
use crate::overlay::layout::{Element as Part, Scene};
use crate::overlay::nearby::{Chests, RANGES, Shape};
use crate::view::*;

impl Stats {
    /// Whether the DPS is on display somewhere: it always is on the page for OBS.
    pub(in crate::view) fn shows_fights(&self) -> bool {
        self.settings.streaming.on || overlay::AVAILABLE && self.settings.overlay
    }

    /// OBS, then the elements of the overlay, sorted by scene. A scene is only a way to sort them:
    /// each one has its switch, for the game and for OBS, where the DPS is always on.
    pub(super) fn overlay(
        &self,
        model: &Model,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let elements = self.settings.streaming.on || overlay::AVAILABLE;
        v_flex()
            .gap_6()
            .child(self.streaming(cx))
            .when(elements, |this| {
                let rows = match self.placement.scene {
                    Scene::Exploration => vec![self.nearby_chests(cx).into_any_element()],
                    Scene::Fight => self.fight_scene(cx),
                    Scene::Wishes => self.wish_scene(cx),
                };
                this.child(div().h(px(1.)).bg(theme::border()))
                    .child(self.scene_choice(cx))
                    .child(self.placement(model, window, cx))
                    .children(rows)
            })
    }

    /// The choices of the DPS are the same over the game and in OBS: they stay without its switch
    /// when only OBS has it.
    fn fight_scene(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let text = self.text();
        #[cfg(target_os = "linux")]
        let detail = if self.settings.over_game() && overlay::linux::needs_restart() {
            text.overlay.restart
        } else {
            text.overlay.detail
        };
        #[cfg(not(target_os = "linux"))]
        let detail = text.overlay.detail;
        let mut choices = Vec::new();
        if self.shows_fights() {
            choices = self.fight_elements(cx);
        }
        let mut rows = Vec::new();
        if overlay::AVAILABLE {
            let switch = self.overlay_switch(cx).row(text.overlay.name, Some(detail));
            let switch = self.lit_row(Part::Damage, switch, cx);
            let under = if self.settings.overlay {
                std::mem::take(&mut choices)
            } else {
                Vec::new()
            };
            rows.push(with_choices(switch, under).into_any_element());
        }
        rows.extend(choices);
        rows.push(self.last_actions(cx));
        rows.push(self.active_buffs(cx).into_any_element());
        rows.push(self.chests_in_fights(cx));
        rows
    }

    fn fight_elements(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let text = self.text();
        let training = Toggle::new("overlay-training")
            .checked(self.settings.overlay_training)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.settings.overlay_training = *on;
                this.save();
                cx.notify();
            }));
        let training = training.row(text.overlay.training, Some(text.overlay.training_detail));
        let mut rows = Vec::new();
        if TRAINING {
            rows.push(self.lit_row(Part::Action, training, cx));
        }
        rows
    }

    fn last_actions(&self, cx: &mut Context<Self>) -> AnyElement {
        let text = self.text();
        let log = Toggle::new("overlay-log")
            .checked(self.settings.shows_actions(self.shows_fights()))
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.settings.overlay_actions = Some(*on);
                this.open_overlay(cx);
                this.save();
                cx.notify();
            }));
        let log = log.row(text.overlay.log, Some(text.overlay.log_detail));
        self.lit_row(Part::Log, log, cx)
    }

    fn active_buffs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let buffs = Toggle::new("overlay-buffs")
            .checked(self.settings.shows_buffs())
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.settings.overlay_buffs = Some(*on);
                this.open_overlay(cx);
                this.save();
                cx.notify();
            }));
        let anytime = Toggle::new("overlay-buffs-anytime")
            .checked(self.settings.overlay_buffs_anytime)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.settings.overlay_buffs_anytime = *on;
                this.save();
                cx.notify();
            }));
        let amounts = Toggle::new("overlay-buff-amounts")
            .checked(self.settings.overlay_buff_amounts)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.settings.overlay_buff_amounts = *on;
                this.save();
                cx.notify();
            }));
        let rings = [Ring::Element, Ring::Time]
            .into_iter()
            .zip(text.overlay.buff_rings);
        let rings = rings.map(|(ring, name)| {
            let chosen = self.settings.overlay_buff_ring == ring;
            chip(name, chosen).on_click(cx.listener(move |this, _, _, cx| {
                this.settings.overlay_buff_ring = ring;
                this.save();
                cx.notify();
            }))
        });
        let rings = choices("buff-ring", rings.collect());
        let mut rows = Vec::new();
        if self.settings.shows_buffs() {
            rows = vec![
                anytime
                    .row(
                        text.overlay.buffs_anytime,
                        Some(text.overlay.buffs_anytime_detail),
                    )
                    .into_any_element(),
                amounts
                    .row(
                        text.overlay.buff_amounts,
                        Some(text.overlay.buff_amounts_detail),
                    )
                    .into_any_element(),
                setting(
                    text.overlay.buff_ring,
                    Some(text.overlay.buff_ring_detail),
                    div().flex_shrink_0().child(rings),
                )
                .into_any_element(),
            ];
        }
        let buffs = buffs.row(text.overlay.buffs, Some(text.overlay.buffs_detail));
        with_choices(self.lit_row(Part::Buffs, buffs, cx), rows)
    }

    fn wish_scene(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let text = self.text().overlay;
        let pity = Toggle::new("overlay-pity")
            .checked(self.settings.shows_pity())
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.settings.overlay_pity = Some(*on);
                this.open_overlay(cx);
                this.save();
                cx.notify();
            }));
        let radiance = Toggle::new("overlay-radiance")
            .checked(self.settings.shows_radiance())
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.settings.overlay_radiance = Some(*on);
                this.open_overlay(cx);
                this.save();
                cx.notify();
            }));
        let radiance = radiance.row(self.text().wishes.radiance, Some(text.radiance_detail));
        let pity = pity.row(text.pity, Some(text.pity_detail));
        let open = Button::new("open-wishes")
            .framed()
            .label(text.open_wishes)
            .on_click(cx.listener(|this, _, window, cx| this.go(Page::Wishes, window, cx)));
        let history = setting(text.wish_history, Some(text.wish_history_detail), open);
        vec![
            self.lit_row(Part::Pity, pity, cx),
            radiance.into_any_element(),
            history.into_any_element(),
        ]
    }

    fn map_choice(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let text = self.text();
        let map = Toggle::new("overlay-map")
            .checked(self.settings.overlay_map)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.settings.overlay_map = *on;
                this.save();
                cx.notify();
            }));
        let choice = || map.row(text.overlay.map, Some(text.overlay.map_detail));
        self.settings.images.then(choice)
    }

    fn nearby_chests(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text().overlay;
        let chosen = self.settings.overlay_chests;
        let shapes = Shape::ALL.map(|shape| {
            chip(text.shape(shape), chosen.shape == shape).on_click(cx.listener(
                move |this, _, _, cx| this.edit_chests(|chests| chests.shape = shape, cx),
            ))
        });
        let ranges = RANGES.map(|range| {
            chip(format!("{range} m"), chosen.range == range).on_click(cx.listener(
                move |this, _, _, cx| this.edit_chests(|chests| chests.range = range, cx),
            ))
        });
        let map = self.map_choice(cx);
        let switch = self.chests_switch(cx);
        let choice = |title, detail, control| {
            setting(title, Some(detail), div().flex_shrink_0().child(control))
        };
        let mut rows = Vec::new();
        if chosen.on {
            rows = vec![
                choice(
                    text.chests_shape,
                    text.chests_shape_detail,
                    choices("chests-shape", shapes.into()),
                )
                .into_any_element(),
                choice(
                    text.chests_range,
                    text.chests_range_detail,
                    choices("chests-range", ranges.into()),
                )
                .into_any_element(),
            ];
            rows.extend(map.map(IntoElement::into_any_element));
        }
        let switch = switch.row(text.chests, Some(text.chests_detail));
        with_choices(self.lit_row(Part::Radar, switch, cx), rows)
    }

    /// Another place, but the same choices as out of the fights, where they have to be on.
    fn chests_in_fights(&self, cx: &mut Context<Self>) -> AnyElement {
        let text = self.text().overlay;
        let chosen = self.settings.overlay_chests;
        let switch = Toggle::new("chests-in-fights")
            .checked(chosen.on && chosen.in_fights)
            .disabled(!chosen.on)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                let on = *on;
                this.edit_chests(|chests| chests.in_fights = on, cx);
            }));
        let detail = if chosen.on {
            text.chests_in_fights_detail
        } else {
            text.chests_off
        };
        let switch = switch.row(text.chests_in_fights, Some(detail));
        self.lit_row(Part::FightRadar, switch, cx)
    }

    fn edit_chests(&mut self, edit: impl FnOnce(&mut Chests), cx: &mut Context<Self>) {
        edit(&mut self.settings.overlay_chests);
        self.save();
        cx.notify();
    }
}
