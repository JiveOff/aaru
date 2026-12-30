//! Characters page: list on the left, details on the right.

use aaru_core::account::gear::{self, Stat};
use aaru_core::account::roster::{self, Artifact, Character, Roster, Sort};
use aaru_core::combat::origins::Origin;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};

use super::*;

const HERO_HEIGHT: f32 = 430.;
const ART: (f32, f32) = (1400., 700.);
/// The artwork comes from the right.
const ART_SLIDE: f32 = 48.;
pub(super) const MARGIN: f32 = 32.;
/// Below this, the gear wraps onto two rows.
const WIDE_WINDOW: f32 = 1380.;
const SHOWN_FIGHTS: usize = 12;
const LEVEL_CAPS: [u32; 7] = [20, 40, 50, 60, 70, 80, 90];
pub(super) const AFFINITIES: [Affinity; 7] = [
    Affinity::Pyro,
    Affinity::Hydro,
    Affinity::Anemo,
    Affinity::Electro,
    Affinity::Dendro,
    Affinity::Cryo,
    Affinity::Geo,
];

/// What the Characters page shows.
#[derive(Default)]
pub(super) struct CharacterView {
    /// Displayed character; otherwise the first in the list.
    pub(super) shown: Option<u64>,
    /// The one lent by the game, and not the player's own.
    pub(super) lent: bool,
    /// What the site says of the characters shown so far.
    pub(super) sheets: RefCell<Sheets>,
    /// Talent or constellation described.
    pub(super) talent: usize,
    /// Only this element.
    pub(super) affinity: Option<Affinity>,
}

impl Stats {
    pub(super) fn characters(
        &self,
        model: &Model,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if model.roster.characters.is_empty() && self.upcoming(model).next().is_none() {
            return self.nothing_yet(IconName::Users, self.text().characters.empty);
        }
        let list = self.sorted(model, self.character_view.affinity, cx);
        let selected = self
            .character_view
            .shown
            .and_then(|id| match self.character_view.lent {
                true => model.roster.played(id),
                false => model.roster.character(id),
            })
            .or(list.first().copied());
        let upcoming = self.upcoming_sheet(model, cx);
        let selected = selected.filter(|_| upcoming.is_none());
        let wide = inner_size(window).width >= px(WIDE_WINDOW);
        h_flex()
            .size_full()
            .items_start()
            .child(self.list(model, &list, selected, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .children(upcoming)
                    .children(selected.map(|c| self.sheet(model, c, wide, cx))),
            )
            .into_any_element()
    }

    /// Changes the character on display, the first in the list by default.
    pub(super) fn select(&mut self, character: Option<u64>, cx: &mut Context<Self>) {
        self.pick(character, false, cx);
    }

    fn pick(&mut self, character: Option<u64>, lent: bool, cx: &mut Context<Self>) {
        if (self.character_view.shown, self.character_view.lent) != (character, lent) {
            self.character_view.shown = character;
            self.character_view.lent = lent;
            self.character_view.talent = 0;
            self.change_sheet();
        }
        cx.notify();
    }

    /// Opens the page of the character being played: the lent one, if there is one.
    pub(super) fn open_played(&mut self, avatar: u64, window: &mut Window, cx: &mut Context<Self>) {
        let played = self.engine.model().roster.played(avatar).map(|c| c.lent);
        self.character_view.shown = Some(avatar);
        self.character_view.lent = played == Some(true);
        self.go(Page::Characters, window, cx);
    }

    /// Those lent for now, then the current team, then the order chosen.
    pub(super) fn sorted<'a>(
        &self,
        model: &'a Model,
        only: Option<Affinity>,
        cx: &App,
    ) -> Vec<&'a Character> {
        let team = model.combat.team_avatars();
        let search = self.query(cx);
        let all = model.roster.lent().chain(&model.roster.characters);
        let mut list: Vec<&Character> = all
            .filter(|c| only.is_none() || affinity(c) == only)
            .filter(|c| self.names.avatar(c.avatar).to_lowercase().contains(&search))
            .collect();
        let lent: Vec<u64> = model.roster.lent().map(|c| c.avatar).collect();
        list.sort_by_key(|c| {
            let place = team.iter().position(|id| *id == c.avatar);
            let place = place.filter(|_| c.lent || !lent.contains(&c.avatar));
            (
                place.unwrap_or(usize::MAX),
                c.sort_key(self.settings.characters_by),
            )
        });
        list
    }

    fn list(
        &self,
        model: &Model,
        list: &[&Character],
        selected: Option<&Character>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let mut filters = vec![
            chip(self.text().all, self.character_view.affinity.is_none())
                .px(px(7.))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.character_view.affinity = None;
                    this.select(None, cx);
                }))
                .into_any_element(),
        ];
        for affinity in AFFINITIES {
            let active = self.character_view.affinity == Some(affinity);
            filters.push(
                press(self.text().element(affinity), self.text().element(affinity))
                    .size(px(26.))
                    .justify_center()
                    .rounded(px(5.))
                    .when(active, |this| this.bg(theme::selected()))
                    .when(self.character_view.affinity.is_some() && !active, |this| {
                        this.opacity(0.45)
                    })
                    .hover(|style| style.bg(theme::hover()).opacity(1.))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.character_view.affinity = (!active).then_some(affinity);
                        this.select(None, cx);
                    }))
                    .child(element_icon(affinity, 18.))
                    .into_any_element(),
            );
        }
        let team = model.combat.team_avatars();
        let (mut mates, mut rows) = (Vec::new(), Vec::new());
        for c in list {
            let avatar = c.avatar;
            let is_shown = selected.is_some_and(|s| std::ptr::eq(s, *c));
            // The player's own waits while a lent one plays.
            let plays = model.roster.played(avatar);
            if team.contains(&avatar) && plays.is_some_and(|p| std::ptr::eq(p, *c)) {
                let on_field = model.combat.on_field == Some(avatar);
                mates.push(self.mate(c, is_shown, on_field, cx));
                continue;
            }
            rows.push(
                character_row(avatar, self.names.avatar(avatar), is_shown)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select(Some(avatar), cx);
                    }))
                    .child(portrait(avatar, 30.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .child(self.names.avatar(avatar)),
                    )
                    .children(affinity(c).map(|a| element_icon(a, 16.)))
                    .child(
                        div()
                            // Levels of one or two digits: the icons stay aligned.
                            .min_w(px(16.))
                            .text_right()
                            .text_size(px(12.))
                            .text_color(theme::muted())
                            .child(c.level.to_string()),
                    ),
            );
        }
        let text = self.text();
        let title = |label: &'static str| list_title(label.to_owned()).into_any_element();
        let mut content = self.upcoming_rows(model, cx);
        if !mates.is_empty() {
            content.push(title(text.characters.current_team));
            let grid = div().grid().grid_cols(2).gap(px(6.)).children(mates);
            content.push(grid.flex_shrink_0().into_any_element());
        }
        if !rows.is_empty() {
            content.push(self.others_title(content.is_empty(), cx).into_any_element());
        }
        // The filters above already leave room for a title.
        if !content.is_empty() {
            let title = content.remove(0);
            content.insert(0, div().mt(px(-8.)).child(title).into_any_element());
        }
        content.extend(rows.into_iter().map(IntoElement::into_any_element));
        let filters = h_flex()
            .flex_shrink_0()
            .justify_between()
            .px_3()
            .py(px(7.))
            .border_b_1()
            .border_color(theme::border())
            .children(filters);
        let owned = !model.roster.characters.is_empty();
        let tools = owned.then(|| self.good_icons(export::CHARACTERS, cx).into_any_element());
        self.side_list_with(content, tools, Some(filters.into_any_element()))
    }

    /// Above those who are not in the team, or above everyone when there is no team.
    fn others_title(&self, everyone: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let text = self.text();
        let label = if everyone {
            text.menu.characters
        } else {
            text.characters.everyone_else
        };
        h_flex()
            .flex_shrink_0()
            .justify_between()
            .child(list_title(label.to_owned()))
            .child(over_scrollbar(self.order_button(cx), px(CONTROL)))
    }

    /// Chooses the order of the characters who are not in the team.
    fn order_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let text = &self.text().characters;
        let current = self.settings.characters_by;
        let choices = Sort::ALL.map(|sort| {
            let label = match sort {
                Sort::Release => text.by_release,
                Sort::Level => text.by_level,
                Sort::Rarity => text.by_rarity,
                Sort::Friendship => text.by_friendship,
            };
            (sort, label)
        });
        let stats = cx.entity();
        Button::new("sort-characters")
            .quiet()
            .icon(Icon::new(IconName::ArrowDownWideNarrow))
            .tooltip(text.sort)
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                choices.iter().fold(menu, |menu, &(sort, label)| {
                    let stats = stats.clone();
                    menu.item(PopupMenuItem::new(label).checked(sort == current).on_click(
                        move |_, _, cx| {
                            stats.update(cx, |this, cx| {
                                this.settings.characters_by = sort;
                                this.save();
                                cx.notify();
                            });
                        },
                    ))
                })
            })
    }

    /// A team member, larger than the others.
    fn mate(
        &self,
        c: &Character,
        active: bool,
        on_field: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (avatar, lent) = (c.avatar, c.lent);
        let color = tint(c);
        let text = self.text();
        press_column(("mate", avatar), self.names.avatar(avatar))
            .min_w_0()
            .p(px(10.))
            .rounded(px(8.))
            .border_1()
            .border_color(if active { color } else { theme::border() })
            .bg(if active {
                theme::selected()
            } else {
                theme::raised()
            })
            .hover(|style| style.border_color(color))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.pick(Some(avatar), lent, cx);
            }))
            .child(
                h_flex()
                    .items_start()
                    .justify_between()
                    .child(
                        div()
                            .size(px(50.))
                            .rounded_full()
                            .border_2()
                            .border_color(color)
                            .child(portrait(avatar, 46.)),
                    )
                    .children(affinity(c).map(|a| element_icon(a, 18.))),
            )
            .child(
                div()
                    .mt(px(7.))
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .child(self.names.avatar(avatar)),
            )
            .child(
                h_flex()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(if on_field { color } else { theme::muted() })
                            .child(if on_field {
                                text.on_field.to_owned()
                            } else {
                                format!("{} {}", text.level, c.level)
                            }),
                    )
                    .when(lent, |this| this.child(trial_tag(text.characters.trial))),
            )
            .into_any_element()
    }

    fn sheet(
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
                .child(self.hero(c))
                .child(rise(blocks.step(2), self.path(c)))
                .child(rise(blocks.step(3), self.stats(c)))
                // Nothing to raise on a character that goes back.
                .when(!c.lent, |this| {
                    this.child(rise(blocks.step(4), self.goal_editor(model, c, cx)))
                })
                .child(self.equipment(&model.roster, c, wide))
                .when(!c.lent, |this| {
                    this.child(rise(blocks.step(7), self.recent_fights(model, c, cx)))
                })
                .children(
                    self.skills(model, c, cx)
                        .map(|skills| rise(blocks.step(8), skills)),
                )
                .overflow_y_scrollbar(),
        )
    }

    fn hero(&self, c: &Character) -> impl IntoElement {
        let text = self.text();
        let stars = gear::avatar_stars(c.avatar).unwrap_or_default();
        let cap = LEVEL_CAPS.get(c.ascension as usize).copied();
        let cap = cap.unwrap_or(c.level).max(c.level);
        let level = if cap > c.level {
            format!("{} {} / {cap}", text.full_level, c.level)
        } else {
            format!("{} {}", text.full_level, c.level)
        };
        self.banner(
            picture("splash", c.avatar),
            stars,
            self.names.avatar(c.avatar),
            affinity(c),
            vec![
                level,
                if c.lent {
                    text.characters.trial.to_owned()
                } else {
                    format!("{} {}", text.characters.friendship, c.friendship)
                },
            ],
        )
    }

    /// The artwork, and the name over it.
    pub(super) fn banner(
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

    /// Constellations joined by a line, then talents.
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

    fn stats(&self, c: &Character) -> impl IntoElement {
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

    fn recent_fights(
        &self,
        model: &Model,
        c: &Character,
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
                            .text_color(theme::muted())
                            .child(clock(at, "%d/%m  %H:%M")),
                    )
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_2()
                            .child(div().min_w_0().truncate().child(enemies))
                            .children(self.mode_tag(fight)),
                    )
                    .child(h_flex().w(px(100.)).gap(px(2.)).children(others))
                    .child(bar((part.damage / tally.total.max(1.0)) as f32, color))
                    .child(cell(80.).child(text.number(part.damage)))
                    .child(cell(64.).child(text.number(part.damage / tally.seconds.max(1.0))))
                    .child(cell(56.).child(text.percent(part.damage / tally.total.max(1.0))))
                    .child(
                        cell(72.).child(text.percent(part.crits as f64 / part.hits.max(1) as f64)),
                    )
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
                        .child(div().w(px(96.)).child(text.when))
                        .child(div().flex_1().child(text.enemies))
                        .child(div().w(px(100.)).child(text.team))
                        .child(div().flex_1().child(text.share))
                        .child(cell(80.).child(text.damage))
                        .child(cell(64.).child(text.dps))
                        .child(cell(56.))
                        .child(cell(72.).child(text.crits))
                        .child(cell(80.).child(text.best)),
                )
                .children(rows)
            })
    }
}

pub(super) fn affinity(c: &Character) -> Option<Affinity> {
    gear::depot(c.depot)?.element()
}

/// A row of the list of characters.
pub(super) fn character_row(avatar: u64, name: String, active: bool) -> Press {
    press(("character", avatar), name)
        .h(px(40.))
        .flex_shrink_0()
        .px_2()
        .gap(px(10.))
        .rounded(px(6.))
        .hover(|style| style.bg(theme::hover()))
        .when(active, |this| this.bg(theme::selected()))
}

pub(super) fn list_title(label: String) -> Div {
    div()
        .px_2()
        .pt(px(8.))
        .pb(px(6.))
        .text_size(px(11.))
        .text_color(theme::muted())
        .child(label)
}

/// A square button at the very right of a list, where the scroll bar, even hidden, would
/// take the clicks. Drawn after it, but still cut where the list ends, unlike `deferred`.
fn over_scrollbar(button: impl IntoElement, side: Pixels) -> impl IntoElement {
    let button = div().block_mouse_except_scroll().child(button);
    let mut button = button.into_any_element();
    let place = move |bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App| {
        button.layout_as_root(bounds.size.into(), window, cx);
        let mask = window.content_mask();
        window.defer_draw(button, bounds.origin, 0, Some(mask));
    };
    canvas(place, |_, (), _, _| {}).size(side).flex_shrink_0()
}

/// On a character lent by a quest, a domain or a trial event.
pub(super) fn trial_tag(label: &'static str) -> Div {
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

/// The colour of their element.
pub(super) fn tint(c: &Character) -> Hsla {
    affinity(c).map_or_else(theme::muted, theme::element)
}

pub(super) fn heading(title: &'static str, detail: String) -> impl IntoElement {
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
