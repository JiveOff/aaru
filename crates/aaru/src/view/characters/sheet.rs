//! The page of a character.

use aaru_core::account::gear::Stat;
use aaru_core::account::roster::{Artifact, Character, Roster};
use aaru_core::account::{gear, roster};
use aaru_core::combat::endgame;
use aaru_core::combat::history::Summary;
use aaru_core::combat::origins::Origin;
use aaru_core::wishes::{server_time, timezone};

use super::MARGIN;
use super::list::affinity;
use crate::view::overview::mode_logo;
use crate::view::*;

const HERO_HEIGHT: f32 = 430.;

const ART: (f32, f32) = (1400., 700.);

const ART_SLIDE: f32 = 48.;

const SHOWN_FIGHTS: usize = 12;

/// Room for four faces.
const FIGHT_TEAM: f32 = 88.;

/// Height of the one line that names the enemies.
const ENEMY_LINE: f32 = 22.;

const LEVEL_CAPS: [u32; 7] = [20, 40, 50, 60, 70, 80, 90];

impl Stats {
    pub(super) fn sheet(
        &self,
        model: &Model,
        c: &Character,
        wide: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let blocks = self.sheet_blocks();
        // One scroll position per character: new details open at the top.
        let id = if c.lent { "lent-sheet" } else { "sheet" };
        div().id((id, c.avatar)).size_full().child(
            v_flex()
                .size_full()
                .child(self.hero(c, model.uid))
                .child(rise(blocks.step(2), self.path(c)))
                .child(rise(blocks.step(3), self.stats(c)))
                // Nothing to raise on a character that goes back.
                .when(!c.lent, |this| {
                    this.child(rise(blocks.step(4), self.goal_editor(model, c, cx)))
                })
                .child(self.equipment(&model.roster, c, wide))
                .when(!c.lent, |this| {
                    this.child(rise(blocks.step(7), self.recent_fights(model, c, wide, cx)))
                })
                .children(
                    self.skills(model, c, cx)
                        .map(|skills| rise(blocks.step(8), skills)),
                )
                .overflow_y_scrollbar(),
        )
    }

    fn hero(&self, c: &Character, uid: Option<u64>) -> impl IntoElement {
        let text = self.text();
        let stars = gear::avatar_stars(c.avatar).unwrap_or_default();
        let cap = LEVEL_CAPS.get(c.ascension as usize).copied();
        let cap = cap.unwrap_or(c.level).max(c.level);
        let level = if cap > c.level {
            format!("{} {} / {cap}", text.full_level, c.level)
        } else {
            format!("{} {}", text.full_level, c.level)
        };
        let mut facts = vec![
            level,
            if c.lent {
                text.characters.trial.to_owned()
            } else {
                format!("{} {}", text.characters.friendship, c.friendship)
            },
        ];
        // The date of one that is lent may be made up.
        let born = c.born.filter(|_| !c.lent).zip(uid);
        let born = born.and_then(|(born, uid)| server_time(born * 1000, timezone(uid)));
        facts.extend(born.map(|born| text.obtained(born.date())));
        self.banner(
            picture("splash", c.avatar),
            stars,
            self.names.avatar(c.avatar),
            affinity(c),
            facts,
        )
    }

    pub(in crate::view) fn banner(
        &self,
        artwork: Arriving,
        stars: u64,
        title: String,
        element: Option<Affinity>,
        facts: Vec<String>,
    ) -> impl IntoElement + use<> {
        let text = self.text();
        let shade = theme::background();
        let (art, name) = (self.sheet_blocks().step(0), self.sheet_blocks().step(1));
        div()
            .relative()
            .w_full()
            .h(px(HERO_HEIGHT))
            .flex_shrink_0()
            .overflow_hidden()
            .child(
                artwork
                    .absolute()
                    .top(px(-42.))
                    .left(relative(0.66))
                    .ml(px(-ART.0 / 2. + (1. - art) * ART_SLIDE))
                    .opacity(art)
                    .w(px(ART.0))
                    .h(px(ART.1)),
            )
            // The artwork fades into the page, and the name stays readable.
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .h_full()
                    .w(relative(0.52))
                    .bg(linear_gradient(
                        90.,
                        linear_color_stop(shade, 0.12),
                        linear_color_stop(shade.opacity(0.), 1.),
                    )),
            )
            .child(
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .w_full()
                    .h(px(210.))
                    .bg(linear_gradient(
                        0.,
                        linear_color_stop(shade, 0.),
                        linear_color_stop(shade.opacity(0.), 1.),
                    )),
            )
            .child(
                v_flex()
                    .absolute()
                    .left(px(MARGIN))
                    .bottom(px(34. - (1. - name) * 14.))
                    .opacity(name)
                    .child(
                        div()
                            .text_size(px(20.))
                            .line_height(px(26.))
                            .text_color(theme::yellow())
                            .child("★".repeat(stars as usize)),
                    )
                    .child(
                        div()
                            .text_size(px(44.))
                            .line_height(px(50.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .child(
                        h_flex()
                            .mt(px(10.))
                            .gap(px(14.))
                            .text_color(theme::secondary())
                            .children(element.map(|a| {
                                h_flex()
                                    .gap(px(6.))
                                    .child(element_icon(a, 18.))
                                    .child(text.element(a))
                            }))
                            .children(facts),
                    ),
            )
    }

    fn path(&self, c: &Character) -> impl IntoElement {
        let text = self.text();
        let color = tint(c);
        let constellations = (0..6).flat_map(|i| {
            let unlocked = i < c.constellations;
            let line = if unlocked { color } else { theme::border() };
            let link = (i > 0).then(|| {
                div()
                    .h(px(1.))
                    .flex_1()
                    .max_w(px(44.))
                    .bg(line)
                    .into_any_element()
            });
            let node = h_flex()
                .size(px(44.))
                .flex_shrink_0()
                .justify_center()
                .rounded_full()
                .border_1()
                .border_color(line)
                .bg(theme::raised())
                .child(
                    picture("constellations", format!("{}_{i}", c.depot))
                        .size(px(26.))
                        .when(!unlocked, |this| this.opacity(0.28)),
                )
                .into_any_element();
            link.into_iter().chain([node])
        });
        let kinds = [Origin::Attack, Origin::Skill, Origin::Burst];
        let talents = c
            .talents
            .iter()
            .zip(kinds)
            .enumerate()
            .map(|(i, (level, kind))| {
                h_flex()
                    .gap(px(9.))
                    .child(picture("skills", format!("{}_{i}", c.depot)).size(px(34.)))
                    .child(
                        v_flex()
                            .child(
                                div()
                                    .text_size(px(17.))
                                    .line_height(px(20.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    // Above 10, a constellation is helping.
                                    .when(*level > 10, |this| this.text_color(color))
                                    .child(level.to_string()),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .line_height(px(15.))
                                    .text_color(theme::muted())
                                    .child(text.origin(kind)),
                            ),
                    )
            });
        h_flex()
            .h(px(64.))
            .flex_shrink_0()
            .px(px(MARGIN))
            .gap_6()
            .child(h_flex().flex_1().min_w_0().children(constellations))
            .child(h_flex().flex_shrink_0().gap(px(22.)).children(talents))
    }

    pub(super) fn stats(&self, c: &Character) -> impl IntoElement {
        let text = self.text();
        let whole = |label: &'static str, total, base| {
            let (total, base) = (c.stat(total), c.stat(base));
            (
                label.to_owned(),
                text.number(total.into()),
                Some(format!("+{}", text.number((total - base).into()))),
            )
        };
        let ratio = |label: &'static str, id| (label.to_owned(), text.precise(c.stat(id)), None);
        // The highest bonus; when tied, the one of their own element.
        let (element, id) = roster::DAMAGE_BONUSES
            .into_iter()
            .max_by(|a, b| {
                let own = |x: &(Affinity, u32)| Some(x.0) == affinity(c);
                c.stat(a.1)
                    .total_cmp(&c.stat(b.1))
                    .then(own(a).cmp(&own(b)))
            })
            .expect("the list is not empty");
        let last = if c.stat(roster::HEALING) > c.stat(id) {
            ratio(text.stats.healing, roster::HEALING)
        } else {
            (text.element_bonus(element), text.precise(c.stat(id)), None)
        };
        let cells = [
            whole(text.stats.hp, roster::MAX_HP, roster::BASE_HP),
            whole(text.stats.atk, roster::ATTACK, roster::BASE_ATTACK),
            whole(text.stats.def, roster::DEFENSE, roster::BASE_DEFENSE),
            (
                text.stats.mastery.to_owned(),
                text.number(c.stat(roster::ELEMENTAL_MASTERY).into()),
                None,
            ),
            ratio(text.stats.crit_rate, roster::CRIT_RATE),
            ratio(text.stats.crit_damage, roster::CRIT_DAMAGE),
            ratio(text.stats.recharge, roster::ENERGY_RECHARGE),
            last,
        ];
        div()
            .grid()
            .grid_cols(4)
            .flex_shrink_0()
            .mt(px(22.))
            .mx(px(MARGIN))
            .border_t_1()
            .border_color(theme::border())
            .children(cells.map(|(label, value, bonus)| {
                v_flex()
                    .py(px(13.))
                    .border_b_1()
                    .border_color(theme::border())
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(theme::muted())
                            .child(label),
                    )
                    .child(
                        h_flex()
                            .items_baseline()
                            .gap(px(7.))
                            .child(
                                div()
                                    .text_size(px(20.))
                                    .line_height(px(28.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(value),
                            )
                            .children(bonus.map(|bonus| {
                                div()
                                    .text_size(px(12.))
                                    .text_color(theme::green())
                                    .child(bonus)
                            })),
                    )
            }))
    }

    fn equipment(&self, roster: &Roster, c: &Character, wide: bool) -> impl IntoElement {
        let text = self.text();
        let sets: Vec<String> = roster
            .sets(c)
            .into_iter()
            .map(|(set, count)| {
                format!(
                    "{} ×{}",
                    self.names.set(set),
                    if count >= 4 { 4 } else { 2 }
                )
            })
            .collect();
        let artifacts = roster.artifacts(c).into_iter().enumerate();
        let blocks = self.sheet_blocks();
        v_flex()
            .flex_shrink_0()
            .child(rise(
                blocks.step(4),
                heading(text.characters.equipment, sets.join(" · ")),
            ))
            .child(
                div()
                    .grid()
                    .grid_cols(if wide { 6 } else { 3 })
                    .gap(px(10.))
                    .px(px(MARGIN))
                    .child(rise(blocks.step(4), self.weapon(roster, c)).min_w_0())
                    .children(artifacts.map(|(slot, artifact)| {
                        rise(blocks.step(5 + slot), self.artifact(slot, artifact)).min_w_0()
                    })),
            )
    }

    fn weapon(&self, roster: &Roster, c: &Character) -> AnyElement {
        let text = self.text();
        let Some(weapon) = roster.weapon(c) else {
            return empty_card(text.characters.no_weapon);
        };
        let stats = gear::weapon(weapon.id)
            .map(|kind| kind.stats(weapon.level, weapon.ascension))
            .unwrap_or_default();
        let attack = stats.first().map(|(stat, value)| text.stat(*stat, *value));
        self.gear_card(
            picture("weapons", weapon.id),
            format!("R{} · {}", weapon.refinement, weapon.level),
            attack.unwrap_or_default(),
            self.names.weapon(weapon.id),
            stats.into_iter().skip(1).map(|(s, value)| (s, value, true)),
        )
    }

    fn artifact(&self, slot: usize, artifact: Option<&Artifact>) -> AnyElement {
        let text = self.text();
        let found = artifact.and_then(|a| Some((a, gear::artifact(a.id)?)));
        let Some((artifact, kind)) = found else {
            return empty_card(text.characters.empty_slots[slot]);
        };
        let main = gear::main_stat(artifact.main, kind.stars, artifact.level);
        let subs = gear::sub_stats(&artifact.subs).into_iter();
        let subs = subs.map(|s| (s.stat, s.value, true));
        let inactive = artifact.inactive();
        let inactive = inactive.map(|(s, _)| (s.stat, s.value, false));
        self.gear_card(
            picture("artifacts", format!("{}_{}", kind.set, kind.slot)),
            format!("+{}", artifact.level.saturating_sub(1)),
            main.map(|(stat, value)| text.stat(stat, value))
                .unwrap_or_default(),
            main.map(|(stat, _)| text.stat_name(stat))
                .unwrap_or_default(),
            subs.chain(inactive),
        )
    }

    fn gear_card(
        &self,
        image: Arriving,
        level: String,
        value: String,
        label: String,
        // False for a substat not unlocked yet. No room for its level.
        stats: impl Iterator<Item = (Stat, f32, bool)>,
    ) -> AnyElement {
        let text = self.text();
        let lines = stats.map(|(stat, value, active)| {
            let crit = active && matches!(stat, Stat::Critical | Stat::CriticalHurt);
            h_flex()
                .justify_between()
                .gap_1()
                .line_height(px(21.))
                .when(!active, |this| this.opacity(INACTIVE))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_color(theme::muted())
                        .child(text.stat_name(stat)),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(if crit {
                            theme::yellow()
                        } else {
                            theme::secondary()
                        })
                        .child(text.stat(stat, value)),
                )
        });
        card()
            .bg(theme::raised())
            .child(
                h_flex()
                    .h(px(66.))
                    .items_start()
                    .justify_between()
                    .child(image.size(px(64.)).mt(px(-4.)).ml(px(-4.)))
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(theme::muted())
                            .child(level),
                    ),
            )
            .child(
                div()
                    .mt(px(6.))
                    .text_size(px(19.))
                    .line_height(px(26.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(value),
            )
            .child(
                div()
                    .truncate()
                    .text_size(px(12.))
                    .text_color(theme::muted())
                    .child(label),
            )
            .child(
                v_flex()
                    .mt(px(9.))
                    .pt(px(9.))
                    .border_t_1()
                    .border_color(theme::border())
                    .text_size(px(12.))
                    .children(lines),
            )
            .into_any_element()
    }

    /// Not `wide`: without the bar, which repeats the percentage, nor the critical hits,
    /// so that the enemies keep their place.
    fn recent_fights(
        &self,
        model: &Model,
        c: &Character,
        wide: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let text = self.text();
        let color = tint(c);
        let fights: Vec<_> = model
            .listed()
            // Lent by the game: same name, but not the player's.
            .filter(|f| !f.lent.contains(&c.avatar))
            .filter(|f| self.tally(f).part(c.avatar).is_some())
            .take(SHOWN_FIGHTS)
            .collect();
        let rows = fights.iter().filter_map(|fight| {
            let tally = self.tally(fight);
            let part = tally.part(c.avatar)?;
            let at = fight.at;
            let enemies = self.enemy_names(fight);
            let others = fight.characters.iter().map(|p| portrait(p.avatar, 20.));
            Some(
                fight_row(press(("recent", at as u64), enemies.clone()))
                    .hover(|style| style.bg(theme::hover()))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.go(Page::Past(at), window, cx);
                    }))
                    .child(
                        div()
                            .w(px(96.))
                            .flex_shrink_0()
                            .text_color(theme::muted())
                            .child(clock(at, "%d/%m  %H:%M")),
                    )
                    .child(self.against(model, fight, enemies))
                    .child(
                        h_flex()
                            .w(px(FIGHT_TEAM))
                            .flex_shrink_0()
                            .gap(px(2.))
                            .children(others),
                    )
                    .when(wide, |this| {
                        this.child(bar((part.damage / tally.total.max(1.0)) as f32, color))
                    })
                    .child(cell(80.).child(text.number(part.damage)))
                    .child(cell(64.).child(text.number(part.damage / tally.seconds.max(1.0))))
                    .child(cell(56.).child(text.percent(part.damage / tally.total.max(1.0))))
                    .when(wide, |this| {
                        let crits = part.crits as f64 / part.hits.max(1) as f64;
                        this.child(cell(72.).child(text.percent(crits)))
                    })
                    .child(cell(80.).child(text.number(part.best.into()))),
            )
        });
        v_flex()
            .pb_8()
            .child(heading(text.characters.recent_fights, String::new()))
            .map(|this| {
                if fights.is_empty() {
                    return this.child(
                        div()
                            .px(px(MARGIN))
                            .text_color(theme::muted())
                            .child(text.characters.no_recent_fights),
                    );
                }
                this.child(
                    fight_row(h_flex())
                        .text_size(px(11.))
                        .text_color(theme::muted())
                        .child(div().w(px(96.)).flex_shrink_0().child(text.when))
                        .child(div().flex_1().min_w_0().child(text.enemies))
                        .child(div().w(px(FIGHT_TEAM)).flex_shrink_0().child(text.team))
                        .when(wide, |this| this.child(div().flex_1().child(text.share)))
                        .child(cell(80.).child(text.damage))
                        .child(cell(64.).child(text.dps))
                        .child(cell(56.))
                        .when(wide, |this| this.child(cell(72.).child(text.crits)))
                        .child(cell(80.).child(text.best)),
                )
                .children(rows)
            })
    }

    /// The pictures always fit. Then the name, and the mode only if it fits whole: it
    /// goes to a second line, which is cut, and stays in the tooltip.
    fn against(&self, model: &Model, fight: &Summary, enemies: String) -> impl IntoElement {
        let logo = fight.endgame.and_then(mode_logo);
        let names = endgame::texts(self.settings.language);
        let mode = fight.endgame.map(|at| match names.detail(&at) {
            Some(detail) => format!("{} · {detail}", names.title(&at)),
            None => names.title(&at),
        });
        let stage = fight
            .stage
            .and_then(|id| model.stages.name(id, self.settings.language));
        let tip: Vec<String> = [Some(enemies.clone()), mode, stage.map(|s| s.to_string())]
            .into_iter()
            .flatten()
            .collect();
        let tip = SharedString::from(tip.join("\n"));
        h_flex()
            .id(("against", fight.at as u64))
            .flex_1()
            .min_w_0()
            .gap_2()
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .child(enemy_icons(&fight.enemies))
            .children(logo.map(|logo| logo.size(px(20.)).flex_shrink_0()))
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .h(px(ENEMY_LINE))
                    .line_height(px(ENEMY_LINE))
                    .content_start()
                    .flex_wrap()
                    .items_start()
                    .overflow_hidden()
                    .gap_x_2()
                    .child(div().max_w_full().truncate().child(enemies))
                    .children(self.mode_tag(fight)),
            )
    }
}

pub(in crate::view) fn trial_tag(label: &'static str) -> Div {
    div()
        .flex_shrink_0()
        .px(px(7.))
        .py(px(1.))
        .rounded_full()
        .border_1()
        .border_color(theme::yellow().opacity(0.5))
        .text_size(px(11.))
        .text_color(theme::yellow())
        .child(label)
}

pub(in crate::view) fn tint(c: &Character) -> Hsla {
    affinity(c).map_or_else(theme::muted, theme::element)
}

pub(in crate::view) fn heading(title: &'static str, detail: String) -> impl IntoElement {
    h_flex()
        .flex_shrink_0()
        .gap(px(10.))
        .px(px(MARGIN))
        .pt(px(30.))
        .pb(px(12.))
        .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
        .child(div().text_color(theme::muted()).child(detail))
}

fn card() -> Div {
    v_flex()
        .h_full()
        .min_w_0()
        .p_3()
        .rounded(px(8.))
        .border_1()
        .border_color(theme::border())
}

fn empty_card(label: &'static str) -> AnyElement {
    card()
        .min_h(px(120.))
        .border_dashed()
        .items_center()
        .justify_center()
        .text_size(px(12.))
        .text_color(theme::muted())
        .child(label)
        .into_any_element()
}

fn fight_row<T: Styled>(row: T) -> T {
    row.h(px(38.))
        .flex_shrink_0()
        .mx(px(MARGIN - 12.))
        .px_3()
        .gap_3()
        .rounded(px(6.))
}
