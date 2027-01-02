//! Fight page: figures, chart, characters, enemies, rotation and hits.

mod hits;
mod shares;

use aaru_core::combat::endgame::Endgame;
use aaru_core::combat::history::{Part, Summary};
use aaru_core::combat::{EntityId, Move, Tally, endgame, fight_store, history};
use aaru_core::export::gcsim::Problem;
use aaru_core::export::{fight_file, gcsim};

use super::*;
use crate::accounts;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Outcome {
    Dealt,
    Absorbed,
    Taken,
}

pub(super) struct FightView {
    pub(super) biggest_first: bool,
    pub(super) curves: Vec<curves::Player>,
    pub(super) team_curve_hidden: bool,
    /// Whether the timeline draws each hit rather than the curves.
    pub(super) each_hit: bool,
    /// Whose buffs the fight page shows; otherwise whoever deals the most.
    pub(super) buffs_of: Option<buffs::Holder>,
    /// The enemy whose elements show; otherwise the one that took the most damage.
    pub(super) auras_of: Option<EntityId>,
    /// What the mouse points at on the timeline: a slice, or a group of hits.
    pub(super) under_mouse: Option<usize>,
    /// The mouse is on the chart itself, where a click opens a hit.
    pub(super) on_chart: bool,
    pub(super) zoom: Option<zoom::Zoom>,
    pub(super) drag: Option<zoom::Drag>,
    pub(super) ends: Option<zoom::Ends>,
    pub(super) hit_window: Option<strikes::HitWindow>,
    /// Where the mouse went down on the timeline: a click, unless it moves.
    pub(super) pressed: Option<Point<Pixels>>,
    pub(super) open_hit: Option<buffs::HitKey>,
    /// The fight last read from disk.
    pub(super) opened: Option<(i64, Details)>,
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
            auras_of: None,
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
        let detail = fight
            .started()
            .map(|at| self.when(at, fight.endgame, fight.stage, model))
            .map(|when| {
                let fps = fight.mean_fps().map(|fps| format!(" · {fps} FPS"));
                let ping = fight.mean_ping().map(|ping| format!(" · ping {ping} ms"));
                when + &fps.unwrap_or_default() + &ping.unwrap_or_default()
            });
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
                            fight.shares_of(tally),
                            fight.reaction_counts(),
                            tally.total(),
                            tally.seconds(),
                            cx,
                        ))
                        .children(self.absorbed(fight))
                        .children(self.self_inflicted(fight))
                        .child(self.enemies(fight, live))
                        .children(self.healing(fight))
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
        let when = self.when(summary.at, summary.endgame, summary.stage, model);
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
    fn when(&self, at: i64, endgame: Option<Endgame>, stage: Option<u64>, model: &Model) -> String {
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
                let stage = stage
                    .and_then(|id| model.stages.name(id, self.settings.language))
                    .map(|name| format!(" · {name}"));
                format!("{time} · {}{}", names.title(&at), stage.unwrap_or_default())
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

    /// HP given back to the team, by whom. Apart from the damage, which it is not.
    fn healing(&self, fight: &Fight) -> Option<impl IntoElement + use<>> {
        let text = self.text();
        let healers = fight.healing();
        let best = healers.first()?.gained.max(1.0);
        let lines = healers.into_iter().map(|healer| {
            let (icon, name) = match healer.source {
                Source::Avatar { avatar, .. } => (
                    portrait(avatar, 24.).into_any_element(),
                    self.source(healer.source),
                ),
                source => {
                    let name = match source {
                        _ if healer.food => text.fight.food.to_string(),
                        Source::Unattributed => text.fight.other_healing.to_string(),
                        source => self.source(source),
                    };
                    let icon = Icon::new(IconName::Heart)
                        .size(px(14.))
                        .mx(px(5.))
                        .text_color(theme::muted());
                    (icon.into_any_element(), name)
                }
            };
            row()
                .hover(|style| style.bg(theme::hover()))
                .child(
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_3()
                        .child(icon)
                        .child(div().w(px(190.)).truncate().child(name))
                        .child(bar((healer.gained / best) as f32, theme::green())),
                )
                .child(cell(96.).child(text.number(healer.gained)))
                .child(
                    cell(96.)
                        .text_color(theme::muted())
                        .child(text.number(healer.excess)),
                )
                .child(cell(64.).child(healer.times.to_string()))
        });
        Some(
            v_flex()
                .flex_shrink_0()
                .child(section(text.fight.healing))
                .child(
                    row()
                        .text_size(px(11.))
                        .text_color(theme::muted())
                        .child(div().flex_1().child(text.name))
                        .child(cell(96.).child(text.fight.hp_restored))
                        .child(cell(96.).child(text.fight.not_received))
                        .child(cell(64.).child(text.fight.heals)),
                )
                .children(lines),
        )
    }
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
