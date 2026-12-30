//! The routes that players publish on Qiqi's Notebook: their lists, and the one that is open.
//! Everything is asked when it is shown, see `aaru_core::map::notebook`.

use std::time::Duration;

use aaru_core::account::materials;
use aaru_core::map::guide::{Need, Source};
use aaru_core::map::notebook::{self, Kinds, Listed, Notebook, Question, Route, SITE, Sort, What};
use aaru_core::map::routes::is_gathered;

use super::routes::{Answer, ROW, label_picture, missing, note, two_lines};
use super::*;
use crate::settings;
use crate::view::settings::choices;

/// The player is still typing until this much time without a letter.
const TYPING: Duration = Duration::from_millis(500);
/// Fewer would find everything, for nothing.
const LETTERS: usize = 3;
/// The next page is asked when the end of the list is this close to the window.
const CLOSE: f32 = 300.;
/// Each one is a request.
const MOST_GOALS: usize = 12;

/// The pages read so far of one list.
#[derive(Default)]
struct List {
    question: Question,
    routes: Vec<Listed>,
    /// How many pages were read, and how many there are once one was.
    read: usize,
    pages: Option<usize>,
    total: usize,
    asked: bool,
    failed: bool,
}

impl List {
    fn has_more(&self) -> bool {
        !self.asked && !self.failed && self.pages.is_none_or(|pages| self.read < pages)
    }
}

/// What a goal needs the most among the items that come from the same points.
struct Wanted {
    givers: Vec<String>,
    item: u64,
    count: u64,
}

/// A route, and what is on the site about it.
pub(super) type Read = (Listed, Answer<Arc<Route>>);

#[derive(Default)]
pub(super) struct Players {
    /// Shown instead of the materials.
    pub(super) open: bool,
    site: Option<Arc<Notebook>>,
    kinds: Option<Answer<Arc<Kinds>>>,
    sort: Sort,
    list: List,
    /// The route for what the goals need, by the kinds of points that give it.
    goals: HashMap<Vec<String>, Answer<Option<Listed>>>,
    /// What is being typed, asked for once it stays.
    typed: Option<Question>,
    /// The one on display, then the one that guides the player.
    pub(super) chosen: Option<Read>,
    pub(super) guided: Option<Read>,
}

impl Players {
    fn site(&mut self) -> Arc<Notebook> {
        let new = || Arc::new(Notebook::new(settings::file("notebook")));
        self.site.get_or_insert_with(new).clone()
    }

    pub(super) fn forget_failures(&mut self) {
        self.kinds.take_if(|kinds| matches!(kinds, Answer::Failed));
        self.list.failed = false;
        self.goals
            .retain(|_, route| !matches!(route, Answer::Failed));
        self.chosen
            .take_if(|(_, route)| matches!(route, Answer::Failed));
    }

    /// The names of things are in a language.
    pub(super) fn forget_names(&mut self) {
        self.chosen = None;
    }

    pub(super) fn route(&self, id: &str) -> Option<(&Listed, &Arc<Route>)> {
        let (listed, route) = self.chosen.as_ref().filter(|(listed, _)| listed.id == id)?;
        Some((listed, route.found()?))
    }

    /// To go back to the one that guides the player.
    pub(super) fn remember_guided(&mut self) {
        let chosen = self.chosen.as_ref();
        self.guided = chosen.and_then(|(listed, route)| {
            Some((listed.clone(), Answer::Found(route.found()?.clone())))
        });
    }

    fn wanted(&self, model: &Model) -> Vec<Wanted> {
        let Some(kinds) = self.kinds.as_ref().and_then(Answer::found) else {
            return Vec::new();
        };
        let mut wanted: Vec<Wanted> = Vec::new();
        for (item, count) in missing(model, |id| is_gathered(id) || materials::is_dropped(id)) {
            let givers = notebook::givers(kinds, item);
            if !givers.is_empty() && wanted.iter().all(|other| other.givers != givers) {
                wanted.push(Wanted {
                    givers,
                    item,
                    count,
                });
            }
        }
        wanted.truncate(MOST_GOALS);
        wanted
    }

    /// Of the first thing in it.
    fn image(&self, listed: &Listed) -> Option<String> {
        let kinds = self.kinds.as_ref()?.found()?;
        let of = listed.values.iter().filter_map(|value| kinds.get(value));
        let of = of.filter(|kind| kind.what != What::Gate);
        of.into_iter().find_map(|kind| kind.image())
    }
}

/// The picture for a whole route: of what comes the most in it.
pub(super) fn main_image(route: &Route) -> Option<String> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for target in route.targets.values() {
        if let (Some(image), Need::Gather(_, count) | Need::Pass(count)) =
            (target.image.as_deref(), target.need)
        {
            *counts.entry(image).or_default() += count;
        }
    }
    let most = counts
        .into_iter()
        .max_by_key(|(name, count)| (*count, *name));
    most.map(|(image, _)| image.to_owned())
}

/// Whether these words are worth a search. In Chinese or in Japanese, two signs are a word.
fn is_enough(words: &str) -> bool {
    words.chars().count() >= LETTERS || !words.is_ascii()
}

impl Stats {
    /// Whether Aaru may ask that site.
    pub(super) fn has_players(&self) -> bool {
        self.settings.notebook
    }

    /// Asks for the list on display, once the player has stopped typing.
    pub(super) fn prepare_players(&mut self, model: &Model, cx: &mut Context<Self>) {
        let players = &self.map_view.routes.players;
        if !players.open || !self.has_players() || !self.settings.images {
            return;
        }
        if players.kinds.is_none() {
            let site = self.map_view.routes.players.site();
            self.map_view.routes.players.kinds = Some(Answer::Asked);
            let asked = async move { site.kinds(Local::now().timestamp_millis()) };
            self.look_for(asked, cx, |this, found| {
                let kinds = Answer::new(found, "kinds of points of the players' routes");
                this.map_view.routes.players.kinds = Some(kinds);
            });
        }
        if self.map_view.routes.has_chosen() {
            return;
        }
        self.look_for_goals(model, cx);
        let words = self.query(cx);
        let wanted = Question {
            sort: self.map_view.routes.players.sort,
            words: if is_enough(&words) {
                words
            } else {
                String::new()
            },
            with: None,
        };
        let players = &mut self.map_view.routes.players;
        if players.list.question == wanted {
            players.typed = None;
            if players.list.read == 0 && players.list.has_more() {
                self.ask_page(cx);
            }
            return;
        }
        if wanted.words.is_empty() || wanted.words == players.list.question.words {
            self.start_list(wanted, cx);
        } else if players.typed.as_ref() != Some(&wanted) {
            players.typed = Some(wanted.clone());
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(TYPING).await;
                let _ = this.update(cx, |this, cx| {
                    if this.map_view.routes.players.typed.as_ref() == Some(&wanted) {
                        this.start_list(wanted, cx);
                        cx.notify();
                    }
                });
            })
            .detach();
        }
    }

    /// One at a time, and no more after a failure.
    fn look_for_goals(&mut self, model: &Model, cx: &mut Context<Self>) {
        let players = &mut self.map_view.routes.players;
        let is_over = |route: &Answer<_>| matches!(route, Answer::Found(_));
        if !players.goals.values().all(is_over) {
            return;
        }
        let wanted = players.wanted(model).into_iter();
        let mut wanted = wanted.filter(|wanted| !players.goals.contains_key(&wanted.givers));
        let (Some(Wanted { givers, .. }), Some(Answer::Found(kinds))) =
            (wanted.next(), &players.kinds)
        else {
            return;
        };
        let (kinds, asked) = (kinds.clone(), givers.clone());
        players.goals.insert(givers.clone(), Answer::Asked);
        let site = players.site();
        let asked = async move { site.best(&asked, &kinds) };
        self.look_for(asked, cx, |this, found| {
            let route = Answer::new(found, "player's route for a goal");
            this.map_view.routes.players.goals.insert(givers, route);
        });
    }

    fn start_list(&mut self, question: Question, cx: &mut Context<Self>) {
        let players = &mut self.map_view.routes.players;
        players.typed = None;
        players.list = List {
            question,
            ..List::default()
        };
        self.ask_page(cx);
    }

    /// The next page of the list.
    fn ask_page(&mut self, cx: &mut Context<Self>) {
        let players = &mut self.map_view.routes.players;
        if !players.list.has_more() {
            return;
        }
        players.list.asked = true;
        let site = players.site();
        let (question, number) = (players.list.question.clone(), players.list.read + 1);
        let of = question.clone();
        let asked = async move { site.page(&question, number) };
        self.look_for(asked, cx, move |this, found| {
            let list = &mut this.map_view.routes.players.list;
            // Another one may have been asked for meanwhile.
            if list.question != of || list.read + 1 != number {
                return;
            }
            list.asked = false;
            match found {
                Ok(page) => {
                    list.read = number;
                    list.pages = Some(page.pages);
                    list.total = page.total;
                    // A route published meanwhile moves the others to the next page.
                    let known: HashSet<_> = list.routes.iter().map(|r| r.id.clone()).collect();
                    let new = page.routes.into_iter().filter(|r| !known.contains(&r.id));
                    list.routes.extend(new);
                }
                Err(e) => {
                    eprintln!("no players' routes: {e:#}");
                    list.failed = true;
                }
            }
        });
    }

    fn open_player(&mut self, listed: Listed, cx: &mut Context<Self>) {
        let routes = &mut self.map_view.routes;
        routes.forget_failures();
        let guided = routes.players.guided.as_ref();
        let guided = guided.and_then(|(guided, route)| {
            let route = route.found().filter(|_| guided.id == listed.id)?;
            Some(route.clone())
        });
        routes.choose(Source::Notebook(listed.id.clone()));
        let site = routes.players.site();
        let id = listed.id.clone();
        if let Some(route) = guided {
            routes.players.chosen = Some((listed, Answer::Found(route.clone())));
            self.show_world_of(&route);
        } else {
            routes.players.chosen = Some((listed.clone(), Answer::Asked));
            let lang = self.settings.language;
            let asked = async move {
                let now = Local::now().timestamp_millis();
                site.route(&listed, lang, now).map(Arc::new)
            };
            self.look_for(asked, cx, move |this, found| {
                let answer = Answer::new(found, "player's route");
                let found = answer.found().cloned();
                let chosen = this.map_view.routes.players.chosen.as_mut();
                let Some(chosen) = chosen.filter(|(listed, _)| listed.id == id) else {
                    return;
                };
                chosen.1 = answer;
                if let Some(route) = found
                    && this.map_view.routes.is_chosen(&Source::Notebook(id))
                {
                    this.show_world_of(&route);
                }
            });
        }
        self.change_blocks();
        cx.notify();
    }

    /// Where most of the route is.
    fn show_world_of(&mut self, route: &Route) {
        let Some(map) = route.main_world() else {
            return;
        };
        let routes = &mut self.map_view.routes;
        let kept = (routes.chosen(), routes.players.chosen.take());
        self.map_view.show(map);
        let routes = &mut self.map_view.routes;
        if let Some(source) = kept.0 {
            routes.choose(source);
        }
        routes.players.chosen = kept.1;
        self.map_view.follow = false;
    }

    /// The materials, or what players made.
    pub(super) fn makers(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        if !self.has_players() || !self.settings.images {
            return None;
        }
        let text = self.text().routes;
        let open = self.map_view.routes.players.open;
        let maker = |name, players: bool| {
            chip(name, open == players)
                .flex_1()
                .justify_center()
                .on_click(cx.listener(move |this, _, window, cx| {
                    let routes = &mut this.map_view.routes;
                    if routes.players.open != players {
                        routes.forget_failures();
                        routes.players.open = players;
                        this.change_blocks();
                        this.reset_search(window, cx);
                        cx.notify();
                    }
                }))
        };
        let makers = vec![maker(text.by_material, false), maker(text.by_players, true)];
        Some(
            div()
                .flex_shrink_0()
                .px_3()
                .py_2()
                .border_b_1()
                .border_color(theme::border())
                .child(choices("route-makers", makers)),
        )
    }

    /// Above every route: the one under way, the favorites, and those for the goals.
    fn chosen_rows(&self, model: &Model, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let text = self.text();
        let players = &self.map_view.routes.players;
        let mut rows = Vec::new();
        let guided = players.guided.as_ref().filter(|(listed, _)| {
            let guide = model.guide.as_ref();
            guide.is_some_and(|guide| guide.source == Source::Notebook(listed.id.clone()))
        });
        if let Some((listed, _)) = guided {
            rows.push(menu_heading(text.routes.under_way).into_any_element());
            rows.push(self.player_row("under-way", listed, None, cx));
        }
        let favorites = &self.settings.map.favorite_routes;
        if !favorites.is_empty() {
            rows.push(menu_heading(text.routes.favorites).into_any_element());
            rows.extend(
                favorites
                    .iter()
                    .map(|listed| self.player_row("favorite", listed, None, cx)),
            );
        }
        let goals: Vec<_> = players
            .wanted(model)
            .into_iter()
            .filter_map(|wanted| {
                let listed = players.goals.get(&wanted.givers)?.found()?.as_ref()?;
                Some(self.player_row("goal", listed, Some(&wanted), cx))
            })
            .collect();
        if !goals.is_empty() {
            rows.push(menu_heading(text.routes.goals).into_any_element());
            rows.extend(goals);
        }
        if !rows.is_empty() {
            rows.push(menu_heading(text.routes.every_route).into_any_element());
        }
        rows
    }

    pub(super) fn player_rows(
        &self,
        model: &Model,
        query: &str,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let text = self.text();
        let players = &self.map_view.routes.players;
        let mut rows = if query.is_empty() {
            self.chosen_rows(model, cx)
        } else {
            Vec::new()
        };
        let chips = Sort::ALL.map(|sort| {
            chip(text.routes.sort(sort), players.sort == sort)
                .flex_1()
                .px(px(4.))
                .justify_center()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.map_view.routes.players.forget_failures();
                    this.map_view.routes.players.sort = sort;
                    cx.notify();
                }))
        });
        let chips = choices("route-sort", chips.into());
        rows.push(
            div()
                .flex_shrink_0()
                .px_2()
                .py_1()
                .child(chips)
                .into_any_element(),
        );
        let list = &players.list;
        let count = match list.pages {
            _ if !query.is_empty() && !is_enough(query) => text.routes.more_letters.to_owned(),
            Some(_) => text.routes_found(list.total),
            None => String::new(),
        };
        let site = press("notebook", "Qiqi's Notebook")
            .role(Role::Link)
            .gap_1()
            .hover(|style| style.text_color(theme::text()))
            .child(small_text("Qiqi's Notebook".into()))
            .child(
                Icon::new(IconName::ExternalLink)
                    .size(px(11.))
                    .text_color(theme::muted()),
            )
            .on_click(|_, _, cx| cx.open_url(SITE));
        let head = h_flex()
            .flex_shrink_0()
            .px_2()
            .py_1()
            .gap_2()
            .justify_between()
            .child(small_text(count).min_w_0().truncate())
            .child(div().flex_shrink_0().child(site));
        rows.push(head.into_any_element());
        rows.extend(
            list.routes
                .iter()
                .map(|listed| self.player_row("listed", listed, None, cx)),
        );
        match () {
            () if list.failed => rows.push(note(text.routes.site_failed)),
            () if list.asked || players.typed.is_some() => {
                rows.push(note(text.routes.list_loading));
            }
            () if list.pages.is_some() && list.routes.is_empty() => {
                rows.push(note(text.map.nothing_found));
            }
            () => {}
        }
        if list.has_more() && list.read > 0 {
            rows.push(self.end_of_list(cx));
        }
        rows
    }

    /// Asks for the next page once it comes near what the window shows.
    fn end_of_list(&self, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.weak_entity();
        let look = move |bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App| {
            let seen = window.content_mask().bounds;
            if bounds.top() > seen.bottom() + px(CLOSE) {
                return;
            }
            let this = this.clone();
            cx.defer(move |cx| {
                let _ = this.update(cx, |this, cx| {
                    this.ask_page(cx);
                    cx.notify();
                });
            });
        };
        let end = canvas(look, |_, (), _, _| ()).h(px(1.)).w_full();
        div().flex_shrink_0().child(end).into_any_element()
    }

    fn player_row(
        &self,
        place: &'static str,
        listed: &Listed,
        wanted: Option<&Wanted>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let text = self.text();
        let image = match wanted {
            Some(wanted) => Some(format!("materials/{}", wanted.item)),
            None => self.map_view.routes.players.image(listed),
        };
        let views = text.views(listed.views);
        let detail = match listed.author() {
            "" => views,
            author => format!("{author} · {views}"),
        };
        let detail = wanted.map_or(detail, |wanted| {
            let name = self.names.material(wanted.item).unwrap_or_default();
            format!("{} · {name}", text.missing_items(wanted.count))
        });
        let chosen = listed.clone();
        press(format!("{place}-{}", listed.id), listed.title.clone())
            .h(px(ROW))
            .flex_shrink_0()
            .px_2()
            .gap(px(10.))
            .rounded(px(6.))
            .hover(|style| style.bg(theme::hover()))
            .child(label_picture(image.as_deref(), 30.))
            .child(two_lines(listed.title.clone(), small_text(detail)))
            .children(listed.verified.then(|| {
                let tip = text.routes.verified;
                div()
                    .id(format!("{place}-{}-verified", listed.id))
                    .flex_shrink_0()
                    .child(menu_icon(IconName::BadgeCheck))
                    .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
            }))
            .on_click(cx.listener(move |this, _, _, cx| this.open_player(chosen.clone(), cx)))
            .into_any_element()
    }

    /// Under the name of a player's route: who made it, and its page.
    pub(super) fn player_credit(&self, listed: &Listed, route: Option<&Route>) -> Div {
        let text = self.text();
        let address = listed.address();
        let page = Button::new("route-page")
            .framed()
            .icon(Icon::new(IconName::ExternalLink))
            .label(text.routes.see_page)
            .on_click(move |_, _, cx| cx.open_url(&address));
        let elsewhere = route.map_or(0, |route| route.elsewhere(self.map_view.map));
        let elsewhere = (elsewhere > 0).then(|| small_text(text.steps_elsewhere(elsewhere)));
        v_flex()
            .flex_shrink_0()
            .px_4()
            .pb_3()
            .gap_2()
            .child(small_text(text.made_by(listed.author(), listed.day())).whitespace_normal())
            .children(elsewhere.map(|line| line.whitespace_normal()))
            .child(h_flex().child(page))
    }

    /// Keeps the route on display among the favorites, or not any more.
    pub(super) fn favorite_button(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let source = self.map_view.routes.chosen()?;
        let kept = self.settings.map.is_favorite(&source);
        let text = self.text().routes;
        let name = if kept { text.unfavorite } else { text.favorite };
        let (icon, color) = if kept {
            (IconName::StarFill, theme::accent())
        } else {
            (IconName::Star, theme::muted())
        };
        Some(
            Button::new("route-favorite")
                .quiet()
                .icon(Icon::new(icon).text_color(color))
                .accessibility_label(name)
                .tooltip(name)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let listed = this.map_view.routes.players.chosen.as_ref();
                    let listed = listed.map(|(listed, _)| listed.clone());
                    this.map_view.filters.turn_favorite(&source, listed);
                    this.keep_filters(cx);
                })),
        )
    }
}
