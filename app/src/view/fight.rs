//! Fight page: figures, chart, characters, enemies, rotation and hits.

use aaru_core::combat::{Hit, Move, Share, Tally};
use aaru_core::endgame::{self, Endgame};
use aaru_core::gcsim::{self, Problem};
use aaru_core::history::{self, Part, Summary};
use aaru_core::reactions::Reaction;
use aaru_core::{fight_file, fight_store};

use super::*;
use crate::accounts;

const SHOWN_HITS: usize = 200;

/// Where a line of the list of hits comes from.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Outcome {
    Dealt,
    /// By an enemy's shield.
    Absorbed,
    Taken,
}

/// What the page of a fight shows.
pub(super) struct FightView {
    pub(super) biggest_first: bool,
    /// Curves of the fight page, besides the team's.
    pub(super) curves: Vec<curves::Player>,
    /// Whether the team's curve is left out, as long as there is another one.
    pub(super) team_curve_hidden: bool,
    /// Whether the timeline draws each hit rather than the curves.
    pub(super) each_hit: bool,
    /// Whose buffs the fight page shows; otherwise whoever deals the most.
    pub(super) buffs_of: Option<buffs::Holder>,
    /// What the mouse points at on the timeline: a slice, or a group of hits.
    pub(super) under_mouse: Option<usize>,
    /// The mouse is on the chart itself, where a click opens a hit.
    pub(super) on_chart: bool,
    /// The part of the timeline shown, and the move under way.
    pub(super) zoom: Option<zoom::Zoom>,
    pub(super) drag: Option<zoom::Drag>,
    pub(super) ends: Option<zoom::Ends>,
    /// Hits of the timeline opened with a click, over the page.
    pub(super) hit_window: Option<strikes::HitWindow>,
    /// Where the mouse went down on the timeline: a click, unless it moves.
    pub(super) pressed: Option<Point<Pixels>>,
    /// The hit whose buffs are shown.
    pub(super) open_hit: Option<buffs::HitKey>,
    /// The fight last read from disk.
    pub(super) opened: Option<(i64, Details)>,
    /// Whether exported fights include the team's gear.
    pub(super) export_gear: bool,
}

impl Default for FightView {
    fn default() -> Self {
        Self {
            biggest_first: false,
            curves: Vec::new(),
            team_curve_hidden: false,
            each_hit: false,
            buffs_of: None,
            under_mouse: None,
            on_chart: false,
            zoom: None,
            drag: None,
            ends: None,
            hit_window: None,
            pressed: None,
            open_hit: None,
            opened: None,
            export_gear: true,
        }
    }
}

/// One of a few ways to show something. To complete with `on_click`.
pub(super) fn choice(id: impl Into<ElementId>, label: &'static str, active: bool) -> Press {
    press(id, label)
        .selected(active)
        .px_2()
        .py(px(2.))
        .rounded(px(5.))
        .text_size(px(12.))
        .text_color(if active {
            theme::text()
        } else {
            theme::muted()
        })
        .when(active, |this| this.bg(theme::selected()))
        .hover(|style| style.bg(theme::hover()))
        .child(label)
}

impl Stats {
    pub(super) fn fight(
        &self,
        fight: &Fight,
        model: &Model,
        live: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let fight = &*fight.played();
        let tally = fight.tally(self.settings.count());
        let detail = fight.started().map(|at| self.when(at, fight.endgame));
        let enemies = history::enemies(fight);
        let title = self.title(&enemies);
        let header = self
            .header(enemy_icons(&enemies), title, detail)
            .when(live, |this| {
                this.child(
                    Button::new("split")
                        .quiet()
                        .icon(Icon::new(IconName::Scissors))
                        .label(self.text().fight.new_fight)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.engine.model().combat.split();
                            cx.notify();
                        })),
                )
            });
        let header = header
            .children(self.export_buttons(fight, cx))
            .when(!live, |this| this.child(self.back_button(cx)));
        v_flex()
            .size_full()
            .child(header)
            .child(
                div().flex_1().min_h_0().child(
                    v_flex()
                        .size_full()
                        .child(tiles(
                            figures(fight, tally, self.text()),
                            self.text().counted(tally.timed()),
                        ))
                        .child(self.timeline(fight, tally, model, cx))
                        .child(self.shares(
                            tally.shares(),
                            fight.reaction_counts(),
                            tally.total(),
                            tally.seconds(),
                            cx,
                        ))
                        .children(self.absorbed(fight))
                        .children(self.self_inflicted(fight))
                        .children(self.healing(fight))
                        .child(self.enemies(fight, live))
                        .children(self.rotation(fight, model, cx))
                        .child(self.hits(fight, cx))
                        .overflow_y_scrollbar(),
                ),
            )
            .into_any_element()
    }

    /// A fight that is no longer in memory: read from disk, or its totals.
    pub(super) fn past_fight(
        &self,
        summary: &Summary,
        model: &Model,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let details = self
            .fight_view
            .opened
            .as_ref()
            .filter(|(at, _)| *at == summary.at);
        if let Some((_, Details::Found(fight))) = details {
            return self.fight(fight, model, false, cx);
        }
        let text = self.text();
        let title = self.title(&summary.enemies);
        let when = self.when(summary.at, summary.endgame);
        let page = v_flex().size_full().child(
            self.header(enemy_icons(&summary.enemies), title, Some(when))
                .child(self.back_button(cx)),
        );
        if !matches!(details, Some((_, Details::Missing))) {
            return page.into_any_element();
        }
        let tally = self.tally(summary);
        let parts = tally.characters;
        let hits: usize = parts.iter().map(|p| p.hits).sum();
        let crits: usize = parts.iter().map(|p| p.crits).sum();
        let best = parts.iter().map(|p| p.best).fold(0.0, f32::max);
        let figures = vec![
            (text.dps, text.number(tally.dps())),
            (text.damage, text.number(tally.total)),
            (text.duration, text.seconds(tally.seconds)),
            (text.crits, text.percent(crits as f64 / hits.max(1) as f64)),
            (text.fight.best_hit, text.number(best.into())),
        ];
        let shares = parts.iter().map(Part::share).collect();
        page.child(
            div().flex_1().min_h_0().child(
                v_flex()
                    .size_full()
                    .child(tiles(figures, text.counted(tally.timed)))
                    .child(self.shares(shares, Vec::new(), tally.total, tally.seconds, cx))
                    .child(small(text.fight.totals_only).px_5().pt_4())
                    .overflow_y_scrollbar(),
            ),
        )
        .into_any_element()
    }

    fn back_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        Button::new("back-to-fights")
            .quiet()
            .icon(Icon::new(IconName::List))
            .label(self.text().fights.all_fights)
            .on_click(cx.listener(|this, _, window, cx| {
                this.go(Page::Fights, window, cx);
            }))
    }

    /// Time and game mode, with the date unless it is today.
    fn when(&self, at: i64, endgame: Option<Endgame>) -> String {
        let day = "%d/%m/%Y";
        let today = clock(at, day) == Local::now().format(day).to_string();
        let time = clock(
            at,
            if today {
                "%H:%M:%S"
            } else {
                "%d/%m/%Y %H:%M:%S"
            },
        );
        match endgame {
            Some(at) => {
                let names = endgame::texts(self.settings.language);
                format!("{time} · {}", names.title(&at))
            }
            None => time,
        }
    }

    /// Reads a fight that is no longer in memory, unless it is already done.
    pub(super) fn open_details(&mut self, at: i64, model: &Model, cx: &mut Context<Self>) {
        let opened = self
            .fight_view
            .opened
            .as_ref()
            .is_some_and(|(of, _)| *of == at);
        if opened || model.fight(at).is_some() {
            return;
        }
        self.fight_view.opened = Some((at, Details::Reading));
        let folder = accounts::file(model.uid, accounts::FIGHTS);
        let read = cx.background_spawn(async move { fight_store::load(&folder?, at).ok() });
        cx.spawn(async move |this, cx| {
            let fight = read.await;
            let _ = this.update(cx, |this, cx| {
                // Another one may have been opened since.
                if this
                    .fight_view
                    .opened
                    .as_ref()
                    .is_some_and(|(of, _)| *of == at)
                {
                    let details =
                        fight.map_or(Details::Missing, |fight| Details::Found(Box::new(fight)));
                    this.fight_view.opened = Some((at, details));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Saves the fight in the open format, with or without the gear.
    fn export_buttons(
        &self,
        fight: &Fight,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let text = self.text();
        let at = fight.started()?;
        Some(
            h_flex()
                .gap_2()
                .child(small_text(text.fight.with_gear.into()))
                .child(
                    Switch::new("export-gear")
                        .accessibility_label(text.fight.with_gear)
                        .checked(self.fight_view.export_gear)
                        .on_change(cx.listener(|this, on: &bool, _, cx| {
                            this.fight_view.export_gear = *on;
                            cx.notify();
                        })),
                )
                .child(
                    self.save_button("export", text.fight.export_fight)
                        .quiet()
                        .on_click(cx.listener(move |this, _, _, cx| this.export(at, cx))),
                ),
        )
    }

    /// Asks where to save the fight that started at `at`, then writes it.
    fn export(&mut self, at: i64, cx: &mut Context<Self>) {
        let (content, name) = {
            let model = self.engine.model();
            let Some(fight) = self.whole_fight(at, &model) else {
                return;
            };
            (
                fight_file::export(fight, &ENGLISH_NAMES, self.fight_view.export_gear),
                fight_file::file_name(fight, &ENGLISH_NAMES),
            )
        };
        self.save_file("export", &name, content.ok().flatten(), cx);
    }

    fn walks_switch(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let label = self.text().fight.walk_cancels;
        h_flex()
            .h(px(20.))
            .gap_2()
            .child(small_text(label.into()))
            .child(
                Switch::new("walk-cancels")
                    .small()
                    .accessibility_label(label)
                    .checked(self.settings.show_walks)
                    .on_change(cx.listener(|this, on: &bool, _, cx| {
                        this.settings.show_walks = *on;
                        this.save();
                        cx.notify();
                    })),
            )
    }

    /// What was played, to copy for gcsim or KeqingMains.
    fn rotation(
        &self,
        fight: &Fight,
        model: &Model,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let text = self.text();
        let walks = self.settings.show_walks;
        let shown = gcsim::notation(fight, &self.names, walks);
        if shown.is_empty() {
            return None;
        }
        let english = &*ENGLISH_NAMES;
        let line = gcsim::notation(fight, english, walks);
        // An old fight was played with the gear of its time.
        let gear = fight.gear.as_ref().unwrap_or(&model.roster);
        let export = match gcsim::config(fight, gear, english) {
            Ok(config) => self
                .copy_button("gcsim", text.fight.copy_gcsim, move |_| config.clone(), cx)
                .framed()
                .into_any_element(),
            Err(Problem::Unknown(names)) => {
                small_text(format!("{} {}", text.fight.gcsim_unknown, names.join(", ")))
                    .into_any_element()
            }
            Err(Problem::Incomplete) => div().into_any_element(),
        };
        Some(
            v_flex()
                .flex_shrink_0()
                .child(
                    h_flex()
                        .pr_4()
                        .gap_2()
                        .items_end()
                        .child(section(text.fight.rotation))
                        .child(div().flex_1())
                        // Nothing to show in the fights saved without how characters move.
                        .children((!fight.motions.is_empty()).then(|| self.walks_switch(cx)))
                        .child(export)
                        .child(
                            self.copy_button(
                                "rotation",
                                text.fight.copy_rotation,
                                move |_| line.clone(),
                                cx,
                            )
                            .framed(),
                        ),
                )
                .child(
                    div()
                        .px_5()
                        .line_height(px(22.))
                        .text_color(theme::secondary())
                        .child(shown),
                )
                .children(fight.away().map(|away| {
                    let dashes = fight.casts.iter().filter(|c| c.kind == Move::Dash);
                    small_text(format!(
                        "{} : {} · {} : {}",
                        text.fight.dodges,
                        dashes.count(),
                        text.fight.away,
                        text.seconds(away as f64 / 1000.0),
                    ))
                    .px_5()
                    .pt_1()
                })),
        )
    }

    /// The damage of each character, with the reactions they triggered.
    #[expect(clippy::too_many_lines, reason = "older than the limit")]
    fn shares(
        &self,
        mut shares: Vec<Share>,
        mut reactions: Vec<(Source, Vec<(Reaction, usize)>)>,
        total: f64,
        seconds: f64,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let text = self.text();
        let total = total.max(1.0);
        let seconds = seconds.max(1.0);
        let best = shares.first().map_or(1.0, |s| s.damage.max(1.0));
        // Some only trigger reactions, without dealing any damage.
        for (source, _) in &reactions {
            if !shares.iter().any(|s| s.source == *source) {
                shares.push(Share::new(*source));
            }
        }
        v_flex()
            .child(section(text.menu.characters))
            .child(
                row()
                    .text_size(px(11.))
                    .text_color(theme::muted())
                    .child(div().flex_1().child(text.name))
                    .child(cell(80.).child(text.damage))
                    .child(cell(64.).child(text.dps))
                    .child(cell(56.).child(text.share))
                    .child(cell(56.).child(text.fight.hits))
                    .child(cell(64.).child(text.crits))
                    .child(cell(72.).child(text.best)),
            )
            .children(shares.into_iter().map(|share| {
                let known = share.source != Source::Unattributed;
                let color = if known {
                    theme::accent()
                } else {
                    theme::muted()
                };
                let origins = share.origins.iter().map(|(origin, damage)| {
                    h_flex()
                        .gap_2()
                        .child(dot(theme::origin(*origin)))
                        .child(text.origin(*origin))
                        .child(
                            div()
                                .text_color(theme::secondary())
                                .child(text.number(*damage)),
                        )
                        .child(text.percent(damage / share.damage.max(1.0)))
                });
                let origins = known.then_some(origins).into_iter().flatten();
                let own = reactions.iter().position(|(s, _)| *s == share.source);
                let own = own.map(|index| reactions.swap_remove(index).1);
                // Always on a line of its own.
                let triggered = own.map(|own| {
                    h_flex()
                        .w_full()
                        .gap_x_4()
                        .flex_wrap()
                        .children(own.into_iter().map(|(reaction, count)| {
                            h_flex()
                                .gap_1()
                                .child(
                                    div()
                                        .text_color(theme::reaction(reaction))
                                        .child(text.reaction(reaction)),
                                )
                                .child(format!("×{count}"))
                        }))
                });
                let details = (known || triggered.is_some()).then(|| {
                    h_flex()
                        .pl(px(56.))
                        .pr_5()
                        .pb_2()
                        .gap_x_4()
                        .flex_wrap()
                        .text_size(px(12.))
                        .text_color(theme::muted())
                        .children(origins)
                        .children(triggered)
                });
                let line = row()
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_3()
                            .child(match share.source {
                                Source::Avatar { avatar, .. } => {
                                    portrait(avatar, 24.).into_any_element()
                                }
                                _ => Icon::new(IconName::Sparkles)
                                    .size(px(14.))
                                    .mx(px(5.))
                                    .text_color(theme::muted())
                                    .into_any_element(),
                            })
                            .child(
                                div()
                                    .w(px(190.))
                                    .truncate()
                                    .child(self.source(share.source)),
                            )
                            .child(bar((share.damage / best) as f32, color)),
                    )
                    .child(cell(80.).child(text.number(share.damage)))
                    .child(cell(64.).child(text.number(share.damage / seconds)))
                    .child(cell(56.).child(text.percent(share.damage / total)))
                    .child(cell(56.).child(share.hits.to_string()))
                    .child(
                        cell(64.)
                            .child(text.percent(share.crits as f64 / share.hits.max(1) as f64)),
                    )
                    .child(cell(72.).child(text.number(f64::from(share.best))));
                let owned = match share.source {
                    Source::Avatar {
                        avatar, team: true, ..
                    } => Some(avatar),
                    _ => None,
                };
                let id = ("share", share.source.entity().unwrap_or_default());
                press_if(owned.is_some(), id, self.source(share.source))
                    .flex_col()
                    .items_stretch()
                    .when_some(owned, |this, avatar| {
                        this.on_click(cx.listener(move |this, _, window, cx| {
                            this.open_played(avatar, window, cx);
                        }))
                    })
                    .flex_shrink_0()
                    .hover(|style| style.bg(theme::hover()))
                    .child(line)
                    .children(details)
            }))
    }

    /// What the enemies' shields took, below the characters: in total, then by whom.
    fn absorbed(&self, fight: &Fight) -> Option<impl IntoElement + use<>> {
        let text = self.text();
        let counted = self.settings.count_shields;
        let shares = fight.absorbed_shares();
        let total = fight.total_absorbed();
        let best = shares.iter().map(|s| s.best).fold(0.0, f32::max);
        let crits: usize = shares.iter().map(|s| s.crits).sum();
        let hits = fight.absorbed.len();
        (hits > 0).then(|| {
            v_flex()
                .flex_shrink_0()
                .text_color(theme::muted())
                .child(
                    row()
                        .child(
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .gap_3()
                                .child(Icon::new(IconName::Shield).size(px(14.)))
                                .child(text.fight.absorbed)
                                .child(div().text_size(px(12.)).child(if counted {
                                    text.fight.in_dps
                                } else {
                                    text.fight.not_in_dps
                                })),
                        )
                        .child(cell(80.).child(text.number(total)))
                        .child(cell(64.).child("–"))
                        .child(cell(56.).child("–"))
                        .child(cell(56.).child(hits.to_string()))
                        .child(cell(64.).child(text.percent(crits as f64 / hits as f64)))
                        .child(cell(72.).child(text.number(best.into()))),
                )
                .child(
                    h_flex()
                        .pl(px(46.))
                        .pr_5()
                        .pb_2()
                        .gap_4()
                        .flex_wrap()
                        .text_size(px(12.))
                        .children(shares.into_iter().map(|share| {
                            h_flex()
                                .gap_2()
                                .children(match share.source {
                                    Source::Avatar { avatar, .. } => Some(portrait(avatar, 16.)),
                                    _ => None,
                                })
                                .child(self.source(share.source))
                                .child(
                                    div()
                                        .text_color(theme::secondary())
                                        .child(text.number(share.damage)),
                                )
                        })),
                )
        })
    }

    /// Damage the enemies dealt to themselves, below the characters.
    fn self_inflicted(&self, fight: &Fight) -> Option<impl IntoElement + use<>> {
        let text = self.text();
        (!fight.self_inflicted.is_empty()).then(|| {
            row()
                .text_color(theme::muted())
                .child(
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_3()
                        .child(Icon::new(IconName::ShieldOff).size(px(14.)))
                        .child(text.fight.self_inflicted)
                        .child(div().text_size(px(12.)).child(text.fight.not_in_dps)),
                )
                .child(cell(80.).child(text.number(fight.total_self_inflicted())))
                .child(cell(64.).child("–"))
                .child(cell(56.).child("–"))
                .child(cell(56.).child(fight.self_inflicted.len().to_string()))
                .child(cell(64.).child("–"))
                .child(cell(72.).child("–"))
        })
    }

    /// HP given back to the team, below the characters: in total, then by whom.
    fn healing(&self, fight: &Fight) -> Option<impl IntoElement + use<>> {
        let text = self.text();
        let healers = fight.healing();
        let gained: f64 = healers.iter().map(|h| h.gained).sum();
        let excess: f64 = healers.iter().map(|h| h.excess).sum();
        let times: usize = healers.iter().map(|h| h.times).sum();
        let missed = format!("{} {}", text.number(excess), text.fight.not_received);
        (times > 0).then(|| {
            v_flex()
                .flex_shrink_0()
                .text_color(theme::muted())
                .child(
                    row()
                        .child(
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .gap_3()
                                .child(Icon::new(IconName::Heart).size(px(14.)))
                                .child(text.fight.healing)
                                .child(div().text_size(px(12.)).child(missed)),
                        )
                        .child(cell(80.).child(text.number(gained)))
                        .child(cell(64.).child("–"))
                        .child(cell(56.).child("–"))
                        .child(cell(56.).child(times.to_string()))
                        .child(cell(64.).child("–"))
                        .child(cell(72.).child("–")),
                )
                .child(
                    h_flex()
                        .pl(px(46.))
                        .pr_5()
                        .pb_2()
                        .gap_4()
                        .flex_wrap()
                        .text_size(px(12.))
                        .children(healers.into_iter().map(|healer| {
                            h_flex()
                                .gap_2()
                                .children(match healer.source {
                                    Source::Avatar { avatar, .. } => Some(portrait(avatar, 16.)),
                                    _ => None,
                                })
                                .child(match healer.source {
                                    _ if healer.food => text.fight.food.to_string(),
                                    Source::Unattributed => text.fight.other_healing.to_string(),
                                    source => self.source(source),
                                })
                                .child(
                                    div()
                                        .text_color(theme::secondary())
                                        .child(text.number(healer.gained)),
                                )
                        })),
                )
        })
    }

    /// Resistances are those of now during the fight, and the usual ones after it: the
    /// buffs and the details of each hit tell the rest.
    fn enemies(&self, fight: &Fight, live: bool) -> impl IntoElement {
        let text = self.text();
        v_flex()
            .child(section(text.enemies))
            .children(fight.targets().into_iter().map(|id| {
                let enemy = fight.enemies.get(&id);
                let hp = enemy.and_then(|e| e.hp);
                let max = enemy.and_then(|e| e.max_hp);
                let ratio = match (hp, max) {
                    (Some(hp), Some(max)) if max > 0.0 => hp / max,
                    _ => 0.0,
                };
                let dead = hp == Some(0.0);
                let line = row()
                    .id(("enemy", id))
                    .hover(|style| style.bg(theme::hover()))
                    .when(dead, |this| this.text_color(theme::muted()))
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_3()
                            .child(
                                Icon::new(if dead {
                                    IconName::Skull
                                } else {
                                    IconName::Crosshair
                                })
                                .size(px(14.))
                                .text_color(theme::muted()),
                            )
                            .child(div().w(px(190.)).truncate().child(self.fighter(enemy)))
                            .child(bar(ratio, theme::red())),
                    )
                    .child(
                        cell(72.).text_color(theme::muted()).children(
                            enemy
                                .and_then(|e| e.level)
                                .map(|level| format!("{} {level}", text.level)),
                        ),
                    )
                    .child(cell(150.).child(match (hp, max) {
                        (Some(hp), Some(max)) => {
                            format!(
                                "{} / {}",
                                text.number(f64::from(hp)),
                                text.number(f64::from(max))
                            )
                        }
                        _ => "–".into(),
                    }));
                let resists = enemy.and_then(|e| e.resists);
                v_flex()
                    .flex_shrink_0()
                    .child(line)
                    .children(resists.map(|values| {
                        // Under the enemy's name.
                        let now = fight.resists(id, i64::MAX).filter(|_| live);
                        self.resists(id, values, now).pl(px(46.)).pr_5().pb(px(8.))
                    }))
            }))
    }

    fn sort_button(
        &self,
        label: &'static str,
        biggest_first: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let active = self.fight_view.biggest_first == biggest_first;
        choice(label, label, active).on_click(cx.listener(move |this, _, _, cx| {
            this.fight_view.biggest_first = biggest_first;
            cx.notify();
        }))
    }

    /// Only the lines in sight are built: drawing them all took most of the time of a
    /// frame.
    fn hits(&self, fight: &Fight, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let text = self.text();
        let hits: Rc<[(Hit, Outcome)]> = self.listed_hits(fight).into();
        let open = hits
            .iter()
            .position(|(hit, outcome)| self.is_open(hit, *outcome));
        // What is behind a hit goes below its line, and pushes the others down.
        let count = hits.len();
        let above = open.map_or(count, |place| place + 1);
        let details = open.map(|place| self.hit_details(fight, &hits[place].0));
        v_flex()
            .pb_4()
            .child(
                h_flex()
                    .pr_5()
                    .gap_1()
                    .items_end()
                    .child(div().flex_1().child(section(text.fight.hits)))
                    .child(self.sort_button(text.fight.recent, false, cx))
                    .child(self.sort_button(text.fight.biggest, true, cx)),
            )
            .child(self.hit_lines(hits.clone(), 0..above, cx))
            .children(details)
            .child(self.hit_lines(hits, above..count, cx))
    }

    fn listed_hits(&self, fight: &Fight) -> Vec<(Hit, Outcome)> {
        // Newest to oldest, then a stable sort.
        let dealt = fight.hits.iter().rev().map(|h| (h, Outcome::Dealt));
        let absorbed = fight.absorbed.iter().rev().map(|h| (h, Outcome::Absorbed));
        let own = fight
            .self_inflicted
            .iter()
            .rev()
            .map(|h| (h, Outcome::Dealt));
        let taken = fight.taken.iter().rev().map(|h| (h, Outcome::Taken));
        let hits = dealt.chain(absorbed).chain(own).chain(taken);
        let mut hits: Vec<(&Hit, Outcome)> = hits.collect();
        if self.fight_view.biggest_first {
            hits.sort_by(|(a, _), (b, _)| b.damage.total_cmp(&a.damage));
        } else {
            hits.sort_by_key(|(hit, _)| std::cmp::Reverse(hit.at));
        }
        let shown = hits.into_iter().take(SHOWN_HITS);
        shown.map(|(hit, of)| (hit.clone(), of)).collect()
    }

    /// Whether what is behind a hit is shown.
    pub(super) fn is_open(&self, hit: &Hit, outcome: Outcome) -> bool {
        has_buffs(hit, outcome) && self.fight_view.open_hit == Some(buffs::key(hit))
    }

    /// Takes the room of all these lines, and draws those in sight.
    fn hit_lines(
        &self,
        hits: Rc<[(Hit, Outcome)]>,
        lines: Range<usize>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let first = lines.start;
        let count = lines.len();
        let draw = cx.processor(move |this, seen: Range<usize>, _, cx| {
            let engine = this.engine.clone();
            let model = engine.model();
            let Some(fight) = this.displayed(&model) else {
                return Vec::new();
            };
            let seen = seen.map(|line| {
                let place = first + line;
                let (hit, outcome) = &hits[place];
                let row = this.hit_line(fight, hit, *outcome, place, cx);
                (line, row.into_any_element())
            });
            seen.collect()
        });
        canvas(
            move |bounds, window, cx| {
                let seen = window.content_mask().bounds;
                let seen = in_sight(
                    (seen.top() - bounds.top()).as_f32(),
                    (seen.bottom() - bounds.top()).as_f32(),
                    count,
                );
                let mut rows = draw(seen, window, cx);
                let room = size(bounds.size.width, px(ROW)).map(AvailableSpace::Definite);
                for (line, row) in &mut rows {
                    let origin = bounds.origin + point(px(0.), px(*line as f32 * ROW));
                    row.prepaint_as_root(origin, room, window, cx);
                }
                rows
            },
            |_, rows, window, cx| {
                for (_, mut row) in rows {
                    row.paint(window, cx);
                }
            },
        )
        .w_full()
        .h(px(count as f32 * ROW))
        .flex_shrink_0()
    }

    /// The fight of the page on display.
    pub(super) fn displayed<'a>(&'a self, model: &'a Model) -> Option<&'a Fight> {
        match self.page {
            Page::Live => model.combat.fights.back(),
            Page::Past(at) => self.whole_fight(at, model),
            _ => None,
        }
    }

    /// In memory, or read from disk.
    fn whole_fight<'a>(&'a self, at: i64, model: &'a Model) -> Option<&'a Fight> {
        let opened = match &self.fight_view.opened {
            Some((of, Details::Found(fight))) if *of == at => Some(&**fight),
            _ => None,
        };
        model.fight(at).or(opened)
    }

    pub(super) fn hit_line(
        &self,
        fight: &Fight,
        hit: &Hit,
        outcome: Outcome,
        place: usize,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let text = self.text();
        let counted = self.settings.count_shields;
        let taken = outcome == Outcome::Taken;
        let absorbed = outcome == Outcome::Absorbed;
        let target = if taken {
            text.team.into()
        } else {
            self.fighter(fight.enemies.get(&hit.target))
        };
        let buffed = has_buffs(hit, outcome);
        let key = buffs::key(hit);
        let open = self.is_open(hit, outcome);
        as_row(press_if(buffed, ("hit", place), self.source(hit.source)))
            .w_full()
            .hover(|style| style.bg(theme::hover()))
            .when(open, |this| this.bg(theme::selected()))
            .when(buffed, |this| {
                this.on_click(cx.listener(move |this, _, _, cx| {
                    this.fight_view.open_hit =
                        (this.fight_view.open_hit != Some(key)).then_some(key);
                    cx.notify();
                }))
            })
            .child(
                div()
                    .w(px(64.))
                    .text_color(theme::muted())
                    .child(clock(hit.at, "%H:%M:%S")),
            )
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_2()
                    .when_some(
                        match hit.source {
                            Source::Avatar { avatar, .. } => Some(avatar),
                            _ => None,
                        },
                        |this, avatar| this.child(portrait(avatar, 20.)),
                    )
                    .child(div().truncate().child(self.source(hit.source)))
                    .child(
                        Icon::new(IconName::ArrowRight)
                            .size(px(12.))
                            .text_color(theme::muted()),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_color(theme::secondary())
                            .child(target),
                    ),
            )
            .child(
                div()
                    .w(px(96.))
                    .text_color(theme::muted())
                    .when(matches!(hit.source, Source::Avatar { .. }), |this| {
                        this.child(text.origin(hit.origin))
                    }),
            )
            .child(
                h_flex()
                    .w(px(90.))
                    .gap_2()
                    .text_color(theme::muted())
                    .child(element_icon(hit.element, 16.))
                    .child(text.element(hit.element)),
            )
            .child(
                div()
                    .w(px(64.))
                    .text_color(theme::yellow())
                    .when(hit.crit, |this| this.child(text.fight.crit)),
            )
            .when(!fight.absorbed.is_empty(), |this| {
                this.child(
                    div()
                        .w(px(64.))
                        .text_color(theme::muted())
                        .when(absorbed, |this| this.child(text.fight.on_shield)),
                )
            })
            .child(if buffed {
                self.helpers(fight, hit).into_any_element()
            } else {
                div().w(px(58.)).into_any_element()
            })
            .child(
                cell(72.)
                    .font_weight(FontWeight::MEDIUM)
                    .when(absorbed && !counted, |this| this.text_color(theme::muted()))
                    .when(taken, |this| this.text_color(theme::red()))
                    .child(format!(
                        "{}{}",
                        if taken { "−" } else { "" },
                        text.number(f64::from(hit.damage))
                    )),
            )
    }
}

/// Only those of the player's team are known.
fn has_buffs(hit: &Hit, outcome: Outcome) -> bool {
    outcome != Outcome::Taken && matches!(hit.source, Source::Avatar { team: true, .. })
}

/// The lines at least partly between these two heights, counted from the first one.
fn in_sight(top: f32, bottom: f32, count: usize) -> Range<usize> {
    let end = ((bottom / ROW).ceil().max(0.) as usize).min(count);
    let start = ((top / ROW).floor().max(0.) as usize).min(end);
    start..end
}

fn figures(fight: &Fight, tally: Tally, text: &Text) -> Vec<(&'static str, String)> {
    let crits = tally.hits().filter(|h| h.crit).count();
    let rate = crits as f64 / tally.hits().count().max(1) as f64;
    let best = tally.best().map_or(0.0, |h| f64::from(h.damage));
    vec![
        (text.dps, text.number(tally.dps())),
        (text.damage, text.number(tally.total())),
        (text.duration, text.seconds(tally.seconds())),
        (text.crits, text.percent(rate)),
        (text.fight.best_hit, text.number(best)),
        (text.fight.taken, text.number(fight.total_taken())),
    ]
}

/// `counted`: how the DPS, which comes first, is counted.
fn tiles(tiles: Vec<(&'static str, String)>, counted: &'static str) -> impl IntoElement {
    let mut counted = Some(counted);
    h_flex()
        .flex_shrink_0()
        .border_b_1()
        .border_color(theme::border())
        .children(tiles.into_iter().map(move |(label, value)| {
            v_flex()
                .flex_1()
                .px_5()
                .py_4()
                .gap_1()
                .child(
                    h_flex()
                        .gap(px(6.))
                        .whitespace_nowrap()
                        .child(small(label))
                        .children(counted.take().map(faint)),
                )
                .child(
                    div()
                        .text_size(px(20.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(value),
                )
        }))
}

#[cfg(test)]
mod tests {
    use super::{ROW, in_sight};

    #[test]
    fn draws_only_the_lines_in_sight() {
        // The list starts below the window, then above it.
        assert_eq!(in_sight(-900., -100., 200), 0..0);
        assert_eq!(in_sight(-100., 2. * ROW, 200), 0..2);
        assert_eq!(in_sight(1.5 * ROW, 3.5 * ROW, 200), 1..4);
        assert_eq!(in_sight(199. * ROW, 220. * ROW, 200), 199..200);
        assert_eq!(in_sight(300. * ROW, 320. * ROW, 200), 200..200);
        assert_eq!(in_sight(0., 900., 0), 0..0);
    }
}
