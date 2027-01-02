//! Overview: player, team, last fight, nearly finished achievements.

use std::borrow::Cow;

use aaru_core::account::achievements::{Achievement, TABLE};
use aaru_core::account::gear;
use aaru_core::account::roster;
use aaru_core::combat::endgame::{self, Endgame, MODES, WONDERLAND_KEY};
use aaru_core::combat::history::{self, Summary};

use crate::arrival::Arriving;
use crate::assets::{LOGO_LINE, STAGES, has_image, is_coming};

use super::characters::tint;
use super::characters::trial_tag;
use super::*;

const MARGIN: f32 = 32.;
/// The logo in the background, partly outside the window: by how much of its size
/// on the right and at the bottom.
pub(super) const LOGO_SIZE: f32 = 720.;
pub(super) const LOGO_OUT: (f32, f32) = (0.3, 0.1);
pub(super) const LOGO_LIGHT: f32 = 0.06;
const TEAM_HEIGHT: f32 = 340.;
const TEAM_SIZE: usize = 4;
const EARLIER: usize = 4;
const ALMOST: usize = 3;
/// Window for the "right now" DPS.
const RECENT_MS: i64 = 5000;

/// Then the page has no logo either.
pub(super) fn nothing_to_show(model: &Model) -> bool {
    model.roster.characters.is_empty() && model.history.is_empty()
}

impl Stats {
    pub(super) fn overview(&self, model: &Model, cx: &mut Context<Self>) -> AnyElement {
        if nothing_to_show(model) {
            return self.nothing_yet(IconName::House, self.text().characters.empty);
        }
        let now = Local::now().timestamp_millis();
        let live = model.live_fight();
        let mut fights = model.listed();
        let last = fights.next();
        let last = last.as_deref();
        let earlier: Vec<_> = fights.take(EARLIER).collect();
        let blocks = self.blocks();
        let top = if self.has_notice_line(model) {
            21.
        } else {
            16.
        };
        let recent = live.map(|f| f.tally(model.count).recent_dps(now, RECENT_MS));
        div()
            .relative()
            .size_full()
            .overflow_hidden()
            // It may still be on its way, see `Stats::flight`.
            .when(!self.flying(), |this| {
                this.child(
                    svg()
                        .path(LOGO_LINE)
                        .absolute()
                        .right(px(-LOGO_SIZE * LOGO_OUT.0))
                        .bottom(px(-LOGO_SIZE * LOGO_OUT.1))
                        .size(px(LOGO_SIZE))
                        .text_color(theme::text().opacity(LOGO_LIGHT)),
                )
            })
            .child(
                v_flex()
                    .relative()
                    .size_full()
                    .px(px(MARGIN))
                    .pt(px(top))
                    .pb_8()
                    .child(slide(blocks.step(0), self.greeting(model, cx)))
                    .children(
                        self.reminders(model, cx)
                            .map(|rows| slide(blocks.step(1), rows)),
                    )
                    .map(|this| match model.combat.endgame {
                        // The lone character of the waiting room tells nothing.
                        Some(Endgame::Stygian(None)) => this.child(self.stygian_lobby(model)),
                        Some(at) => this
                            .child(slide(blocks.step(1), self.challenge(model, at)))
                            .child(self.team(model, cx)),
                        None => this.child(self.team(model, cx)),
                    })
                    .child(slide(
                        blocks.step(5),
                        h_flex()
                            .mt(px(32.))
                            .items_start()
                            .gap(px(44.))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(px(30.))
                                    .child(self.last_fight(model, last, recent, cx))
                                    .child(self.earlier(&earlier, cx)),
                            )
                            .child(
                                v_flex()
                                    .w(relative(0.38))
                                    .flex_shrink_0()
                                    .gap(px(30.))
                                    .children(self.next_goals(model, cx))
                                    .child(self.almost_there(model, cx)),
                            ),
                    ))
                    .overflow_y_scrollbar(),
            )
            .into_any_element()
    }

    fn greeting(&self, model: &Model, cx: &mut Context<Self>) -> Div {
        let text = self.text();
        let place = model.place.as_ref();
        let welcome = self.welcome_text();
        let title = match &model.account.profile {
            Some(profile) => format!("{welcome}, {}", profile.nickname),
            None => welcome.to_owned(),
        };
        let place_name = place.map(|p| match &p.state {
            Some(state) => format!("{} · {state}", p.details),
            None => p.details.clone(),
        });
        // Without the game, there is no location to look for.
        let unknown = || text.overview.unknown_place.to_owned();
        let place_name = place_name.or_else(|| model.linked().then(unknown));
        // The image link ends with the name of the embedded file.
        let region = place
            .and_then(|p| p.image.as_ref())
            .and_then(|i| i.key.rsplit('/').next()?.strip_suffix(".png"))
            // The banner already shows the boss.
            .filter(|_| model.combat.endgame.is_none());
        let played = model.since.map(|since| Local::now().timestamp() - since);
        // The day's, as in the menu: Aaru may have just been started again.
        let today = Local::now().date_naive();
        let fights = model.recent();
        let fights = fights.take_while(|f| day_of(f.at) == Some(today));
        // The best hit may be in a hidden one.
        let (count, best) = fights.fold((0, 0f32), |(count, best), fight| {
            let tally = self.tally(&fight);
            let hits = tally.characters.iter().map(|part| part.best);
            let listed = usize::from(!model.is_hidden(&fight));
            (count + listed, hits.fold(best, f32::max))
        });
        let facts = [
            played.map(|s| (text.overview.session, text.long_duration(s))),
            (count > 0).then(|| (text.overview.fights_today, count.to_string())),
            (best > 0.).then(|| (text.overview.best_hit_today, text.number(best.into()))),
        ];
        h_flex()
            .flex_shrink_0()
            .mb(px(22.))
            .gap_4()
            .children(region.map(|name| {
                h_flex()
                    .size(px(52.))
                    .flex_shrink_0()
                    .justify_center()
                    .rounded(px(10.))
                    .bg(theme::raised())
                    .child(picture("regions", name).size(px(40.)))
            }))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(26.))
                            .line_height(px(32.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    // The banner already says where we are.
                    .children(
                        place_name
                            .filter(|_| model.combat.endgame.is_none())
                            .map(|name| div().truncate().text_color(theme::muted()).child(name)),
                    ),
            )
            // Fights can be there with no account read yet.
            .when(!model.roster.characters.is_empty(), |this| {
                this.child(self.export_button(cx))
            })
            .children(facts.into_iter().flatten().map(|(label, value)| {
                v_flex()
                    .ml(px(18.))
                    .flex_shrink_0()
                    .items_end()
                    .child(small(label))
                    .child(
                        div()
                            .text_size(px(17.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(value),
                    )
            }))
    }

    fn challenge(&self, model: &Model, at: Endgame) -> impl IntoElement {
        let text = self.text();
        let names = endgame::texts(self.settings.language);
        let boss = match at {
            Endgame::Stygian(Some(stygian)) => Some(stygian.boss),
            _ => None,
        };
        let entity = boss.and_then(|b| model.combat.latest(endgame::TABLE.monsters(b)));
        let level = entity.and_then(|e| e.level);
        let now = boss.and_then(|boss| resists_now(model, boss));
        let health = entity.and_then(|e| e.hp.zip(e.max_hp).filter(|(_, max)| *max > 0.));
        let cover = (at == Endgame::Wonderland)
            .then(|| stage_cover(model))
            .flatten();
        let wide = cover.is_some();
        let icon = cover.unwrap_or_else(|| challenge_icon(at, boss));
        // The stage's name, or the lobby.
        let place = model.place.as_ref().filter(|_| at == Endgame::Wonderland);
        let stage = place.and_then(|place| place.state.clone());
        let title = names.detail(&at);
        h_flex()
            .mb(px(14.))
            .px(px(16.))
            .py(px(12.))
            .gap(px(if wide { 24. } else { 16. }))
            .rounded(px(10.))
            .border_1()
            .border_color(theme::border())
            .bg(theme::raised())
            .child(
                h_flex()
                    .h(px(72.))
                    .w(px(if wide { 128. } else { 72. }))
                    .flex_shrink_0()
                    .justify_center()
                    .child(icon),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .children(title.is_some().then(|| small_text(names.title(&at))))
                    .child(
                        h_flex()
                            .items_baseline()
                            .gap(px(10.))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(20.))
                                    .line_height(px(28.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(title.unwrap_or_else(|| names.title(&at))),
                            )
                            .children(level.map(|l| small_text(format!("{} {l}", text.level)))),
                    )
                    .children(stage.map(small_text))
                    .children(health.map(|(hp, max)| {
                        let ratio = (hp / max).clamp(0., 1.);
                        h_flex()
                            .mt(px(8.))
                            .gap_3()
                            .child(
                                div()
                                    .flex_1()
                                    .h(px(6.))
                                    .rounded_full()
                                    .bg(theme::selected())
                                    .child(
                                        div()
                                            .h_full()
                                            .w(relative(ratio))
                                            .rounded_full()
                                            .bg(theme::red()),
                                    ),
                            )
                            .child(small_text(format!(
                                "{} / {}",
                                text.number(hp.into()),
                                text.number(max.into())
                            )))
                    }))
                    .children(
                        entity
                            .and_then(|e| e.resists)
                            .map(|values| self.resists(0, values, now).mt(px(8.))),
                    ),
            )
            .children(model.record(at).map(|(tries, dps)| {
                v_flex()
                    .pl_4()
                    .flex_shrink_0()
                    .items_end()
                    .child(small(text.overview.best_here))
                    .child(
                        div()
                            .text_size(px(17.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("{} {}", text.number(dps), text.dps)),
                    )
                    .child(small_text(format!("{tries} {}", text.overview.tries)))
            }))
    }

    fn stygian_lobby(&self, model: &Model) -> impl IntoElement {
        let text = self.text();
        let names = endgame::texts(self.settings.language);
        let today = endgame::today();
        let battles = endgame::TABLE.battles(&today);
        let cards = battles.into_iter().enumerate().map(|(i, (number, boss))| {
            let best = model.best_against(boss);
            let card = h_flex()
                .h(px(148.))
                .p(px(16.))
                .gap_4()
                .rounded(px(10.))
                .border_1()
                .border_color(theme::border())
                .bg(theme::raised())
                .child(picture("bosses", boss).size(px(92.)).flex_shrink_0())
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(small_text(names.battle(number)))
                        .child(
                            div()
                                .line_clamp(2)
                                .text_size(px(16.))
                                .line_height(px(21.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(names.boss(boss).to_owned()),
                        )
                        .child(div().h(px(8.)))
                        .map(|this| match best {
                            Some((at, dps, tries)) => this
                                .child(div().font_weight(FontWeight::MEDIUM).child(format!(
                                    "{} {}",
                                    text.number(dps),
                                    text.dps
                                )))
                                .child(small_text(match names.difficulty(&at) {
                                    Some(difficulty) => {
                                        format!("{difficulty} · {tries} {}", text.overview.tries)
                                    }
                                    None => format!("{tries} {}", text.overview.tries),
                                })),
                            None => this.child(small(text.overview.no_try)),
                        }),
                );
            slide(self.blocks().step(1 + i), card).flex_1().min_w_0()
        });
        v_flex()
            .flex_shrink_0()
            .gap(px(12.))
            .child(
                h_flex()
                    .items_baseline()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(px(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(names.title(&Endgame::Stygian(None))),
                    )
                    .children(
                        names
                            .season(&today)
                            .map(|season| small_text(season.to_owned())),
                    ),
            )
            .child(h_flex().gap(px(10.)).children(cards))
    }

    pub(super) fn mode_tag(&self, fight: &Summary) -> Option<Div> {
        let at = fight.endgame?;
        let names = endgame::texts(self.settings.language);
        Some(small_text(names.short(&at)).flex_shrink_0())
    }

    /// The same with the Miliastra's stage, where there is room for it.
    pub(super) fn mode_and_stage(&self, fight: &Summary, model: &Model) -> Option<Div> {
        let Some(stage) = fight
            .stage
            .and_then(|id| model.stages.name(id, self.settings.language))
        else {
            return self.mode_tag(fight);
        };
        let names = endgame::texts(self.settings.language);
        let mode = names.short(&fight.endgame?);
        Some(small_text(format!("{mode} · {stage}")))
    }

    fn team(&self, model: &Model, cx: &mut Context<Self>) -> impl IntoElement {
        let cards: Vec<AnyElement> = shown_team(model)
            .into_iter()
            .enumerate()
            .filter_map(|(i, id)| {
                let entered = self.blocks().step(1 + i);
                let entered = entered.min(self.motion.team.arrival(id));
                let card = self.member(model, id, cx)?;
                Some(slide(entered, card).flex_1().min_w_0().into_any_element())
            })
            .collect();
        // An incomplete team keeps cards of the same width.
        let missing = TEAM_SIZE.saturating_sub(cards.len());
        h_flex()
            .flex_shrink_0()
            .gap(px(10.))
            .children(cards)
            .children((0..missing).map(|_| div().flex_1()))
    }

    fn member(&self, model: &Model, id: u64, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let text = self.text();
        let c = model.roster.played(id)?;
        let color = tint(c);
        let light = self.motion.team.light(id);
        let glow = self.motion.team.glow(id);
        Some(
            press(("member", id), self.names.avatar(id))
                .relative()
                .h(px(TEAM_HEIGHT))
                .rounded(px(10.))
                .border_1()
                .border_color(theme::border().blend(color.opacity(light)))
                .bg(theme::raised())
                .overflow_hidden()
                .hover(|style| style.border_color(color))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_played(id, window, cx);
                }))
                .child(
                    picture("splash", id)
                        .absolute()
                        .size_full()
                        .rounded(px(9.))
                        .object_fit(ObjectFit::Cover),
                )
                .child(
                    div()
                        .absolute()
                        .bottom_0()
                        .left_0()
                        .w_full()
                        .h(relative(0.62))
                        .rounded_b(px(9.))
                        .bg(linear_gradient(
                            0.,
                            linear_color_stop(theme::raised(), 0.2),
                            linear_color_stop(theme::raised().opacity(0.), 1.),
                        )),
                )
                .when(glow > 0., |this| {
                    this.child(
                        div()
                            .absolute()
                            .size_full()
                            .rounded(px(9.))
                            .bg(color.opacity(0.22 * glow)),
                    )
                })
                .when(light > 0., |this| {
                    this.child(
                        div()
                            .absolute()
                            .top(px(12.))
                            .left(px(12. + (light - 1.) * 8.))
                            .opacity(light)
                            .px_2()
                            .py(px(1.))
                            .rounded_full()
                            .bg(color)
                            .text_size(px(11.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::background())
                            .child(text.on_field),
                    )
                })
                .when(c.lent, |this| {
                    let tag = trial_tag(text.characters.trial).bg(theme::raised());
                    this.child(tag.absolute().top(px(12.)).right(px(12.)))
                })
                .child(self.member_name(c)),
        )
    }

    /// Over the bottom of the picture.
    fn member_name(&self, c: &roster::Character) -> Div {
        let text = self.text();
        let element = gear::depot(c.depot).and_then(|d| d.element());
        let fact = |label: &'static str, value: String| {
            v_flex()
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(theme::muted())
                        .child(label),
                )
                .child(div().font_weight(FontWeight::SEMIBOLD).child(value))
        };
        let crit = format!(
            "{} / {}",
            text.precise(c.stat(roster::CRIT_RATE)),
            text.precise(c.stat(roster::CRIT_DAMAGE))
        );
        v_flex()
            .absolute()
            .bottom(px(14.))
            .left(px(16.))
            .right(px(16.))
            .child(
                div()
                    .truncate()
                    .text_size(px(19.))
                    .line_height(px(26.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.names.avatar(c.avatar)),
            )
            .child(
                h_flex()
                    .gap(px(6.))
                    .text_size(px(12.))
                    .text_color(theme::secondary())
                    .children(element.map(|e| element_icon(e, 16.)))
                    .child(format!(
                        "{} {} · C{}",
                        text.full_level, c.level, c.constellations
                    )),
            )
            .child(
                h_flex()
                    .mt(px(10.))
                    .pt(px(9.))
                    .justify_between()
                    .border_t_1()
                    .border_color(theme::selected())
                    .child(fact(
                        text.stats.hp,
                        text.number(c.stat(roster::MAX_HP).into()),
                    ))
                    .child(fact("CRIT", crit)),
            )
    }

    fn last_figures(&self, fight: &Summary, tally: &history::Tally, recent: Option<f64>) -> Div {
        let text = self.text();
        h_flex()
            .items_baseline()
            .gap(px(9.))
            .mb(px(12.))
            .when(recent.is_some(), |this| this.child(dot(theme::green())))
            .child(
                div()
                    .text_size(px(28.))
                    .line_height(px(36.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(text.number(tally.dps())),
            )
            .child(div().text_color(theme::muted()).child(text.dps))
            .child(
                faint(text.counted(tally.timed))
                    .text_size(px(13.))
                    .flex_shrink_0(),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(theme::muted())
                    .child(format!(
                        "· {} · {}",
                        self.enemy_names(fight),
                        text.seconds(tally.seconds)
                    )),
            )
            .children(recent.map(|dps| {
                h_flex()
                    .flex_shrink_0()
                    .items_baseline()
                    .gap(px(6.))
                    .child(
                        div()
                            .text_size(px(17.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::green())
                            .child(text.number(dps)),
                    )
                    .child(small(text.overview.last_seconds))
            }))
    }

    fn last_fight(
        &self,
        model: &Model,
        fight: Option<&Summary>,
        recent: Option<f64>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let text = self.text();
        let live = recent.is_some();
        let title = if live {
            text.menu.live
        } else {
            text.overview.last_fight
        };
        let Some(fight) = fight else {
            return v_flex()
                .child(title_row(title, None))
                .child(
                    div()
                        .text_color(theme::muted())
                        .child(text.fight.no_hits_detail),
                )
                .into_any_element();
        };
        let page = if live {
            Page::Live
        } else {
            Page::Past(fight.at)
        };
        let open = press("open-fight", text.overview.open)
            .text_color(theme::muted())
            .hover(|style| style.text_color(theme::text()))
            .on_click(cx.listener(move |this, _, window, cx| this.go(page, window, cx)))
            .child(text.overview.open)
            .into_any_element();
        let tally = fight.tally(model.count);
        let total = tally.total.max(1.);
        let color = |id| {
            model
                .roster
                .element(id)
                .map_or(theme::muted(), theme::element)
        };
        let mix = tally.characters.iter().enumerate().map(|(i, part)| {
            div()
                .h_full()
                .w(relative((part.damage / total) as f32))
                // Two characters of the same element stay distinct.
                .bg(color(part.avatar).opacity(1. - 0.14 * (i % 4) as f32))
        });
        v_flex()
            .child(title_row(title, Some(open)))
            .child(self.last_figures(fight, &tally, recent))
            .child(
                h_flex()
                    .h(px(8.))
                    .mb(px(8.))
                    .gap(px(2.))
                    .rounded(px(4.))
                    .overflow_hidden()
                    .bg(theme::selected())
                    .children(mix),
            )
            .children(tally.characters.iter().map(|part| {
                line(h_flex())
                    .child(portrait(part.avatar, 24.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(self.names.avatar(part.avatar)),
                    )
                    .child(cell(100.).child(text.number(part.damage)))
                    .child(
                        cell(48.)
                            .text_color(theme::muted())
                            .child(text.percent(part.damage / total)),
                    )
            }))
            .into_any_element()
    }

    fn earlier(&self, fights: &[Cow<Summary>], cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let mut rows = Vec::new();
        for fight in fights {
            let at = fight.at;
            rows.push(
                line(press(("earlier", at as u64), self.enemy_names(fight)))
                    .hover(|style| style.text_color(theme::text()))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.go(Page::Past(at), window, cx);
                    }))
                    .child(
                        div()
                            .w(px(82.))
                            .flex_shrink_0()
                            .text_size(px(12.))
                            .text_color(theme::muted())
                            .child(clock(at, "%d/%m  %H:%M")),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(self.enemy_names(fight)),
                    )
                    .children(self.mode_tag(fight))
                    .child(cell(70.).child(text.number(self.tally(fight).dps()))),
            );
        }
        v_flex()
            .child(title_row(text.overview.earlier_fights, None))
            .when(rows.is_empty(), |this| {
                this.child(div().text_color(theme::muted()).child(text.no_fight))
            })
            .children(rows)
    }

    fn almost_there(&self, model: &Model, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let account = &model.account;
        let mut started: Vec<(&Achievement, u64, f32)> = TABLE
            .achievements
            .iter()
            .filter(|a| a.progress > 1)
            .filter_map(|a| {
                let progress = account.achievements.get(&a.id)?;
                let ratio = progress.current as f32 / a.progress as f32;
                (!progress.done && progress.current > 0).then_some((a, progress.current, ratio))
            })
            .collect();
        started.sort_by(|a, b| b.2.total_cmp(&a.2));
        started.truncate(ALMOST);
        let done = account.achievements.values().filter(|p| p.done).count();
        let all = press("open-achievements", text.menu.achievements)
            .text_color(theme::muted())
            .hover(|style| style.text_color(theme::text()))
            .on_click(cx.listener(|this, _, window, cx| {
                this.go(Page::Achievements, window, cx);
            }))
            .child(format!(
                "{} {} {}",
                text.number(done as f64),
                text.of,
                text.number(TABLE.achievements.len() as f64)
            ))
            .into_any_element();
        v_flex().when(!started.is_empty(), |this| {
            this.child(title_row(text.overview.almost_there, Some(all)))
                .children(started.into_iter().map(|(a, current, _)| {
                    h_flex()
                        .py(px(7.))
                        .gap_3()
                        .items_start()
                        .border_b_1()
                        .border_color(theme::border())
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .child(self.achievement_texts.title(a.id).to_owned())
                                .child(small_text(
                                    self.achievement_texts.description(a.id).to_owned(),
                                )),
                        )
                        .child(
                            v_flex()
                                .flex_shrink_0()
                                .items_end()
                                .child(primogems(text, a.primogems))
                                .child(small_text(format!(
                                    "{} / {}",
                                    text.number(current as f64),
                                    text.number(a.progress as f64)
                                ))),
                        )
                }))
        })
    }

    /// The figures of a fight, with or without what shields took, as the player wants.
    pub(super) fn tally<'a>(&self, fight: &'a Summary) -> history::Tally<'a> {
        fight.tally(self.settings.count())
    }

    pub(super) fn enemy_names(&self, fight: &Summary) -> String {
        let names: Vec<String> = fight
            .enemies
            .iter()
            .map(|(id, count)| match count {
                1 => self.names.monster(*id),
                _ => format!("{} ×{count}", self.names.monster(*id)),
            })
            .collect();
        if names.is_empty() {
            return self.text().fight.unknown_target.into();
        }
        names.join(", ")
    }
}

fn challenge_icon(at: Endgame, boss: Option<u64>) -> AnyElement {
    if let Some(boss) = boss {
        return picture("bosses", boss).size(px(72.)).into_any_element();
    }
    let size = if at == Endgame::Wonderland { 60. } else { 72. };
    if let Some(logo) = mode_logo(at) {
        return logo.size(px(size)).into_any_element();
    }
    Icon::new(IconName::Swords)
        .size(px(26.))
        .text_color(theme::secondary())
        .into_any_element()
}

/// Once downloaded: until then, the picture of the mode.
fn stage_cover(model: &Model) -> Option<AnyElement> {
    let (id, _) = model.stages.here.as_ref()?;
    has_image(&format!("{STAGES}/{id}")).then(|| {
        picture(STAGES, id)
            .w(px(128.))
            .h(px(72.))
            .rounded(px(6.))
            .object_fit(ObjectFit::Cover)
            .into_any_element()
    })
}

/// `None` for the Stygian Onslaught, which has none, and with the images turned off.
pub(super) fn mode_logo(at: Endgame) -> Option<Arriving> {
    let (folder, name) = match at {
        Endgame::Wonderland => ("materials", WONDERLAND_KEY.to_string()),
        _ => (MODES, at.emblem()?.to_owned()),
    };
    let image = format!("{folder}/{name}");
    (has_image(&image) || is_coming(&image)).then(|| picture(folder, name))
}

/// The current team or, when the game is closed, the one of the last fight.
pub(super) fn shown_team(model: &Model) -> Vec<u64> {
    let team = model.combat.team_avatars();
    // No team in the lobby.
    if model.combat.endgame == Some(Endgame::Wonderland) {
        return team;
    }
    match model.kept().next_back() {
        Some(last) if team.is_empty() => last.characters.iter().map(|p| p.avatar).collect(),
        _ => team,
    }
}

pub(super) fn title_row(title: &'static str, detail: Option<AnyElement>) -> impl IntoElement {
    h_flex()
        .mb(px(10.))
        .justify_between()
        .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
        .children(detail)
}

fn line<T: Styled>(line: T) -> T {
    line.h(px(36.))
        .flex_shrink_0()
        .gap_3()
        .border_b_1()
        .border_color(theme::border())
}

fn resists_now(model: &Model, boss: u64) -> Option<[f32; 8]> {
    let id = model.combat.latest_id(endgame::TABLE.monsters(boss))?;
    model.live_fight()?.resists(id, i64::MAX)
}
