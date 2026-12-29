//! What to raise: the "to do" page, its summary on the overview, and the goal on a
//! character's page.

use aaru_core::materials::{self, MORA};
use aaru_core::planner::{self, Goal, LEVEL_CAPS, Need, Plan, TALENT_CAP};
use aaru_core::roster::Character;

use gpui_kit::component::{Disableable as _, Selectable as _};

use super::characters::{MARGIN, heading};
use super::overview::title_row;
use super::upcoming::first_goal;
use super::wishes::star_color;
use super::*;

const TILE: (f32, f32) = (196., 56.);
/// Numbers in the millions.
const MORA_WIDTH: f32 = 228.;
/// On the overview.
const SHOWN_GOALS: usize = 3;
const SHOWN_NEEDS: usize = 6;
/// Least width of a character to choose.
const CHOICE_WIDTH: f32 = 210.;

/// What the "to do" page is doing.
pub(super) struct GoalView {
    /// Choosing a character to add to the "to do" page.
    pub(super) adding: bool,
    /// The one whose goal is being set there.
    pub(super) editing: Option<u64>,
    /// Scroll position of its cards.
    pub(super) cards: ScrollHandle,
}

impl Default for GoalView {
    fn default() -> Self {
        Self {
            adding: false,
            editing: None,
            cards: ScrollHandle::new(),
        }
    }
}

impl Stats {
    pub(super) fn to_do(
        &self,
        model: &Model,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let text = self.text();
        let owned = !model.roster.characters.is_empty() || self.upcoming(model).next().is_some();
        let (icon, label) = match self.goal_view.adding {
            true => (IconName::X, text.close),
            false => (IconName::Plus, text.goals.add_character),
        };
        let add = Button::new("add-goal")
            .small()
            .icon(Icon::new(icon))
            .label(label)
            .on_click(cx.listener(|this, _, window, cx| this.choose_character(window, cx)));
        v_flex()
            .size_full()
            .child(
                page_header(text.menu.to_do.to_owned())
                    .child(div().flex_1())
                    .children(owned.then_some(add)),
            )
            .child(match self.goal_view.adding && owned {
                true => self.addable(model, window, cx),
                false => self.goal_cards(model, cx),
            })
            .into_any_element()
    }

    /// Opens the choice of a character, or closes it.
    fn choose_character(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.goal_view.adding = !self.goal_view.adding;
        self.reset_search(window, cx);
        if self.goal_view.adding {
            self.search
                .update(cx, |search, cx| search.focus(window, cx));
        }
        cx.notify();
    }

    /// The characters with nothing to do yet.
    fn addable(&self, model: &Model, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let text = self.text();
        let plans = model.plans();
        let listed = |avatar| plans.iter().any(|(goal, _)| goal.avatar == avatar);
        let mut characters = self.sorted(model, None, cx);
        characters.retain(|c| planner::can_raise(c.avatar) && !listed(c.avatar));
        let width = f32::from(inner_size(window).width) - SIDEBAR_WIDTH - 48.;
        let columns = ((width / CHOICE_WIDTH) as u16).max(1);
        let search = self.query(cx);
        let mut offered = Vec::new();
        for c in self.upcoming(model) {
            let found = c.name.to_lowercase().contains(&search);
            if found && model.goal(c.avatar).is_none() {
                let goal = first_goal(&Character::newcomer(c.avatar));
                offered.push((goal, text.characters.upcoming.to_owned()));
            }
        }
        for c in characters {
            let level = format!("{} {}", text.level, c.level);
            offered.push((Goal::new(&model.roster, c), level));
        }
        let mut choices = Vec::new();
        for (goal, detail) in offered {
            let avatar = goal.avatar;
            choices.push(
                h_flex()
                    .id(("choice", avatar))
                    .min_w_0()
                    .p(px(8.))
                    .gap(px(10.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(theme::border())
                    .bg(theme::raised())
                    .cursor_pointer()
                    .hover(|style| style.bg(theme::hover()))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.add_goal(goal.clone(), window, cx);
                    }))
                    .child(self.face(avatar, 36.))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(self.name_of(avatar)),
                            )
                            .child(small_text(detail)),
                    ),
            );
        }
        let content = match choices.is_empty() {
            true => div()
                .text_color(theme::muted())
                .child(text.nothing_here)
                .into_any_element(),
            false => div()
                .grid()
                .grid_cols(columns)
                .gap(px(8.))
                .children(choices)
                .into_any_element(),
        };
        v_flex()
            .flex_1()
            .min_h_0()
            .child(self.search_box())
            .child(
                div().flex_1().min_h_0().child(
                    v_flex()
                        .size_full()
                        .p_6()
                        .child(content)
                        .overflow_y_scrollbar(),
                ),
            )
            .into_any_element()
    }

    /// The new card opens at the end of the list, ready to be set.
    fn add_goal(&mut self, goal: Goal, window: &mut Window, cx: &mut Context<Self>) {
        self.goal_view.editing = Some(goal.avatar);
        self.choose_character(window, cx);
        self.set_goal(goal, cx);
        let last = self.engine.model().plans_and(self.goal_view.editing).len();
        self.goal_view.cards.scroll_to_item(last.saturating_sub(1));
    }

    fn goal_cards(&self, model: &Model, cx: &mut Context<Self>) -> AnyElement {
        let text = self.text();
        let plans = model.plans_and(self.goal_view.editing);
        if plans.is_empty() {
            return v_flex()
                .flex_1()
                .items_center()
                .justify_center()
                .gap_2()
                .child(
                    Icon::new(IconName::ListTodo)
                        .size(px(24.))
                        .text_color(theme::muted()),
                )
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .child(text.goals.empty),
                )
                .child(
                    div()
                        .text_color(theme::muted())
                        .child(text.goals.empty_detail),
                )
                .into_any_element();
        }
        let blocks = self.blocks();
        let last = plans.len() - 1;
        let mut cards = Vec::new();
        for (i, (goal, plan)) in plans.iter().enumerate() {
            let card = self.goal_card(model, goal, plan, (i > 0, i < last), cx);
            cards.push(rise(blocks.step(i), card).flex_shrink_0());
        }
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(
                v_flex()
                    .id("goal-cards")
                    .size_full()
                    .p_6()
                    .gap(px(14.))
                    .children(cards)
                    .overflow_y_scroll()
                    .track_scroll(&self.goal_view.cards),
            )
            .vertical_scrollbar(&self.goal_view.cards)
            .into_any_element()
    }

    /// `movable`: up, then down.
    fn goal_card(
        &self,
        model: &Model,
        goal: &Goal,
        plan: &Plan,
        movable: (bool, bool),
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let text = self.text();
        let avatar = goal.avatar;
        let mut arrows = Vec::new();
        for (id, icon, label, up, on) in [
            (
                "up",
                IconName::ChevronUp,
                text.goals.move_up,
                true,
                movable.0,
            ),
            (
                "down",
                IconName::ChevronDown,
                text.goals.move_down,
                false,
                movable.1,
            ),
        ] {
            arrows.push(
                Button::new(id)
                    .ghost()
                    .small()
                    .icon(Icon::new(icon))
                    .tooltip(label)
                    .disabled(!on)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.engine.model().move_goal(avatar, up);
                        cx.notify();
                    })),
            );
        }
        let newcomer = Character::newcomer(avatar);
        let priced = model.prices.contains_key(&avatar);
        let character = model.roster.character(avatar);
        let character = character.or(priced.then_some(&newcomer));
        // The talents set may be those of another element.
        let character = character.filter(|c| c.depot == goal.depot);
        let editing = self.goal_view.editing == Some(avatar);
        let edit = Button::new("edit")
            .ghost()
            .small()
            .icon(Icon::new(IconName::Pencil))
            .tooltip(text.goals.edit_goal)
            .selected(editing)
            .disabled(character.is_none())
            .on_click(cx.listener(move |this, _, _, cx| {
                this.goal_view.editing = (!editing).then_some(avatar);
                cx.notify();
            }));
        let rows = character.filter(|_| editing);
        let rows = rows.map(|c| self.goal_rows(model, c, goal, cx));
        v_flex()
            .id(("goal", avatar))
            .flex_shrink_0()
            .p(px(16.))
            .gap(px(14.))
            .rounded(px(10.))
            .border_1()
            .border_color(theme::border())
            .bg(theme::raised())
            .child(
                h_flex()
                    .gap(px(12.))
                    .child(
                        h_flex()
                            .id("open")
                            .flex_1()
                            .min_w_0()
                            .gap(px(12.))
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.character_view.shown = Some(avatar);
                                this.go(Page::Characters, window, cx);
                            }))
                            .child(self.face(avatar, 44.))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(16.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(self.name_of(avatar)),
                                    )
                                    .child(small_text(self.goal_summary(model, goal)).truncate()),
                            ),
                    )
                    .child(self.goal_state(plan))
                    .child(
                        h_flex()
                            .child(edit)
                            .children(arrows)
                            .child(self.remove_goal(avatar, cx)),
                    ),
            )
            .children(rows)
            .child(self.need_tiles(model, plan))
    }

    fn remove_goal(&self, avatar: u64, cx: &mut Context<Self>) -> impl IntoElement {
        Button::new("remove")
            .ghost()
            .small()
            .icon(Icon::new(IconName::X))
            .tooltip(self.text().goals.remove_goal)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.engine.model().remove_goal(avatar);
                cx.notify();
            }))
    }

    /// Only what changes: "Level 80 → 90 · Talents 6/6/6 → 9/9/9".
    fn goal_summary(&self, model: &Model, goal: &Goal) -> String {
        let text = self.text();
        let newcomer = Character::newcomer(goal.avatar);
        let c = model.roster.character(goal.avatar).unwrap_or(&newcomer);
        let mut parts = Vec::new();
        let level = goal.level.max(goal.least_level());
        if level > c.level {
            parts.push(format!("{} {} → {level}", text.full_level, c.level));
        }
        let from = c.base_talents;
        let to: [u32; 3] = std::array::from_fn(|i| goal.talents[i].max(from[i]));
        if goal.depot == c.depot && from != to {
            let list = |levels: [u32; 3]| levels.map(|l| l.to_string()).join("/");
            parts.push(format!(
                "{} {} → {}",
                text.goals.talents,
                list(from),
                list(to)
            ));
        }
        if let Some(wanted) = goal.weapon
            && let Some(weapon) = model.roster.weapon_by_guid(wanted.guid)
            && wanted.level > weapon.level
        {
            let name = self.names.weapon(weapon.id);
            parts.push(format!("{name} {} → {}", weapon.level, wanted.level));
        }
        parts.join(" · ")
    }

    fn goal_state(&self, plan: &Plan) -> Div {
        let text = self.text();
        let missing = plan.missing().count();
        let (color, label) = match missing {
            _ if plan.reached() => (theme::muted(), text.goals.goal_reached.to_owned()),
            0 => (theme::green(), text.goals.can_be_raised.to_owned()),
            _ => (theme::secondary(), text.missing(missing)),
        };
        h_flex()
            .flex_shrink_0()
            .gap(px(7.))
            .text_size(px(12.))
            .text_color(color)
            .when(missing == 0 && !plan.reached(), |this| {
                this.child(Icon::new(IconName::Check).size(px(14.)))
            })
            .child(label)
    }

    fn need_tiles(&self, model: &Model, plan: &Plan) -> impl IntoElement {
        let tiles = plan.needs.iter().map(|need| self.need_tile(model, need));
        h_flex().flex_wrap().gap(px(8.)).children(tiles)
    }

    fn need_tile(&self, model: &Model, need: &Need) -> impl IntoElement {
        let text = self.text();
        let name = self
            .names
            .material(need.item)
            .or_else(|| {
                // An item of the next version: its kind is all there is to say.
                let mut prices = model.prices.values();
                Some(text.kind(prices.find_map(|price| price.kind(need.item))?))
            })
            .unwrap_or_default()
            .to_owned();
        let books = planner::experience(need.item).map(|for_weapon| match for_weapon {
            true => text.goals.weapon_exp,
            false => text.goals.character_exp,
        });
        let label = books.map_or_else(|| name.clone(), str::to_owned);
        let hint = match books {
            Some(_) => text.counted_in(&name),
            None => name,
        };
        let done = need.missing() == 0;
        let count = format!(
            "{} / {}",
            text.number((need.owned + need.crafted) as f64),
            text.number(need.needed as f64)
        );
        h_flex()
            .id(("need", need.item))
            .w(px(if need.item == MORA {
                MORA_WIDTH
            } else {
                TILE.0
            }))
            .h(px(TILE.1))
            .px(px(8.))
            .gap(px(10.))
            .rounded(px(8.))
            .border_1()
            .border_color(theme::border())
            .bg(theme::background())
            .child(material_picture(need.item, 38.))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(11.))
                            .text_color(theme::muted())
                            .child(label),
                    )
                    .child(
                        h_flex()
                            .gap(px(6.))
                            .items_baseline()
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .when(done, |this| this.text_color(theme::green()))
                                    .child(count),
                            )
                            .children((need.crafted > 0).then(|| {
                                div()
                                    .truncate()
                                    .text_size(px(10.))
                                    .text_color(theme::muted())
                                    .child(text.to_craft(need.crafted))
                            })),
                    ),
            )
            .tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx))
    }

    /// The first goals, on the overview. Nothing without any.
    pub(super) fn next_goals(
        &self,
        model: &Model,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement> {
        let text = self.text();
        let plans = model.plans();
        if plans.is_empty() {
            return None;
        }
        let open = |id: ElementId, cx: &mut Context<Self>| {
            h_flex()
                .id(id)
                .cursor_pointer()
                .on_click(cx.listener(|this, _, window, cx| this.go(Page::Goals, window, cx)))
        };
        let mut rows = Vec::new();
        for (goal, plan) in plans.iter().take(SHOWN_GOALS) {
            let missing: Vec<&Need> = plan.missing().collect();
            let more = missing.len().saturating_sub(SHOWN_NEEDS);
            let needs = missing.iter().take(SHOWN_NEEDS).map(|need| {
                v_flex()
                    .items_center()
                    .gap(px(1.))
                    .child(material_picture(need.item, 30.))
                    .child(
                        div()
                            .text_size(px(10.))
                            .text_color(theme::muted())
                            .child(text.short(need.missing())),
                    )
            });
            let needs = h_flex()
                .gap(px(8.))
                .children(needs)
                .children((more > 0).then(|| small_text(format!("+{more}"))));
            rows.push(
                open(("next-goal", goal.avatar).into(), cx)
                    .py(px(8.))
                    .gap_3()
                    .items_start()
                    .border_b_1()
                    .border_color(theme::border())
                    .child(self.face(goal.avatar, 32.))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(6.))
                            .child(
                                h_flex()
                                    .justify_between()
                                    .gap_2()
                                    .child(
                                        div().min_w_0().truncate().child(self.name_of(goal.avatar)),
                                    )
                                    .child(self.goal_state(plan)),
                            )
                            .when(!missing.is_empty(), |this| this.child(needs)),
                    ),
            );
        }
        let all = open("open-goals".into(), cx)
            .text_color(theme::muted())
            .hover(|style| style.text_color(theme::text()))
            .child(plans.len().to_string())
            .into_any_element();
        let title = title_row(text.menu.to_do, Some(all));
        Some(v_flex().child(title).children(rows))
    }

    /// On a character's page: the levels wanted, and what they take.
    pub(super) fn goal_editor(
        &self,
        model: &Model,
        c: &Character,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let text = self.text();
        let unknown = model.prices.contains_key(&c.avatar);
        if !unknown && !planner::can_raise(c.avatar) {
            return div().into_any_element();
        }
        let body = v_flex().px(px(MARGIN)).gap(px(12.));
        // The talents of another element are no longer the ones on display.
        let Some(goal) = model.goal(c.avatar).filter(|g| g.depot == c.depot) else {
            let new = if unknown {
                first_goal(c)
            } else {
                Goal::new(&model.roster, c)
            };
            // After the goals already set, which take from the bag first.
            let needs = unknown.then(|| {
                let goals = [&model.goals[..], std::slice::from_ref(&new)].concat();
                let plan = planner::plan(&goals, &model.roster, &model.prices).pop();
                let plan = plan.unwrap_or_default();
                let summary = small_text(self.goal_summary(model, &new));
                v_flex()
                    .gap(px(12.))
                    .child(summary)
                    .child(self.need_tiles(model, &plan))
            });
            let button = Button::new("set-goal")
                .small()
                .icon(Icon::new(IconName::Target))
                .label(text.goals.set_goal)
                .on_click(cx.listener(move |this, _, _, cx| this.set_goal(new.clone(), cx)));
            return v_flex()
                .flex_shrink_0()
                .child(heading(text.goals.goal, String::new()))
                .child(body.children(needs).child(h_flex().child(button)))
                .into_any_element();
        };
        let plans = model.plans();
        let plan = plans.into_iter().find(|(g, _)| g.avatar == c.avatar);
        let plan = plan.map(|(_, plan)| plan).unwrap_or_default();

        let rows = self.goal_rows(model, c, goal, cx);
        v_flex()
            .id("goal")
            .flex_shrink_0()
            .child(
                h_flex()
                    .justify_between()
                    .pr(px(MARGIN))
                    .child(heading(text.goals.goal, String::new()))
                    .child(
                        h_flex()
                            .pt(px(18.))
                            .gap_2()
                            .child(self.goal_state(&plan))
                            .child(self.remove_goal(c.avatar, cx)),
                    ),
            )
            .child(body.child(rows).child(self.need_tiles(model, &plan)))
            .into_any_element()
    }

    /// The levels wanted, to be changed on either page.
    fn goal_rows(&self, model: &Model, c: &Character, goal: &Goal, cx: &mut Context<Self>) -> Div {
        let text = self.text();
        let mut rows = vec![self.goal_row(
            Icon::new(IconName::User).size(px(18.)).into_any_element(),
            text.full_level,
            self.level_chips("level", c.level, goal.level, 90, goal, set_level, cx),
        )];
        if model.prices.contains_key(&c.avatar) || planner::has_talents(c.depot) {
            let mut steppers = Vec::new();
            for i in 0..c.base_talents.len() {
                steppers.push(self.talent_stepper(c, goal, i, cx).into_any_element());
            }
            rows.push(
                self.goal_row(
                    Icon::new(IconName::Sparkles)
                        .size(px(18.))
                        .into_any_element(),
                    text.goals.talents,
                    h_flex().gap(px(22.)).children(steppers).into_any_element(),
                ),
            );
        }
        if let Some(wanted) = goal.weapon
            && let Some(weapon) = model.roster.weapon_by_guid(wanted.guid)
            && let Some(cap) = planner::weapon_cap(weapon.id)
        {
            rows.push(
                self.goal_row(
                    picture("weapons", weapon.id)
                        .size(px(28.))
                        .into_any_element(),
                    text.weapon,
                    self.level_chips(
                        "weapon",
                        weapon.level,
                        wanted.level,
                        cap,
                        goal,
                        set_weapon,
                        cx,
                    ),
                ),
            );
        }
        let least = goal.least_level();
        let warning =
            (least > goal.level.max(c.level)).then(|| small_text(text.talents_need(least)));
        v_flex().gap(px(12.)).children(rows).children(warning)
    }

    fn set_goal(&mut self, goal: Goal, cx: &mut Context<Self>) {
        self.engine.model().set_goal(goal);
        cx.notify();
    }

    fn goal_row(&self, icon: AnyElement, label: &'static str, choice: AnyElement) -> Div {
        h_flex()
            .min_h(px(32.))
            .gap(px(10.))
            .child(
                h_flex()
                    .size(px(28.))
                    .justify_center()
                    .text_color(theme::muted())
                    .child(icon),
            )
            .child(div().w(px(76.)).text_color(theme::secondary()).child(label))
            .child(choice)
    }

    /// The level now, then where each ascension stops.
    #[allow(clippy::too_many_arguments)]
    fn level_chips(
        &self,
        id: &'static str,
        now: u32,
        wanted: u32,
        cap: u32,
        goal: &Goal,
        set: fn(&mut Goal, u32),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let above = LEVEL_CAPS.into_iter().filter(|l| *l > now && *l <= cap);
        let mut chips = Vec::new();
        for level in [now].into_iter().chain(above) {
            let mut goal = goal.clone();
            set(&mut goal, level);
            chips.push(
                chip(level.to_string(), level == wanted.max(now))
                    .on_click(cx.listener(move |this, _, _, cx| this.set_goal(goal.clone(), cx))),
            );
        }
        h_flex()
            .id(id)
            .gap(px(2.))
            .children(chips)
            .into_any_element()
    }

    fn talent_stepper(
        &self,
        c: &Character,
        goal: &Goal,
        i: usize,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let now = c.base_talents[i];
        let wanted = goal.talents[i].max(now);
        let step = |id: &'static str, icon, level: u32, on: bool, cx: &mut Context<Self>| {
            let mut goal = goal.clone();
            goal.talents[i] = level;
            Button::new(id)
                .ghost()
                .xsmall()
                .icon(Icon::new(icon))
                .disabled(!on)
                .on_click(cx.listener(move |this, _, _, cx| this.set_goal(goal.clone(), cx)))
        };
        h_flex()
            .id(("talent", i))
            .gap(px(4.))
            .child(self.talent_picture(c, i).size(px(26.)))
            .child(step("less", IconName::Minus, wanted - 1, wanted > now, cx))
            .child(
                div()
                    .min_w(px(20.))
                    .text_center()
                    .font_weight(FontWeight::SEMIBOLD)
                    .when(wanted == now, |this| this.text_color(theme::muted()))
                    .child(wanted.to_string()),
            )
            .child(step(
                "more",
                IconName::Plus,
                wanted + 1,
                wanted < TALENT_CAP,
                cx,
            ))
    }
}

fn set_level(goal: &mut Goal, level: u32) {
    goal.level = level;
}

fn set_weapon(goal: &mut Goal, level: u32) {
    if let Some(weapon) = &mut goal.weapon {
        weapon.level = level;
    }
}

fn material_picture(item: u64, size: f32) -> impl IntoElement {
    let stars = materials::material(item).map_or(1, |m| m.stars);
    // Mora has no place in the table of the bag.
    let stars = if item == MORA { 3 } else { stars };
    div()
        .flex_shrink_0()
        .size(px(size))
        .rounded(px(6.))
        .bg(star_color(stars as u8).opacity(0.16))
        .map(|this| {
            if item == MORA || materials::material(item).is_some() {
                return this.child(picture("materials", item).size(px(size)));
            }
            // An item of the next version has no picture yet.
            let icon = Icon::new(IconName::Gem).size(px(size * 0.45));
            this.flex()
                .items_center()
                .justify_center()
                .text_color(theme::muted())
                .child(icon)
        })
}
