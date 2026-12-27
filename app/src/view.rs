//! La fenêtre : barre latérale, combat affiché, historique, présence.

mod achievements;
mod artifacts;
mod characters;
mod exploration;
mod loading;
mod overview;
mod settings;

use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use aaru_core::account::Profile;
use aaru_core::achievements::Texts;
use aaru_core::combat::{Element as Affinity, Entity as Fighter, Fight, Hit, Kind, Move, Source};
use aaru_core::endgame;
use aaru_core::gcsim::{self, Problem};
use aaru_core::lang::Lang;
use aaru_core::names::Names;
use aaru_core::zones::Zones;
use chrono::{DateTime, Local};
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::chart::AreaChart;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Icon, Sizable as _, TitleBar, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::engine::{Engine, Model, Status};
use crate::settings::Settings;
use crate::text::Text;
use crate::theme;

use achievements::Show;
use artifacts::Sort;
use loading::{Loader, Stage};
use settings::Tab;

/// gcsim et KeqingMains veulent les noms anglais.
static ENGLISH_NAMES: LazyLock<Names> =
    LazyLock::new(|| Names::load(Lang::English).expect("data/en/names.toml"));

const REFRESH: Duration = Duration::from_millis(200);
const SHOWN_HITS: usize = 200;
/// Largeur des listes à côté du menu.
const LIST_WIDTH: f32 = 256.;
const COPIED_FOR: Duration = Duration::from_secs(2);
/// Au-delà, le graphique passe à des tranches plus longues.
const MAX_SLICES: i64 = 60;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Overview,
    /// Le combat en cours, ou le dernier.
    Live,
    /// Un combat passé, repéré par l'heure de son premier coup.
    Past(i64),
    Characters,
    Artifacts,
    Achievements,
    Exploration,
    Settings,
}

pub struct Stats {
    engine: Arc<Engine>,
    names: Names,
    zones: Zones,
    achievement_texts: Texts,
    settings: Settings,
    /// Rubrique ouverte dans les réglages.
    tab: Tab,
    /// Dernier échec, montré dans les réglages.
    error: Option<String>,
    page: Page,
    biggest_first: bool,
    /// Personnage affiché ; sinon le premier de la liste.
    character: Option<u64>,
    /// Filtre de la page Personnages.
    affinity: Option<Affinity>,
    /// Filtres de la page Artéfacts.
    set: Option<u64>,
    slot: Option<usize>,
    unequipped: bool,
    sort: Sort,
    /// Filtres de la page Succès.
    goal: Option<u64>,
    show: Show,
    /// Recherche de la page affichée.
    search: Entity<InputState>,
    /// Défilement de la longue liste affichée.
    rows: UniformListScrollHandle,
    /// Bouton « copier » utilisé, et quand.
    copied: Option<(&'static str, Instant)>,
    stage: Stage,
    loader: Loader,
    version: u64,
}

impl Stats {
    pub fn new(
        engine: Arc<Engine>,
        names: Names,
        zones: Zones,
        achievement_texts: Texts,
        settings: Settings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let placeholder = Text::of(settings.language).search;
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        cx.subscribe(&search, |_, _, _: &InputEvent, cx| cx.notify())
            .detach();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(REFRESH).await;
                let refreshed = this.update(cx, |this, cx| {
                    let (version, live) = {
                        let model = this.engine.model();
                        let live = model.live_fight(Local::now().timestamp_millis());
                        (model.version, live.is_some())
                    };
                    let copied = this.copied.is_some_and(|(_, at)| at.elapsed() > COPIED_FOR);
                    if copied {
                        this.copied = None;
                    }
                    // Le DPS du moment baisse même sans nouveau coup.
                    let ticking = live && this.page == Page::Overview;
                    if version != this.version || ticking || copied {
                        this.version = version;
                        cx.notify();
                    }
                });
                if refreshed.is_err() {
                    break;
                }
            }
        })
        .detach();
        Self {
            engine,
            names,
            zones,
            achievement_texts,
            settings,
            tab: Tab::General,
            error: None,
            page: Page::Overview,
            biggest_first: false,
            character: None,
            affinity: None,
            set: None,
            slot: None,
            unequipped: false,
            sort: Sort::CritValue,
            goal: None,
            show: Show::All,
            search,
            rows: UniformListScrollHandle::new(),
            copied: None,
            stage: Stage::Loading,
            loader: Loader::new(),
            version: 0,
        }
    }

    fn text(&self) -> &'static Text {
        Text::of(self.settings.language)
    }

    fn save(&mut self) {
        self.error = self.settings.save().err().map(|e| format!("{e:#}"));
    }

    fn set_language(&mut self, lang: Lang, window: &mut Window, cx: &mut Context<Self>) {
        let changed = Names::load(lang).and_then(|names| {
            let texts = Texts::load(lang)?;
            let zones = Zones::project(lang)?;
            self.engine.model().set_language(lang)?;
            Ok((names, zones, texts))
        });
        match changed {
            Ok((names, zones, texts)) => {
                self.names = names;
                self.zones = zones;
                self.achievement_texts = texts;
                self.settings.language = lang;
                self.reset_search(window, cx);
                self.save();
            }
            Err(e) => self.error = Some(format!("{e:#}")),
        }
        cx.notify();
    }

    /// Ouvre une page, avec une recherche vide.
    fn go(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        if self.page != page {
            self.page = page;
            self.reset_search(window, cx);
            self.rows.scroll_to_item(0, ScrollStrategy::Top);
        }
        cx.notify();
    }

    fn reset_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.text();
        let placeholder = match self.page {
            Page::Artifacts => text.search_sets,
            Page::Achievements => text.search_achievements,
            _ => text.search,
        };
        self.search.update(cx, |search, cx| {
            search.set_placeholder(placeholder, window, cx);
            search.set_value("", window, cx);
        });
    }

    fn source(&self, source: Source) -> String {
        match source {
            Source::Avatar {
                avatar, team: true, ..
            } => self.names.avatar(avatar),
            Source::Avatar { avatar, .. } => {
                format!("{} ({})", self.names.avatar(avatar), self.text().coop)
            }
            Source::Monster(id) => self.names.monster(id),
            Source::SelfInflicted => self.text().self_inflicted.into(),
            Source::Unattributed => self.text().reactions.into(),
        }
    }

    fn fighter(&self, fighter: Option<&Fighter>) -> String {
        match fighter.map(|f| f.kind) {
            Some(Kind::Monster(id)) => self.names.monster(id),
            Some(Kind::Avatar(id)) => self.names.avatar(id),
            _ => self.text().unknown_target.into(),
        }
    }

    fn nav(
        &self,
        id: impl Into<ElementId>,
        icon: IconName,
        label: String,
        detail: Option<String>,
        page: Page,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let active = self.page == page;
        h_flex()
            .id(id)
            .h(px(28.))
            .px_2()
            .gap_2()
            .rounded(px(6.))
            .cursor_pointer()
            .text_color(if active {
                theme::text()
            } else {
                theme::secondary()
            })
            .when(active, |this| this.bg(theme::selected()))
            .hover(|style| style.bg(theme::hover()))
            .on_click(cx.listener(move |this, _, window, cx| this.go(page, window, cx)))
            .child(Icon::new(icon).size(px(14.)).text_color(theme::muted()))
            .child(div().flex_1().min_w_0().truncate().child(label))
            .when_some(detail, |this, detail| {
                this.child(
                    div()
                        .text_size(px(11.))
                        .text_color(theme::muted())
                        .child(detail),
                )
            })
    }

    fn sidebar(&self, model: &Model, cx: &mut Context<Self>) -> impl IntoElement {
        let past: Vec<_> = model
            .combat
            .fights
            .iter()
            .rev()
            .filter_map(|fight| Some((fight.started()?, fight)))
            .map(|(at, fight)| {
                self.nav(
                    ("fight", at as u64),
                    IconName::Swords,
                    self.title(fight),
                    Some(clock(at, "%H:%M")),
                    Page::Past(at),
                    cx,
                )
                .into_any_element()
            })
            .collect();
        let text = self.text();
        let (color, label) = status(&model.status, text);
        let count = |n: usize| (n > 0).then(|| text.number(n as f64));

        v_flex()
            .w(px(232.))
            .flex_shrink_0()
            .h_full()
            .bg(theme::sidebar())
            .border_r_1()
            .border_color(theme::border())
            .children(model.account.profile.as_ref().map(|p| self.profile(p)))
            .child(
                v_flex()
                    .p_2()
                    .gap(px(2.))
                    .child(self.nav(
                        "overview",
                        IconName::House,
                        text.overview.into(),
                        None,
                        Page::Overview,
                        cx,
                    ))
                    .child(self.nav(
                        "live",
                        IconName::Activity,
                        text.live.into(),
                        None,
                        Page::Live,
                        cx,
                    ))
                    .child(
                        self.nav(
                            "characters",
                            IconName::Users,
                            text.characters.into(),
                            (!model.roster.characters.is_empty())
                                .then(|| model.roster.characters.len().to_string()),
                            Page::Characters,
                            cx,
                        ),
                    )
                    .child(self.nav(
                        "artifacts",
                        IconName::Gem,
                        text.artifacts.into(),
                        count(model.roster.artifact_count()),
                        Page::Artifacts,
                        cx,
                    ))
                    .child(
                        self.nav(
                            "achievements",
                            IconName::Trophy,
                            text.achievements.into(),
                            count(
                                model
                                    .account
                                    .achievements
                                    .values()
                                    .filter(|p| p.done)
                                    .count(),
                            ),
                            Page::Achievements,
                            cx,
                        ),
                    )
                    .child(self.nav(
                        "exploration",
                        IconName::Compass,
                        text.exploration.into(),
                        exploration::explored(model).map(|ratio| self.explored_text(ratio)),
                        Page::Exploration,
                        cx,
                    ))
                    .child(self.nav(
                        "settings",
                        IconName::Settings,
                        text.settings.into(),
                        None,
                        Page::Settings,
                        cx,
                    )),
            )
            .child(section(text.history))
            .child(
                div().flex_1().min_h_0().child(
                    v_flex()
                        .size_full()
                        .px_2()
                        .gap(px(2.))
                        .when(past.is_empty(), |this| {
                            this.child(div().px_2().text_color(theme::muted()).child(text.no_fight))
                        })
                        .children(past)
                        .overflow_y_scrollbar(),
                ),
            )
            .child(
                h_flex()
                    .h(px(36.))
                    .px_4()
                    .gap_2()
                    .border_t_1()
                    .border_color(theme::border())
                    .text_size(px(12.))
                    .text_color(theme::muted())
                    .child(dot(color))
                    .child(label),
            )
    }

    /// Fond, photo et pseudo choisis en jeu.
    fn profile(&self, profile: &Profile) -> impl IntoElement {
        let shade = theme::sidebar();
        div()
            .relative()
            .h(px(112.))
            .flex_shrink_0()
            .overflow_hidden()
            .child(
                picture("namecards", profile.card)
                    .absolute()
                    .size_full()
                    .object_fit(ObjectFit::Cover),
            )
            .child(div().absolute().size_full().bg(linear_gradient(
                0.,
                linear_color_stop(shade, 0.05),
                linear_color_stop(shade.opacity(0.), 1.),
            )))
            .child(
                h_flex()
                    .absolute()
                    .left(px(14.))
                    .right(px(14.))
                    .bottom(px(8.))
                    .gap(px(10.))
                    .child(avatar_picture(profile.picture, 40.))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(14.))
                                    .line_height(px(19.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(profile.nickname.clone()),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(11.))
                                    .line_height(px(15.))
                                    .text_color(theme::secondary())
                                    .child(format!(
                                        "{} {}",
                                        self.text().adventure_rank,
                                        profile.rank
                                    )),
                            ),
                    ),
            )
    }

    /// Colonne de gauche d'une page : recherche, filtres, puis liste.
    fn side_list(
        &self,
        rows: Vec<impl IntoElement>,
        filters: Option<AnyElement>,
    ) -> impl IntoElement {
        v_flex()
            .w(px(LIST_WIDTH))
            .h_full()
            .flex_shrink_0()
            .border_r_1()
            .border_color(theme::border())
            .child(
                h_flex()
                    .h(px(44.))
                    .flex_shrink_0()
                    .px_2()
                    .border_b_1()
                    .border_color(theme::border())
                    .child(
                        Input::new(&self.search)
                            .appearance(false)
                            .cleanable(true)
                            .prefix(
                                Icon::new(IconName::Search)
                                    .size(px(14.))
                                    .text_color(theme::muted()),
                            ),
                    ),
            )
            .children(filters)
            .child(
                div().flex_1().min_h_0().child(
                    v_flex()
                        .size_full()
                        .p(px(6.))
                        .children(rows)
                        .overflow_y_scrollbar(),
                ),
            )
    }

    /// Longue liste dont seules les lignes visibles sont dessinées.
    fn long_list<R: IntoElement>(
        &self,
        id: &'static str,
        count: usize,
        rows: impl 'static + Fn(std::ops::Range<usize>, &mut Window, &mut App) -> Vec<R>,
    ) -> AnyElement {
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(
                uniform_list(id, count, rows)
                    .size_full()
                    .track_scroll(&self.rows),
            )
            .vertical_scrollbar(&self.rows)
            .into_any_element()
    }

    fn copy_button(
        &self,
        id: &'static str,
        label: &'static str,
        content: impl Fn(&mut App) -> String + 'static,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let copied = self.copied.is_some_and(|(button, _)| button == id);
        let (icon, label) = if copied {
            (IconName::Check, self.text().copied)
        } else {
            (IconName::Copy, label)
        };
        Button::new(id)
            .ghost()
            .small()
            .icon(Icon::new(icon))
            .label(label)
            .on_click(cx.listener(move |this, _, _, cx| {
                let content = content(cx);
                cx.write_to_clipboard(ClipboardItem::new_string(content));
                this.copied = Some((id, Instant::now()));
                cx.notify();
            }))
    }

    /// Page vide tant que le jeu n'a rien envoyé.
    fn nothing_yet(&self, icon: IconName, title: &'static str) -> AnyElement {
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .gap_2()
            .child(Icon::new(icon).size(px(24.)).text_color(theme::muted()))
            .child(div().font_weight(FontWeight::MEDIUM).child(title))
            .child(
                div()
                    .text_color(theme::muted())
                    .child(self.text().filled_by_game),
            )
            .into_any_element()
    }

    /// Les ennemis du combat, les plus nombreux d'abord.
    fn title(&self, fight: &Fight) -> String {
        let mut counts: Vec<(String, usize)> = Vec::new();
        for enemy in fight.enemies.values() {
            let name = self.fighter(Some(enemy));
            match counts.iter_mut().find(|(n, _)| *n == name) {
                Some((_, count)) => *count += 1,
                None => counts.push((name, 1)),
            }
        }
        counts.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
        let names: Vec<String> = counts
            .into_iter()
            .map(|(name, count)| match count {
                1 => name,
                _ => format!("{name} ×{count}"),
            })
            .collect();
        match names.is_empty() {
            true => self.text().fight.into(),
            false => names.join(", "),
        }
    }

    fn header(&self, icon: IconName, title: String, detail: Option<String>) -> Div {
        h_flex()
            .h(px(44.))
            .flex_shrink_0()
            .px_5()
            .gap_2()
            .border_b_1()
            .border_color(theme::border())
            .child(Icon::new(icon).size(px(14.)).text_color(theme::muted()))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .child(title),
            )
            .when_some(detail, |this, detail| {
                this.child(div().text_color(theme::muted()).child(detail))
            })
            .child(div().flex_1())
    }

    fn fight(
        &self,
        fight: &Fight,
        model: &Model,
        live: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let detail = fight.started().map(|at| {
            let time = clock(at, "%H:%M:%S");
            match &fight.endgame {
                Some(at) => {
                    let names = endgame::texts(self.settings.language);
                    format!("{time} · {}", names.title(at))
                }
                None => time,
            }
        });
        let header = self
            .header(IconName::Swords, self.title(fight), detail)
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
        v_flex()
            .size_full()
            .child(header)
            .child(
                div().flex_1().min_h_0().child(
                    v_flex()
                        .size_full()
                        .child(tiles(fight, self.text()))
                        .child(chart(fight, self.text()))
                        .child(self.shares(fight, cx))
                        .child(self.enemies(fight))
                        .children(self.rotation(fight, model, cx))
                        .child(self.hits(fight, cx))
                        .overflow_y_scrollbar(),
                ),
            )
            .into_any_element()
    }

    /// Ce qui a été joué, à copier pour gcsim ou KeqingMains.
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
        let export = match gcsim::config(fight, &model.roster, english) {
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

    fn shares(&self, fight: &Fight, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let total = fight.total().max(1.0);
        let seconds = fight.seconds().max(1.0);
        let shares = fight.shares();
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
            .when(!fight.self_inflicted.is_empty(), |this| {
                this.child(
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
                        .child(cell(72.).child("–")),
                )
            })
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
                row()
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
        // Du plus récent au plus ancien, puis tri stable.
        let dealt = fight.hits.iter().rev().map(|h| (h, false));
        let own = fight.self_inflicted.iter().rev().map(|h| (h, false));
        let taken = fight.taken.iter().rev().map(|h| (h, true));
        let mut hits: Vec<(&Hit, bool)> = dealt.chain(own).chain(taken).collect();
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
            .children(hits.into_iter().map(|(hit, taken)| {
                let target = if taken {
                    text.team.into()
                } else {
                    self.fighter(fight.enemies.get(&hit.target))
                };
                row()
                    .hover(|style| style.bg(theme::hover()))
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
                    .child(
                        cell(72.)
                            .font_weight(FontWeight::MEDIUM)
                            .when(taken, |this| this.text_color(theme::red()))
                            .child(format!(
                                "{}{}",
                                if taken { "−" } else { "" },
                                text.number(f64::from(hit.damage))
                            )),
                    )
            }))
    }

    fn explain(&self, status: &Status) -> (IconName, &'static str, &'static str) {
        let text = self.text();
        match status {
            Status::Starting => (IconName::Radio, text.starting, text.starting_detail),
            Status::Waiting => (IconName::Radio, text.ready, text.ready_detail),
            Status::Connecting => (IconName::Radio, text.connecting, text.connecting_detail),
            Status::KeyLost => (IconName::KeyRound, text.key_lost, text.key_lost_detail),
            Status::Failed(_) => (IconName::TriangleAlert, text.failed, text.failed_detail),
            Status::Playing | Status::Replay => {
                (IconName::Swords, text.no_fight, text.no_hits_detail)
            }
        }
    }

    fn empty(&self, status: &Status) -> AnyElement {
        let text = self.text();
        let (icon, title, detail) = self.explain(status);
        v_flex()
            .size_full()
            .child(self.header(IconName::Activity, text.live.into(), None))
            .child(
                v_flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .child(Icon::new(icon).size(px(24.)).text_color(theme::muted()))
                    .child(div().font_weight(FontWeight::MEDIUM).child(title))
                    .child(
                        div()
                            .max_w(px(420.))
                            .text_center()
                            .text_color(theme::muted())
                            .child(detail),
                    )
                    .when_some(
                        match status {
                            Status::Failed(e) => Some(e.clone()),
                            _ => None,
                        },
                        |this, error| {
                            this.child(
                                div()
                                    .max_w(px(420.))
                                    .text_center()
                                    .text_size(px(12.))
                                    .text_color(theme::muted())
                                    .child(error),
                            )
                        },
                    ),
            )
            .into_any_element()
    }
}

impl Render for Stats {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let engine = self.engine.clone();
        let model = engine.model();
        self.advance(&model);
        let title_bar = TitleBar::new().child(
            h_flex()
                .gap_2()
                .text_size(px(12.))
                .text_color(theme::muted())
                .child(Icon::new(IconName::Swords).size(px(13.)))
                .child("Aaru"),
        );
        let root = v_flex()
            .size_full()
            .bg(theme::background())
            .text_color(theme::text())
            .text_size(px(13.))
            .child(title_bar);
        if !matches!(self.stage, Stage::Open(_)) {
            let loading = self.loading(&model, window, cx);
            return root.child(div().flex_1().min_h_0().w_full().child(loading));
        }
        if self.entering() {
            window.request_animation_frame();
        }
        let fights = &model.combat.fights;
        let last = fights.back().filter(|f| f.last_at().is_some());
        let content = match self.page {
            Page::Overview => self.overview(&model, cx),
            Page::Characters => self.characters(&model, window, cx),
            Page::Artifacts => self.artifacts(&model, window, cx),
            Page::Achievements => self.achievements(&model, cx),
            Page::Exploration => self.exploration(&model, window),
            Page::Settings => self.settings(&model, cx),
            Page::Live => match last {
                Some(fight) => self.fight(fight, &model, true, cx),
                None => self.empty(&model.status),
            },
            Page::Past(at) => match fights.iter().find(|f| f.started() == Some(at)) {
                Some(fight) => self.fight(fight, &model, false, cx),
                None => self.empty(&model.status),
            },
        };
        let menu = self.enter(0.);
        root.child(
            h_flex()
                .flex_1()
                .min_h_0()
                .items_start()
                .child(
                    div()
                        .h_full()
                        .flex_shrink_0()
                        .ml(px((menu - 1.) * 232.))
                        .opacity(menu)
                        .child(self.sidebar(&model, cx)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .opacity(self.enter(0.05))
                        .child(content),
                ),
        )
    }
}

fn tiles(fight: &Fight, text: &'static Text) -> impl IntoElement {
    let crits = fight.hits.iter().filter(|h| h.crit).count();
    let rate = crits as f64 / fight.hits.len().max(1) as f64;
    let best = fight.best().map_or(0.0, |h| f64::from(h.damage));
    let tiles = [
        (text.dps, text.number(fight.dps())),
        (text.damage, text.number(fight.total())),
        (text.duration, text.seconds(fight.seconds())),
        (text.crits, text.percent(rate)),
        (text.best_hit, text.number(best)),
        (text.taken, text.number(fight.total_taken())),
    ];
    h_flex()
        .flex_shrink_0()
        .border_b_1()
        .border_color(theme::border())
        .children(tiles.into_iter().map(|(label, value)| {
            v_flex()
                .flex_1()
                .px_5()
                .py_4()
                .gap_1()
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme::muted())
                        .child(label),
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

fn chart(fight: &Fight, text: &'static Text) -> impl IntoElement {
    let step = (fight.seconds() as i64 / MAX_SLICES + 1) * 1000;
    let mut slices: Vec<Slice> = fight
        .timeline(step)
        .into_iter()
        .enumerate()
        .map(|(i, damage)| Slice {
            label: format!("{} s", i as i64 * step / 1000).into(),
            dps: damage * 1000.0 / step as f64,
        })
        .collect();
    // Un seul point ne trace rien.
    if slices.len() == 1 {
        slices.push(Slice {
            label: format!("{} s", step / 1000).into(),
            dps: 0.0,
        });
    }
    let every = (slices.len() / 8).max(1);
    v_flex()
        .flex_shrink_0()
        .child(section(text.damage_per_second))
        .child(
            div().h(px(150.)).px_5().child(
                AreaChart::new(slices)
                    .x(|s: &Slice| s.label.clone())
                    .y(|s: &Slice| s.dps)
                    .stroke(theme::accent())
                    .fill(theme::accent().opacity(0.15))
                    .linear()
                    .tick_margin(every)
                    .name("DPS")
                    .id("dps"),
            ),
        )
}

fn status(status: &Status, text: &'static Text) -> (Hsla, &'static str) {
    match status {
        Status::Starting => (theme::muted(), text.starting),
        Status::Waiting => (theme::yellow(), text.waiting),
        Status::Connecting => (theme::yellow(), text.connecting),
        Status::Playing => (theme::green(), text.playing),
        Status::KeyLost => (theme::red(), text.restart_game),
        Status::Replay => (theme::muted(), text.replay),
        Status::Failed(_) => (theme::red(), text.failed),
    }
}

/// Image incluse dans l'exe, prise une fois pour toutes par tools/fetch_images.py.
fn picture(folder: &str, name: impl std::fmt::Display) -> Img {
    img(format!("images/{folder}/{name}.webp"))
}

fn portrait(avatar: u64, size: f32) -> impl IntoElement {
    div()
        .size(px(size))
        .flex_shrink_0()
        .rounded_full()
        .overflow_hidden()
        .bg(theme::selected())
        .child(picture("avatars", avatar).size(px(size)).rounded_full())
}

/// Photo de profil choisie en jeu.
fn avatar_picture(id: u64, size: f32) -> impl IntoElement {
    div()
        .size(px(size))
        .flex_shrink_0()
        .rounded_full()
        .overflow_hidden()
        .bg(theme::raised())
        .child(picture("pictures", id).size(px(size)).rounded_full())
}

fn element_name(element: Affinity) -> Option<&'static str> {
    Some(match element {
        Affinity::Pyro => "pyro",
        Affinity::Hydro => "hydro",
        Affinity::Dendro => "dendro",
        Affinity::Electro => "electro",
        Affinity::Cryo => "cryo",
        Affinity::Anemo => "anemo",
        Affinity::Geo => "geo",
        Affinity::Physical | Affinity::Other(_) => return None,
    })
}

/// Icône d'un élément, ou un point gris pour les dégâts physiques.
fn element_icon(element: Affinity, size: f32) -> AnyElement {
    match element_name(element) {
        Some(name) => picture("elements", name)
            .size(px(size))
            .flex_shrink_0()
            .into_any_element(),
        None => h_flex()
            .size(px(size))
            .flex_shrink_0()
            .justify_center()
            .child(dot(theme::element(element)))
            .into_any_element(),
    }
}

fn primogems(text: &Text, count: u64) -> impl IntoElement {
    h_flex()
        .gap(px(4.))
        .text_color(theme::secondary())
        .child(text.number(count as f64))
        .child(picture("items", "primogem").size(px(16.)))
}

fn small(label: &'static str) -> Div {
    small_text(label.to_owned())
}

fn small_text(label: String) -> Div {
    div()
        .text_size(px(12.))
        .text_color(theme::muted())
        .child(label)
}

fn big(value: String) -> impl IntoElement {
    div()
        .text_size(px(22.))
        .line_height(px(30.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(value)
}

/// Choix dans une rangée, à compléter par `on_click`.
fn chip(label: impl Into<SharedString>, active: bool) -> Stateful<Div> {
    let label = label.into();
    div()
        .id(label.clone())
        .flex_shrink_0()
        .px(px(9.))
        .py(px(3.))
        .rounded(px(5.))
        .cursor_pointer()
        .text_color(if active {
            theme::text()
        } else {
            theme::muted()
        })
        .when(active, |this| this.bg(theme::selected()))
        .hover(|style| style.bg(theme::hover()))
        .child(label)
}

fn page_header(title: String) -> Div {
    h_flex()
        .h(px(44.))
        .flex_shrink_0()
        .pl_6()
        .pr_4()
        .gap(px(2.))
        .border_b_1()
        .border_color(theme::border())
        .child(
            div()
                .mr_3()
                .min_w_0()
                .truncate()
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
}

fn section(title: &'static str) -> impl IntoElement {
    div()
        .flex_shrink_0()
        .px_5()
        .pt_4()
        .pb_2()
        .text_size(px(12.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme::muted())
        .child(title)
}

fn row() -> Div {
    h_flex().h(px(32.)).flex_shrink_0().px_5().gap_3()
}

/// Colonne de chiffres, alignée à droite.
fn cell(width: f32) -> Div {
    h_flex().w(px(width)).flex_shrink_0().justify_end()
}

fn dot(color: Hsla) -> impl IntoElement {
    div().size(px(7.)).flex_shrink_0().rounded_full().bg(color)
}

fn bar(ratio: f32, color: Hsla) -> impl IntoElement {
    div()
        .flex_1()
        .h(px(4.))
        .rounded_full()
        .bg(theme::selected())
        .child(
            div()
                .h_full()
                .rounded_full()
                .bg(color)
                .w(relative(ratio.clamp(0.0, 1.0))),
        )
}

fn clock(at: i64, format: &str) -> String {
    DateTime::from_timestamp_millis(at)
        .map(|at| at.with_timezone(&Local).format(format).to_string())
        .unwrap_or_default()
}
