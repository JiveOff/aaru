//! Fight page: figures, chart, characters, enemies, rotation and hits.

use aaru_core::combat::{Hit, Move, Share, Tally};
use aaru_core::endgame::{self, Endgame};
use aaru_core::gcsim::{self, Problem};
use aaru_core::history::{self, Part, Summary};
use aaru_core::{fight_file, fight_store};
use gpui_kit::component::chart::AreaChart;

use super::*;
use crate::accounts;

const SHOWN_HITS: usize = 200;
/// Beyond this, the chart switches to longer slices.
const MAX_SLICES: i64 = 60;

/// Where a line of the list of hits comes from.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Dealt,
    /// By an enemy's shield.
    Absorbed,
    Taken,
}

impl Stats {
    pub(super) fn fight(
        &self,
        fight: &Fight,
        model: &Model,
        live: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tally = fight.tally(self.settings.count());
        let detail = fight.started().map(|at| self.when(at, fight.endgame));
        let title = self.title(&history::enemies(fight));
        let header = self
            .header(IconName::Swords, title, detail)
            .when(live, |this| {
                this.child(
                    Button::new("split")
                        .ghost()
                        .small()
                        .icon(Icon::new(IconName::Scissors))
                        .label(self.text().new_fight)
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
                        .child(self.shares(tally.shares(), tally.total(), tally.seconds(), cx))
                        .children(self.absorbed(fight))
                        .children(self.self_inflicted(fight))
                        .children(self.reactions(fight))
                        .child(self.enemies(fight))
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
        let details = self.opened.as_ref().filter(|(at, _)| *at == summary.at);
        if let Some((_, Details::Found(fight))) = details {
            return self.fight(fight, model, false, cx);
        }
        let text = self.text();
        let title = self.title(&summary.enemies);
        let when = self.when(summary.at, summary.endgame);
        let page = v_flex().size_full().child(
            self.header(IconName::Swords, title, Some(when))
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
            (text.best_hit, text.number(best.into())),
        ];
        let shares = parts.iter().map(Part::share).collect();
        page.child(
            div().flex_1().min_h_0().child(
                v_flex()
                    .size_full()
                    .child(tiles(figures, text.counted(tally.timed)))
                    .child(self.shares(shares, tally.total, tally.seconds, cx))
                    .child(small(text.totals_only).px_5().pt_4())
                    .overflow_y_scrollbar(),
            ),
        )
        .into_any_element()
    }

    fn back_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        Button::new("back-to-fights")
            .ghost()
            .small()
            .icon(Icon::new(IconName::List))
            .label(self.text().all_fights)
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
        let opened = self.opened.as_ref().is_some_and(|(of, _)| *of == at);
        if opened || model.fight(at).is_some() {
            return;
        }
        self.opened = Some((at, Details::Reading));
        let folder = accounts::file(model.uid, accounts::FIGHTS);
        let read = cx.background_spawn(async move { fight_store::load(&folder?, at).ok() });
        cx.spawn(async move |this, cx| {
            let fight = read.await;
            let _ = this.update(cx, |this, cx| {
                // Another one may have been opened since.
                if this.opened.as_ref().is_some_and(|(of, _)| *of == at) {
                    let details =
                        fight.map_or(Details::Missing, |fight| Details::Found(Box::new(fight)));
                    this.opened = Some((at, details));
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
        let (icon, label) = match self.exported {
            Some((true, _)) => (IconName::Check, text.exported),
            Some((false, _)) => (IconName::TriangleAlert, text.export_failed),
            None => (IconName::Download, text.export_fight),
        };
        Some(
            h_flex()
                .gap_2()
                .child(small_text(text.with_gear.into()))
                .child(
                    Switch::new("export-gear")
                        .checked(self.export_gear)
                        .on_change(cx.listener(|this, on: &bool, _, cx| {
                            this.export_gear = *on;
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("export")
                        .ghost()
                        .small()
                        .icon(Icon::new(icon))
                        .label(label)
                        .on_click(cx.listener(move |this, _, _, cx| this.export(at, cx))),
                ),
        )
    }

    /// Asks where to save the fight that started at `at`, then writes it.
    fn export(&mut self, at: i64, cx: &mut Context<Self>) {
        let (content, name) = {
            let model = self.engine.model();
            let opened = match &self.opened {
                Some((of, Details::Found(fight))) if *of == at => Some(&**fight),
                _ => None,
            };
            let Some(fight) = model.fight(at).or(opened) else {
                return;
            };
            (
                fight_file::export(fight, &ENGLISH_NAMES, self.export_gear),
                fight_file::file_name(fight, &ENGLISH_NAMES),
            )
        };
        let folder = std::env::home_dir().unwrap_or_default();
        let path = cx.prompt_for_new_path(&folder, Some(&name));
        cx.spawn(async move |this, cx| {
            let saved = match path.await {
                Ok(Ok(Some(path))) => content.is_ok_and(|content| {
                    content.is_some_and(|content| std::fs::write(path, content).is_ok())
                }),
                // Cancelled.
                Ok(Ok(None)) => return,
                _ => false,
            };
            let _ = this.update(cx, |this, cx| {
                this.exported = Some((saved, Instant::now()));
                cx.notify();
            });
        })
        .detach();
    }

    /// What was played, to copy for gcsim or KeqingMains.
    fn rotation(
        &self,
        fight: &Fight,
        model: &Model,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let text = self.text();
        let shown = gcsim::notation(fight, &self.names);
        if shown.is_empty() {
            return None;
        }
        let english = &*ENGLISH_NAMES;
        let line = gcsim::notation(fight, english);
        // An old fight was played with the gear of its time.
        let gear = fight.gear.as_ref().unwrap_or(&model.roster);
        let export = match gcsim::config(fight, gear, english) {
            Ok(config) => self
                .copy_button("gcsim", text.copy_gcsim, move |_| config.clone(), cx)
                .into_any_element(),
            Err(Problem::Unknown(names)) => {
                small_text(format!("{} {}", text.gcsim_unknown, names.join(", ")))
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
                        .child(section(text.rotation))
                        .child(div().flex_1())
                        .child(export)
                        .child(self.copy_button(
                            "rotation",
                            text.copy_rotation,
                            move |_| line.clone(),
                            cx,
                        )),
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
                        text.dodges,
                        dashes.count(),
                        text.away,
                        text.seconds(away as f64 / 1000.0),
                    ))
                    .px_5()
                    .pt_1()
                })),
        )
    }

    /// The chart, and the buffs below it.
    fn timeline(
        &self,
        fight: &Fight,
        tally: Tally,
        model: &Model,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let text = self.text();
        let step = (tally.seconds() as i64 / MAX_SLICES + 1) * 1000;
        let mut slices: Vec<Slice> = tally
            .timeline(step)
            .into_iter()
            .enumerate()
            .map(|(i, damage)| Slice {
                label: format!("{} s", i as i64 * step / 1000).into(),
                dps: damage * 1000.0 / step as f64,
            })
            .collect();
        // A single point draws nothing.
        if slices.len() == 1 {
            slices.push(Slice {
                label: format!("{} s", step / 1000).into(),
                dps: 0.0,
            });
        }
        let axis = tally.start().map(|start| buffs::Axis {
            start,
            step,
            points: slices.len(),
        });
        div().flex_shrink_0().px_5().pt_4().child(
            v_flex()
                .rounded(px(8.))
                .border_1()
                .border_color(theme::border())
                .overflow_hidden()
                .child(
                    small(text.damage_per_second)
                        .px_3()
                        .py_2()
                        .font_weight(FontWeight::MEDIUM),
                )
                .child(chart(slices, text))
                .children(axis.and_then(|axis| self.buffs(fight, model, axis, cx))),
        )
    }

    fn shares(
        &self,
        shares: Vec<Share>,
        total: f64,
        seconds: f64,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let text = self.text();
        let total = total.max(1.0);
        let seconds = seconds.max(1.0);
        let best = shares.first().map_or(1.0, |s| s.damage.max(1.0));
        v_flex()
            .child(section(text.characters))
            .child(
                row()
                    .text_size(px(11.))
                    .text_color(theme::muted())
                    .child(div().flex_1().child(text.name))
                    .child(cell(80.).child(text.damage))
                    .child(cell(64.).child(text.dps))
                    .child(cell(56.).child(text.share))
                    .child(cell(56.).child(text.hits))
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
                let origins = known.then(|| {
                    h_flex()
                        .pl(px(56.))
                        .pr_5()
                        .pb_2()
                        .gap_4()
                        .flex_wrap()
                        .text_size(px(12.))
                        .text_color(theme::muted())
                        .children(origins)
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
                v_flex()
                    .id(("share", share.source.entity().unwrap_or_default()))
                    .when_some(owned, |this, avatar| {
                        this.cursor_pointer()
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.character = Some(avatar);
                                this.go(Page::Characters, window, cx);
                            }))
                    })
                    .flex_shrink_0()
                    .hover(|style| style.bg(theme::hover()))
                    .child(line)
                    .children(origins)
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
                                .child(text.absorbed)
                                .child(div().text_size(px(12.)).child(if counted {
                                    text.in_dps
                                } else {
                                    text.not_in_dps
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
                        .child(text.self_inflicted)
                        .child(div().text_size(px(12.)).child(text.not_in_dps)),
                )
                .child(cell(80.).child(text.number(fight.total_self_inflicted())))
                .child(cell(64.).child("–"))
                .child(cell(56.).child("–"))
                .child(cell(56.).child(fight.self_inflicted.len().to_string()))
                .child(cell(64.).child("–"))
                .child(cell(72.).child("–"))
        })
    }

    /// Who triggered which reaction, and how many times.
    fn reactions(&self, fight: &Fight) -> Option<impl IntoElement + use<>> {
        let text = self.text();
        let counts = fight.reaction_counts();
        if counts.is_empty() {
            return None;
        }
        Some(
            v_flex()
                .flex_shrink_0()
                .child(section(text.triggered_reactions))
                .children(counts.into_iter().map(|(source, reactions)| {
                    let reactions = reactions.into_iter().map(|(reaction, count)| {
                        h_flex()
                            .gap_2()
                            .child(dot(theme::reaction(reaction)))
                            .child(text.reaction(reaction))
                            .child(
                                div()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme::text())
                                    .child(format!("×{count}")),
                            )
                    });
                    h_flex()
                        .min_h(px(32.))
                        .px_5()
                        .gap_3()
                        .hover(|style| style.bg(theme::hover()))
                        .child(match source {
                            Source::Avatar { avatar, .. } => {
                                portrait(avatar, 24.).into_any_element()
                            }
                            _ => Icon::new(IconName::Sparkles)
                                .size(px(14.))
                                .mx(px(5.))
                                .text_color(theme::muted())
                                .into_any_element(),
                        })
                        .child(div().w(px(190.)).truncate().child(self.source(source)))
                        .child(
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .gap_x_4()
                                .flex_wrap()
                                .text_color(theme::secondary())
                                .children(reactions),
                        )
                })),
        )
    }

    fn enemies(&self, fight: &Fight) -> impl IntoElement {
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
                        self.resists(id, values).pl(px(46.)).pr_5().pb(px(8.))
                    }))
            }))
    }

    fn sort_button(
        &self,
        label: &'static str,
        biggest_first: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let active = self.biggest_first == biggest_first;
        div()
            .id(label)
            .px_2()
            .py(px(2.))
            .rounded(px(5.))
            .cursor_pointer()
            .text_size(px(12.))
            .text_color(if active {
                theme::text()
            } else {
                theme::muted()
            })
            .when(active, |this| this.bg(theme::selected()))
            .hover(|style| style.bg(theme::hover()))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.biggest_first = biggest_first;
                cx.notify();
            }))
            .child(label)
    }

    fn hits(&self, fight: &Fight, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let counted = self.settings.count_shields;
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
        if self.biggest_first {
            hits.sort_by(|(a, _), (b, _)| b.damage.total_cmp(&a.damage));
        } else {
            hits.sort_by_key(|(hit, _)| std::cmp::Reverse(hit.at));
        }
        hits.truncate(SHOWN_HITS);
        v_flex()
            .pb_4()
            .child(
                h_flex()
                    .pr_5()
                    .gap_1()
                    .items_end()
                    .child(div().flex_1().child(section(text.hits)))
                    .child(self.sort_button(text.recent, false, cx))
                    .child(self.sort_button(text.biggest, true, cx)),
            )
            .children(hits.into_iter().enumerate().map(|(place, (hit, outcome))| {
                let taken = outcome == Outcome::Taken;
                let absorbed = outcome == Outcome::Absorbed;
                let target = if taken {
                    text.team.into()
                } else {
                    self.fighter(fight.enemies.get(&hit.target))
                };
                // Only those of the player's team are known.
                let buffed = !taken && matches!(hit.source, Source::Avatar { team: true, .. });
                let key = buffs::key(hit);
                let open = buffed && self.open_hit == Some(key);
                let line = row()
                    .id(("hit", place))
                    .hover(|style| style.bg(theme::hover()))
                    .when(open, |this| this.bg(theme::selected()))
                    .when(buffed, |this| {
                        this.cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_hit = (this.open_hit != Some(key)).then_some(key);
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
                            .when(hit.crit, |this| this.child(text.crit)),
                    )
                    .when(!fight.absorbed.is_empty(), |this| {
                        this.child(
                            div()
                                .w(px(64.))
                                .text_color(theme::muted())
                                .when(absorbed, |this| this.child(text.on_shield)),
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
                    );
                v_flex()
                    .flex_shrink_0()
                    .child(line)
                    .when(open, |this| this.child(self.hit_details(fight, hit)))
            }))
    }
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
        (text.best_hit, text.number(best)),
        (text.taken, text.number(fight.total_taken())),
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

#[derive(Clone)]
struct Slice {
    label: SharedString,
    dps: f64,
}

fn chart(slices: Vec<Slice>, text: &'static Text) -> impl IntoElement {
    let every = (slices.len() / 8).max(1);
    div().h(px(150.)).child(
        AreaChart::new(slices)
            .x(|s: &Slice| s.label.clone())
            .y(|s: &Slice| s.dps)
            .stroke(theme::accent())
            .fill(theme::accent().opacity(0.15))
            .linear()
            .tick_margin(every)
            .name(text.dps)
            .tooltip_value(|_, _, dps| text.number(dps).into())
            .id("dps"),
    )
}
