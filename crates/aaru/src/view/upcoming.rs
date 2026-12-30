//! The characters of the next version, when the setting is on: above the team on the
//! Characters page, with what they do and what raising them takes. Asked to
//! api.lunaris.moe, and forgotten when Aaru closes or the setting is turned off.

use std::collections::HashMap;

use aaru_core::account::planner::{Goal, TALENT_CAP};
use aaru_core::account::roster::Character;
use aaru_core::account::upcoming::{self, Next, Upcoming};
use aaru_core::account::wiki::{self, Sheet};
use aaru_core::online::images::{UPCOMING_AVATARS, UPCOMING_SPLASH, UPCOMING_TALENTS};

use super::characters::{MARGIN, character_row, heading, list_title};
use super::*;

/// Aims of a goal by default: the last levels of the talents cost far more.
const WANTED: (u32, u32) = (90, 9);

#[derive(Default)]
pub(super) struct Soon {
    next: Option<Rc<Next>>,
    failed: bool,
    /// Asks for the list; dropping it stops the search.
    search: Option<Task<()>>,
    pages: RefCell<HashMap<u64, Page>>,
}

#[derive(Clone)]
enum Page {
    Asked,
    Found(Rc<Sheet>),
    Failed,
}

impl Stats {
    /// Follows the setting and the language: asks for the list, or forgets it all.
    pub(super) fn look_for_upcoming(&mut self, cx: &mut Context<Self>) {
        self.soon = Soon::default();
        self.engine.model().prices.clear();
        if !self.settings.upcoming {
            return;
        }
        let lang = self.settings.language;
        self.soon.search = Some(cx.spawn(async move |this, cx| {
            let answer = cx
                .background_spawn(async move { upcoming::ask(lang) })
                .await;
            let _ = this.update(cx, |this, cx| {
                match answer {
                    Ok(next) => this.soon.next = Some(Rc::new(next)),
                    Err(_) => this.soon.failed = true,
                }
                cx.notify();
            });
        }));
    }

    /// Those the player does not have.
    pub(super) fn upcoming<'a>(&'a self, model: &'a Model) -> impl Iterator<Item = &'a Upcoming> {
        let all = self.soon.next.iter().flat_map(|next| &next.characters);
        all.filter(|c| model.roster.character(c.avatar).is_none())
    }

    fn known_upcoming(&self, avatar: u64) -> Option<&Upcoming> {
        let next = self.soon.next.as_ref()?;
        next.characters.iter().find(|c| c.avatar == avatar)
    }

    pub(super) fn name_of(&self, avatar: u64) -> String {
        let upcoming = self.known_upcoming(avatar);
        upcoming.map_or_else(|| self.names.avatar(avatar), |c| c.name.clone())
    }

    /// `portrait`, for any character.
    pub(super) fn face(&self, avatar: u64, size: f32) -> AnyElement {
        match self.known_upcoming(avatar) {
            Some(c) => round(picture(UPCOMING_AVATARS, &c.icon), size).into_any_element(),
            None => portrait(avatar, size).into_any_element(),
        }
    }

    /// The image of one of the three talents that can be raised.
    pub(super) fn talent_picture(&self, c: &Character, slot: usize) -> Arriving {
        if let Some(Page::Found(sheet)) = self.soon.pages.borrow().get(&c.avatar) {
            let talent = sheet.skills.iter().find(|t| t.slot == Some(slot));
            return picture(UPCOMING_TALENTS, talent.map_or("", |t| &t.icon));
        }
        picture("skills", format!("{}_{slot}", c.depot))
    }

    /// The goals need the price of these characters.
    pub(super) fn ask_prices(&self, model: &Model, cx: &mut Context<Self>) {
        for goal in &model.goals {
            if self.upcoming(model).any(|c| c.avatar == goal.avatar) {
                self.page_of(model, goal.avatar, cx);
            }
        }
    }

    /// Asked for the first time it is needed.
    fn page_of(&self, model: &Model, avatar: u64, cx: &mut Context<Self>) -> Page {
        if let Some(page) = self.soon.pages.borrow().get(&avatar) {
            return page.clone();
        }
        let Some(next) = self.soon.next.clone() else {
            return Page::Failed;
        };
        self.soon.pages.borrow_mut().insert(avatar, Page::Asked);
        let lang = self.settings.language;
        let lumine = model.roster.character(wiki::LUMINE).is_some();
        let data = Next::clone(&next);
        let answer = cx
            .background_spawn(async move { upcoming::ask_character(&data, avatar, lang, lumine) });
        cx.spawn(async move |this, cx| {
            let answer = answer.await;
            let _ = this.update(cx, |this, cx| {
                // Turned off, or asked again in another language since.
                let current = this.soon.next.as_ref();
                if !current.is_some_and(|current| Rc::ptr_eq(current, &next)) {
                    return;
                }
                let page = match answer {
                    Ok(page) => {
                        if let Some(price) = page.price {
                            this.engine.model().prices.insert(avatar, price);
                        }
                        Page::Found(Rc::new(page.sheet))
                    }
                    Err(_) => Page::Failed,
                };
                this.soon.pages.borrow_mut().insert(avatar, page);
                cx.notify();
            });
        })
        .detach();
        Page::Asked
    }

    /// Rows for the list of characters, with their title.
    pub(super) fn upcoming_rows(&self, model: &Model, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let text = self.text();
        let title = |label: String| list_title(label).into_any_element();
        if self.soon.failed {
            return vec![
                title(text.characters.upcoming.into()),
                h_flex()
                    .px_2()
                    .pb(px(6.))
                    .gap_2()
                    .justify_between()
                    .child(small(text.characters.no_upcoming).min_w_0())
                    .child(
                        Button::new("ask-upcoming")
                            .framed()
                            .label(text.characters.try_again)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.look_for_upcoming(cx);
                                cx.notify();
                            })),
                    )
                    .into_any_element(),
            ];
        }
        let search = self.query(cx);
        let mut rows = Vec::new();
        for c in self.upcoming(model) {
            let shown =
                self.character_view.affinity.is_none() || c.element == self.character_view.affinity;
            if !shown || !c.name.to_lowercase().contains(&search) {
                continue;
            }
            let avatar = c.avatar;
            let stars = "★".repeat(c.stars as usize);
            rows.push(
                character_row(
                    avatar,
                    c.name.clone(),
                    self.character_view.shown == Some(avatar),
                )
                .on_click(cx.listener(move |this, _, _, cx| this.select(Some(avatar), cx)))
                .child(self.face(avatar, 30.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .font_weight(FontWeight::MEDIUM)
                        .child(c.name.clone()),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .text_size(px(11.))
                        .text_color(theme::yellow())
                        .child(stars),
                )
                .children(c.element.map(|e| element_icon(e, 16.)))
                .into_any_element(),
            );
        }
        if !rows.is_empty() {
            let next = self.soon.next.as_ref();
            let version = next.and_then(|next| next.version.as_ref());
            let label = match version {
                Some(version) => format!("{} · {version}", text.characters.upcoming),
                None => text.characters.upcoming.to_owned(),
            };
            rows.insert(0, title(label));
        }
        rows
    }

    /// The details of the character chosen, if they are one of these.
    pub(super) fn upcoming_sheet(
        &self,
        model: &Model,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let c = self
            .upcoming(model)
            .find(|c| Some(c.avatar) == self.character_view.shown)?;
        let text = self.text();
        let blocks = self.sheet_blocks();
        let avatar = c.avatar;
        let content = match self.page_of(model, avatar, cx) {
            Page::Asked => small(text.characters.asking_upcoming).into_any_element(),
            Page::Failed => h_flex()
                .gap_3()
                .child(small(text.characters.no_upcoming))
                .child(
                    Button::new("ask-again")
                        .framed()
                        .label(text.characters.try_again)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.soon.pages.borrow_mut().remove(&avatar);
                            cx.notify();
                        })),
                )
                .into_any_element(),
            Page::Found(sheet) => {
                // Described as they will be once raised.
                let mut raised = Character::newcomer(avatar);
                raised.constellations = sheet.constellations.len();
                raised.talents = [TALENT_CAP; 3];
                let color = c.element.map_or_else(theme::muted, theme::element);
                self.talents(&sheet, &raised, (UPCOMING_TALENTS, color), cx)
                    .into_any_element()
            }
        };
        let version = self
            .soon
            .next
            .as_ref()
            .and_then(|next| next.version.clone());
        let facts = version.map(|version| format!("{} {version}", text.characters.game_version));
        let newcomer = Character::newcomer(avatar);
        Some(
            div()
                .id(("upcoming", avatar))
                .size_full()
                .child(
                    v_flex()
                        .size_full()
                        .child(self.banner(
                            picture(UPCOMING_SPLASH, &c.splash),
                            c.stars,
                            c.name.clone(),
                            c.element,
                            facts.into_iter().collect(),
                        ))
                        .child(rise(blocks.step(3), self.goal_editor(model, &newcomer, cx)))
                        .child(rise(
                            blocks.step(4),
                            v_flex()
                                .flex_shrink_0()
                                .pb_8()
                                .child(heading(
                                    text.characters.talents_and_constellations,
                                    text.characters.may_change.to_owned(),
                                ))
                                .child(div().px(px(MARGIN)).child(content)),
                        ))
                        .overflow_y_scrollbar(),
                )
                .into_any_element(),
        )
    }
}

/// Everything there is to farm before they come out.
pub(super) fn first_goal(c: &Character) -> Goal {
    let (level, talent) = WANTED;
    Goal {
        avatar: c.avatar,
        level,
        depot: c.depot,
        talents: [talent; 3],
        weapon: None,
    }
}
