//! Training page: rotations to choose from on the left, the next buttons and
//! the review of the last fight on the right.

use aaru_core::combat::Tally;
use aaru_core::combat::training::{self, Past, Progress, Rotation, Session, Step, Verdict};

use super::*;

const ROW: f32 = 60.;
/// Steps shown around the current one.
const SHOWN_BEFORE: usize = 14;
const SHOWN_AFTER: usize = 14;
/// Steps announced next to the current one.
const SHOWN_THEN: usize = 3;

/// What the Training page follows.
#[derive(Default)]
pub(super) struct TrainingView {
    /// The training under way, or the last one, on the rotation chosen.
    pub(super) session: Option<Session>,
    /// Actions of the current attempt when the Training page was last drawn.
    pub(super) attempt: Option<(i64, usize)>,
}

impl Stats {
    fn rotation_chosen(&self) -> Option<&'static Rotation> {
        training::by_id(self.settings.rotation.as_deref()?)
    }

    /// Whether the player has done something since the page was last checked.
    pub(super) fn new_attempt(&mut self) -> bool {
        let attempt = {
            let model = self.engine.model();
            let now = Local::now().timestamp_millis();
            let fight = self
                .session()
                .and_then(|session| session.attempt(&model.combat, now));
            fight.and_then(|f| Some((f.casts.first()?.at, f.casts.len())))
        };
        let new = self.training_view.attempt != attempt;
        self.training_view.attempt = attempt;
        new
    }

    pub(super) fn training(&self, model: &Model, cx: &mut Context<Self>) -> AnyElement {
        let page = v_flex().flex_1().min_w_0().h_full();
        h_flex()
            .size_full()
            .items_start()
            .child(self.rotations(model, cx))
            .child(match self.rotation_chosen() {
                Some(rotation) => page.child(self.practice(rotation, model, cx)),
                None => page.child(self.no_rotation()),
            })
            .into_any_element()
    }

    fn no_rotation(&self) -> impl IntoElement {
        let text = self.text();
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .gap_2()
            .child(
                Icon::new(IconName::Target)
                    .size(px(24.))
                    .text_color(theme::muted()),
            )
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .child(text.training.pick),
            )
            .child(
                div()
                    .max_w(px(420.))
                    .text_center()
                    .text_color(theme::muted())
                    .child(text.training.how),
            )
    }

    fn rotations(&self, model: &Model, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        // Each word typed must be the name of someone in the team.
        let query = self.query(cx);
        let wanted: Vec<&str> = query.split_whitespace().collect();
        let mut found = training::playable(&model.combat.team_avatars(), &model.roster);
        if !wanted.is_empty() {
            let mut names = std::collections::HashMap::new();
            found.retain(|rotation| {
                for avatar in &rotation.team {
                    let name = || self.names.avatar(*avatar).to_lowercase();
                    names.entry(*avatar).or_insert_with(name);
                }
                wanted
                    .iter()
                    .all(|word| rotation.team.iter().any(|a| names[a].contains(word)))
            });
        }
        let name = |avatar: &u64| self.names.avatar(*avatar);
        let team = |r: &&Rotation| r.team.iter().map(name).collect::<Vec<_>>().join(", ");
        let names: Vec<String> = found.iter().map(team).collect();
        let chosen = self.settings.rotation.clone();
        let count = found.len();
        let view = cx.entity().downgrade();
        let rows = move |range: Range<usize>, _: &mut Window, _: &mut App| {
            let shown = range.filter_map(|i| found.get(i).zip(names.get(i)));
            shown
                .map(|(rotation, name)| {
                    let (view, id) = (view.clone(), rotation.id.clone());
                    let active = chosen.as_ref() == Some(&rotation.id);
                    let row = rotation_row(rotation, name.clone(), text, active).on_click(
                        move |_, _, cx| {
                            let _ = view.update(cx, |this, cx| {
                                this.choose_rotation(&id, cx);
                            });
                        },
                    );
                    div().h(px(ROW)).w_full().px(px(6.)).child(row)
                })
                .collect::<Vec<_>>()
        };
        v_flex()
            .w(px(LIST_WIDTH))
            .h_full()
            .flex_shrink_0()
            .border_r_1()
            .border_color(theme::border())
            .child(self.search_box())
            .child(match count {
                0 => small_text(text.nothing_here.into())
                    .p_4()
                    .into_any_element(),
                _ => self.long_list("rotations", count, rows),
            })
    }

    /// Only to look at it: the training of another one stops.
    fn choose_rotation(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.settings.rotation.as_deref() != Some(id) {
            self.settings.rotation = Some(id.into());
            self.training_view.session = None;
            self.save();
            cx.notify();
        }
    }

    /// Starts and stops the training.
    fn session_button(
        &self,
        rotation: &'static Rotation,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let text = self.text();
        let button = Button::new("session").flex_shrink_0();
        let button = match self.session() {
            Some(_) => button
                .framed()
                .icon(Icon::new(IconName::Square))
                .label(text.training.stop),
            None => button
                .main()
                .icon(Icon::new(IconName::Play))
                .label(text.training.start),
        };
        button.on_click(cx.listener(move |this, _, _, cx| {
            let now = Local::now().timestamp_millis();
            match this
                .training_view
                .session
                .as_mut()
                .filter(|s| s.end.is_none())
            {
                Some(session) => session.end = Some(now),
                None => this.training_view.session = Some(Session::new(rotation, now)),
            }
            cx.notify();
        }))
    }

    #[expect(clippy::too_many_lines, reason = "older than the limit")]
    fn practice(
        &self,
        rotation: &'static Rotation,
        model: &Model,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let text = self.text();
        let now = Local::now().timestamp_millis();
        let session = self.training_view.session.as_ref();
        let started = self.session().is_some();
        let attempt = session.and_then(|s| s.attempt(&model.combat, now));
        let team = model.combat.team_avatars();
        let progress = Progress::new(rotation, attempt.as_deref(), Some(now));

        let last = session.and_then(|s| s.last(&model.combat));
        let review = last.map(|fight| {
            let progress = Progress::new(rotation, Some(&fight), None);
            (fight, progress)
        });
        let running = attempt.as_deref().filter(|f| !f.hits.is_empty());
        let shown = running.or(review.as_ref().map(|(fight, _)| &**fight));
        let tally = shown.map(|fight| fight.tally(model.count));
        let timed = tally.is_some_and(Tally::timed);
        let dps = tally.map(Tally::dps);
        let score = match (running, &review) {
            (Some(_), _) => Some(progress.score()),
            (None, Some((_, review))) => Some(review.score()),
            _ => None,
        };
        let names = rotation.team.iter().map(|a| self.names.avatar(*a));
        let title = names.collect::<Vec<_>>().join(", ");
        let none = || "–".to_owned();
        let tiles = [
            (
                text.training.simulated_dps,
                text.number(rotation.dps),
                Some(text.training.simulated_gear),
            ),
            (
                text.training.your_dps,
                dps.map_or_else(none, |d| text.number(d)),
                None,
            ),
            (
                text.training.steps_played,
                score.map_or_else(none, |(done, all)| format!("{done} / {all}")),
                None,
            ),
            (
                text.training.loop_time,
                rotation
                    .loop_time()
                    .map_or_else(none, |t| text.seconds(t as f64 / 1000.)),
                rotation
                    .loop_time()
                    .is_none()
                    .then_some(text.training.no_loop),
            ),
        ];
        let tiles = tiles.into_iter().map(|(label, value, detail)| {
            v_flex()
                .flex_1()
                .px_5()
                .py_3()
                .child(
                    h_flex()
                        .gap(px(6.))
                        .whitespace_nowrap()
                        .child(small_text(label.into()))
                        .children(
                            (label == text.training.your_dps).then(|| faint(text.counted(timed))),
                        ),
                )
                .child(big(value))
                .children(detail.map(|d| small_text(d.into())))
        });
        let other_team = started && !team.is_empty() && !rotation.is_for(&team);

        let header = page_header(title)
            .child(div().flex_1())
            .child(div().mr_4().child(self.session_button(rotation, cx)))
            .child(small_text(text.overlay.name.into()).flex_shrink_0().mr_2())
            .child(self.overlay_switch(cx).alone(text.overlay.name));

        v_flex().size_full().child(header).child(
            div().flex_1().min_h_0().child(
                v_flex()
                    .size_full()
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .items_start()
                            .border_b_1()
                            .border_color(theme::border())
                            .children(tiles),
                    )
                    .when(other_team, |this| {
                        this.child(
                            div()
                                .flex_shrink_0()
                                .px_5()
                                .pt_4()
                                .text_color(theme::yellow())
                                .child(text.training.other_team),
                        )
                    })
                    .map(|this| match started {
                        true => this
                            .child(self.strip(&progress))
                            .child(self.next_step(&progress)),
                        false => this.child(self.whole(rotation)),
                    })
                    .child(self.about(rotation))
                    .child(section(text.training.review))
                    .child(match &review {
                        Some((_, review)) => self.review(review).into_any_element(),
                        None => {
                            let hint = match started {
                                true => text.training.none,
                                false => text.training.idle,
                            };
                            small_text(hint.into()).px_5().pb_5().into_any_element()
                        }
                    })
                    .overflow_y_scrollbar(),
            ),
        )
    }

    /// The buttons from left to right, with the one to press now in the middle.
    fn strip(&self, progress: &Progress) -> impl IntoElement {
        let step = |step, key, new_turn| self.step(step, key, new_turn);
        let side = || h_flex().flex_1().min_w_0().gap(px(6.)).overflow_hidden();
        let before = progress.past.len().saturating_sub(SHOWN_BEFORE);
        let past = &progress.past[before..];
        let past = past.iter().enumerate().map(|(i, p)| {
            let new = i > 0 && past[i - 1].expected.avatar != p.expected.avatar;
            step(&p.expected, Key::Past(p.verdict), new)
        });
        let next = progress.next.windows(2).take(SHOWN_AFTER);
        let next = next.map(|pair| step(&pair[1], Key::Next, pair[0].avatar != pair[1].avatar));
        h_flex()
            .flex_shrink_0()
            .items_start()
            .gap_3()
            .px_5()
            .pt_5()
            .pb_4()
            .child(side().justify_end().children(past))
            .children(progress.next.first().map(|now| step(now, Key::Now, false)))
            .child(side().children(next))
    }

    /// The whole rotation, to look at it.
    fn whole(&self, rotation: &Rotation) -> impl IntoElement {
        let steps = rotation.steps();
        let steps = steps.iter().enumerate().map(|(i, step)| {
            let new = i > 0 && steps[i - 1].avatar != step.avatar;
            self.step(step, Key::Next, new)
        });
        h_flex()
            .flex_shrink_0()
            .flex_wrap()
            .items_start()
            .gap_x(px(6.))
            .gap_y_4()
            .px_5()
            .pt_5()
            .pb_4()
            .children(steps.collect::<Vec<_>>())
    }

    fn step(&self, step: &Step, key: Key, new_turn: bool) -> Div {
        v_flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(6.))
            .when(new_turn, |this| this.ml_4())
            .child(portrait(step.avatar, 24.))
            .child(key_cap(&step.word, key))
            .child(small_text(self.text().seconds(step.at as f64 / 1000.)))
    }

    fn next_step(&self, progress: &Progress) -> impl IntoElement {
        let text = self.text();
        let card = h_flex()
            .flex_shrink_0()
            .mx_5()
            .p_4()
            .gap_4()
            .rounded(px(10.))
            .border_1()
            .border_color(theme::border())
            .bg(theme::raised());
        let Some(now) = progress.next.first() else {
            return card.child(text.training.rotation_done);
        };
        let name = |step: &Step| format!("{} {}", self.names.avatar(step.avatar), step.word);
        let then = progress.next.iter().skip(1).take(SHOWN_THEN).map(|step| {
            h_flex().gap_2().child(portrait(step.avatar, 28.)).child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .child(step.word.clone()),
            )
        });
        card.child(portrait(now.avatar, 48.))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(small_text(text.training.now.into()))
                    .child(big(name(now))),
            )
            .when(progress.next.len() > 1, |this| {
                this.child(
                    v_flex()
                        .gap_1()
                        .child(small_text(text.training.then.into()))
                        .child(h_flex().gap_4().children(then)),
                )
            })
    }

    fn about(&self, rotation: &Rotation) -> impl IntoElement {
        let text = self.text();
        let author = (!rotation.author.is_empty())
            .then(|| format!("{} {}", text.training.rotation_by, rotation.author));
        v_flex()
            .flex_shrink_0()
            .px_5()
            .pt_3()
            .gap_1()
            .child(small_text(text.training.notation.into()))
            .child(small_text(rotation.note.clone()))
            .children(author.map(small_text))
    }

    /// Only what went wrong.
    fn review(&self, progress: &Progress) -> impl IntoElement {
        let text = self.text();
        let wrong: Vec<&Past> = progress
            .past
            .iter()
            .filter(|p| p.verdict != Verdict::Good)
            .collect();
        let extra = progress.extra.iter();
        let extra: Vec<String> = extra
            .map(|step| format!("{} {}", self.names.avatar(step.avatar), step.word))
            .collect();
        let seconds = |at: i64| text.seconds(at as f64 / 1000.);
        let perfect = wrong.is_empty() && extra.is_empty();
        v_flex()
            .pb_5()
            .when(!wrong.is_empty(), |this| {
                this.child(
                    row()
                        .text_size(px(11.))
                        .text_color(theme::muted())
                        .child(div().w(px(200.)).child(text.name))
                        .child(cell(72.).child(text.training.step))
                        .child(cell(72.).child(text.training.expected))
                        .child(cell(72.).child(text.training.played)),
                )
            })
            .children(wrong.into_iter().map(|past| {
                let played = past.played.as_ref();
                let what = match past.verdict {
                    Verdict::Good => String::new(),
                    Verdict::Late(by) => format!("{} {}", text.training.late_by, seconds(by)),
                    Verdict::Short => {
                        let word = played.map_or("", |p| &p.word);
                        format!("{} {word}", text.training.short_string)
                    }
                    Verdict::Skipped => text.training.skipped.into(),
                    Verdict::Unseen => text.training.unseen_attack.into(),
                };
                row()
                    .child(
                        h_flex()
                            .w(px(200.))
                            .gap_3()
                            .child(portrait(past.expected.avatar, 24.))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .child(self.names.avatar(past.expected.avatar)),
                            ),
                    )
                    .child(cell(72.).child(past.expected.word.clone()))
                    .child(
                        cell(72.)
                            .text_color(theme::muted())
                            .child(seconds(past.expected.at)),
                    )
                    .child(cell(72.).child(played.map_or("–".into(), |p| seconds(p.at))))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .pl_4()
                            .text_color(theme::verdict(past.verdict))
                            .child(what),
                    )
            }))
            .when(!extra.is_empty(), |this| {
                this.child(
                    small_text(format!(
                        "{} {}",
                        text.training.extra_steps,
                        extra.join(", ")
                    ))
                    .px_5()
                    .pt_2(),
                )
            })
            .when(perfect, |this| {
                this.child(
                    div()
                        .px_5()
                        .text_color(theme::green())
                        .child(text.training.perfect),
                )
            })
    }
}

#[derive(Clone, Copy)]
enum Key {
    Past(Verdict),
    Now,
    Next,
}

fn key_cap(word: &str, key: Key) -> impl IntoElement {
    let cap = h_flex()
        .h(px(46.))
        .min_w(px(46.))
        .px_3()
        .justify_center()
        .rounded(px(8.))
        .border_1()
        .text_size(px(17.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(word.to_owned());
    match key {
        Key::Past(verdict) => cap
            .border_color(theme::border())
            .text_color(theme::verdict(verdict))
            .opacity(0.7),
        Key::Now => cap
            .border_color(theme::accent())
            .bg(theme::accent())
            .text_color(theme::background()),
        Key::Next => cap.border_color(theme::border()).bg(theme::raised()),
    }
}

fn rotation_row(rotation: &Rotation, name: String, text: &'static Text, active: bool) -> Press {
    let constellations = rotation.constellations.iter();
    let constellations: Vec<String> = constellations.map(|c| format!("C{c}")).collect();
    let length = rotation.loop_time();
    let length = length.map(|t| format!(" · {}", text.seconds(t as f64 / 1000.)));
    press_column(SharedString::from(rotation.id.clone()), name)
        .size_full()
        .px_2()
        .justify_center()
        .gap(px(4.))
        .rounded(px(6.))
        .hover(|style| style.bg(theme::hover()))
        .when(active, |this| this.bg(theme::selected()))
        .child(
            h_flex()
                .gap_1()
                .children(rotation.team.iter().map(|a| portrait(*a, 24.)))
                .child(div().flex_1())
                .child(small_text(constellations.join(" "))),
        )
        .child(small_text(format!(
            "{} DPS{}",
            text.number(rotation.dps),
            length.unwrap_or_default()
        )))
}
