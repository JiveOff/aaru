//! The window: sidebar, history, and what the pages share.

mod about;
pub mod access;
mod accounts;
mod achievements;
mod artifacts;
mod auras;
mod buffs;
mod characters;
mod credits;
mod curves;
mod dialog;
mod exploration;
mod export;
mod fight;
mod fights;
mod gauges;
mod gifts;
mod goals;
mod inventory;
mod ledger;
mod listing;
mod loading;
mod logo;
mod look;
mod map;
mod menu;
pub(crate) mod motion;
mod notice;
mod onboarding;
mod overview;
mod parts;
mod placement;
mod press;
mod quests;
mod reactions;
mod recharges;
mod releases;
mod reminders;
mod sessions;
mod settings;
pub mod setup;
mod skills;
mod streaming;
mod strikes;
mod sweep;
mod teyvat;
mod timeline;
mod toggle;
mod tools;
mod training;
mod upcoming;
mod waiting;
mod whats_new;
mod wishes;
mod zoom;

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use aaru_core::account::achievements::Texts;
use aaru_core::account::gear;
use aaru_core::account::quests::Texts as QuestTexts;
use aaru_core::combat::training::{AVAILABLE as TRAINING, Session};
use aaru_core::combat::{Element as Affinity, Entity as Fighter, Fight, Kind, Source};
use aaru_core::lang::Lang;
use aaru_core::map::zones::Zones;
use aaru_core::names::Names;
use aaru_core::online::github::Schedule;
use aaru_core::online::updates;
use aaru_core::wishes::ledger::Coin;
use access::Requests;
use accounts::AccountsView;
use achievements::AchievementView;
use artifacts::ArtifactView;
use characters::CharacterView;
use chrono::{Local, NaiveDate};
use export::ExportWindow;
use fight::FightView;
use fights::FightsView;
use gifts::GiftWindow;
use goals::GoalView;
use gpui_kit::assets::IconName;
use gpui_kit::base::{Button as Press, apply_system_reduce_motion};
use gpui_kit::component::button::Button;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{
    Icon, Sizable as _, TITLE_BAR_HEIGHT, TitleBar, h_flex, v_flex, window_paddings,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use inventory::Shelf;
use loading::{Loader, Stage};
use look::{CONTROL, CORNER, Look as _};
use map::{ImportWindow, MapView, PictureWindow};
use motion::{Motion, Spot, rise, slide};
use notice::News;
use onboarding::Onboarding;
use overview::shown_team;
use placement::Placement;
use press::{press, press_column, press_if};
use quests::QuestView;
use releases::Releases;
pub use reminders::Reminder;
use sessions::SessionsView;
use settings::Tab;
use skills::Sheets;
use teyvat::{Secret, SecretField};
use toggle::Toggle;
use tools::Watched;
use training::TrainingView;
use upcoming::Soon;
use whats_new::WhatsNew;
use wishes::WishView;

use self::about::Installing;
use self::menu::{
    MENU_GAP, MENU_MARGIN, MENU_PITCH, MENU_ROW, MenuRow, PastKey, SETTINGS_GAP, SETTINGS_PADDING,
    SETTINGS_ROW, heading_with, laid_out, menu_heading, menu_icon, menu_line, menu_row,
    menu_top_height,
};
use self::parts::{
    LIST_WIDTH, ROW, all_row, as_row, avatar_picture, bar, big, cell, chip, clock, day_of, dot,
    element_icon, enemy_icons, faint, hollow_dot, most_numerous, page_header, portrait, primogems,
    round, row, section, small, small_text,
};
use self::waiting::status;
use crate::arrival::Arriving;
use crate::assets::{LOGO_ICON, has_image};
use crate::engine::{Engine, Model, Status};
use crate::overlay::web::Stream;
use crate::pictures::{of_buff, picture};
use crate::settings::Settings;
use crate::text::Text;
use crate::tray::Summary;
use crate::{overlay, pictures, restart, theme};

/// gcsim and KeqingMains need the English names.
pub static ENGLISH_NAMES: LazyLock<Names> =
    LazyLock::new(|| Names::load(Lang::English).expect("data/en/names.toml"));

/// Commit this build comes from, when known.
const COMMIT: Option<&str> = option_env!("AARU_COMMIT");

/// Only the release workflow sets it: any other build says that it is unofficial. It avoids
/// mix-ups, not lies, since anyone can change the code. The signature is the real proof.
pub const OFFICIAL: bool = match option_env!("AARU_OFFICIAL") {
    Some(value) => !value.is_empty(),
    None => false,
};

const REFRESH: Duration = Duration::from_millis(200);

/// The button to press next cannot wait that long.
const REFRESH_TRAINING: Duration = Duration::from_millis(30);

/// Opacity of an artifact's substat not unlocked yet.
const INACTIVE: f32 = 0.6;

const SIDEBAR_WIDTH: f32 = 232.;

const COPIED_FOR: Duration = Duration::from_secs(2);

pub fn build() -> String {
    COMMIT.map_or_else(
        || updates::VERSION.to_owned(),
        |commit| format!("{} · {commit}", updates::VERSION),
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Overview,
    Live,
    Past(i64),
    Fights,
    Characters,
    Artifacts,
    Inventory,
    Goals,
    Achievements,
    Quests,
    Training,
    Wishes,
    Currencies,
    Exploration,
    Map,
    Settings,
}

enum Details {
    Reading,
    Found(Box<Fight>),
    /// Deleted since, or never saved.
    Missing,
}

/// Linux: giving Aaru the right to read the network.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Allowing {
    No,
    Running,
    /// This desktop cannot ask: a command does it.
    Failed,
}

pub struct Stats {
    engine: Arc<Engine>,
    names: Names,
    zones: Zones,
    achievement_texts: Texts,
    quest_texts: QuestTexts,
    settings: Settings,
    /// See `follow_animations`: brought up to date before each frame.
    animated: bool,
    tab: Tab,
    error: Option<String>,
    page: Page,
    fight_view: FightView,
    character_view: CharacterView,
    soon: Soon,
    artifact_view: ArtifactView,
    shelf: Option<Shelf>,
    /// On the page of the currencies.
    coin: Coin,
    period: ledger::Period,
    goal_view: GoalView,
    achievement_view: AchievementView,
    quest_view: QuestView,
    wish_view: WishView,
    fights_view: FightsView,
    training_view: TrainingView,
    map_view: MapView,
    /// Search on the displayed page. Belongs to the window: `None` without one.
    search: Option<Entity<InputState>>,
    enemy_search: Option<Entity<InputState>>,
    teyvat_key: Option<SecretField>,
    teyvat_token: Option<SecretField>,
    listening: Vec<Subscription>,
    /// Whether Aaru opens with the computer, once the system has answered.
    startup: Option<bool>,
    rows: UniformListScrollHandle,
    menu: UniformListScrollHandle,
    /// The fights in the menu as last worked out, and from what.
    menu_rows: RefCell<Option<(PastKey, Rc<[MenuRow]>)>>,
    /// "Copy" button used, and when.
    copied: Option<(&'static str, Instant)>,
    /// "Export" button last used: whether the file was written, and when.
    exported: Option<(&'static str, bool, Instant)>,
    overlay_open: bool,
    update: Option<String>,
    installing: Installing,
    allowing: Allowing,
    update_search: Option<Task<()>>,
    /// What the last update changed, until it is closed.
    whats_new: Option<WhatsNew>,
    releases: Releases,
    export_window: Option<ExportWindow>,
    import_window: Option<ImportWindow>,
    gift_window: Option<GiftWindow>,
    picture_window: Option<PictureWindow>,
    /// Whether the window has opened since Aaru started.
    opened_once: bool,
    news: News,
    fighting: bool,
    placement: Placement,
    stream: Stream,
    watched: Watched,
    requests: Requests,
    accounts_view: AccountsView,
    sessions_view: SessionsView,
    stage: Stage,
    /// Kept until Aaru closes for someone who has just been through it.
    onboarding: Option<Onboarding>,
    loader: Loader,
    motion: Motion,
    version: u64,
}

impl Stats {
    pub fn new(
        engine: Arc<Engine>,
        names: Names,
        zones: Zones,
        achievement_texts: Texts,
        quest_texts: QuestTexts,
        settings: Settings,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::keep_fresh(cx);
        let onboarding = {
            let mut model = engine.model();
            let onboarding = Onboarding::new(&model);
            // Nothing for others to see before the player has agreed.
            model.discord &= onboarding.is_none();
            onboarding
        };
        let mut stats = Self {
            engine,
            names,
            zones,
            achievement_texts,
            quest_texts,
            map_view: MapView::new(settings.map.clone()),
            settings,
            animated: true,
            tab: Tab::General,
            error: None,
            page: Page::Overview,
            fight_view: FightView::default(),
            character_view: CharacterView::default(),
            soon: Soon::default(),
            artifact_view: ArtifactView::default(),
            shelf: None,
            coin: Coin::Primogem,
            period: ledger::Period::default(),
            goal_view: GoalView::default(),
            achievement_view: AchievementView::default(),
            quest_view: QuestView::default(),
            wish_view: WishView::default(),
            fights_view: FightsView::default(),
            training_view: TrainingView::default(),
            search: None,
            enemy_search: None,
            teyvat_key: None,
            teyvat_token: None,
            listening: Vec::new(),
            startup: None,
            rows: UniformListScrollHandle::new(),
            menu: UniformListScrollHandle::new(),
            menu_rows: RefCell::default(),
            copied: None,
            exported: None,
            overlay_open: false,
            update: None,
            installing: Installing::No,
            allowing: Allowing::No,
            update_search: None,
            whats_new: None,
            releases: Releases::default(),
            export_window: None,
            import_window: None,
            gift_window: None,
            picture_window: None,
            opened_once: false,
            news: News::default(),
            fighting: false,
            placement: Placement::default(),
            stream: Stream::default(),
            watched: Watched::default(),
            requests: Requests::default(),
            accounts_view: AccountsView::default(),
            sessions_view: SessionsView::default(),
            stage: match onboarding {
                Some(_) => Stage::Onboarding,
                None => Stage::Loading,
            },
            onboarding,
            loader: Loader::new(),
            motion: Motion::new(),
            version: 0,
        };
        stats.follow_animations(cx);
        cx.observe_keystrokes(|this, event, window, cx| {
            // With an action, it closed something else, such as a menu.
            if event.keystroke.key == "escape" && event.action.is_none() {
                this.step_back(window, cx);
            }
        })
        .detach();
        stats.open_overlay(cx);
        stats.open_stream(cx);
        stats.look_for_updates(cx);
        stats.look_for_announcements(cx);
        stats.look_for_upcoming(cx);
        stats.look_at_startup(cx);
        stats
    }

    fn keep_fresh(cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let mut wait = REFRESH;
            let mut drawn = Instant::now();
            loop {
                cx.background_executor().timer(wait).await;
                let refreshed = this.update(cx, |this, cx| this.refresh(&mut drawn, cx));
                match refreshed {
                    Ok(next) => wait = next,
                    Err(_) => break,
                }
            }
        })
        .detach();
    }

    /// Returns how long to wait before the next look. `drawn`: when everything was last
    /// looked at.
    fn refresh(&mut self, drawn: &mut Instant, cx: &mut Context<Self>) -> Duration {
        let training = self.page == Page::Training;
        if training && self.new_attempt() {
            cx.notify();
        }
        // The player's marker must not wait: it would stop, then catch up.
        let on_map = self.page == Page::Map && self.search.is_some();
        if on_map {
            let player = self.engine.model().world.player;
            if self.map_view.is_behind(player) {
                cx.notify();
            }
        }
        let quick = training || on_map;
        // Everything else keeps its usual pace.
        if quick && drawn.elapsed() < REFRESH {
            return REFRESH_TRAINING;
        }
        *drawn = Instant::now();
        let (version, live) = {
            let model = self.engine.model();
            let live = model.live_fight();
            (model.version, live.is_some())
        };
        // A fight can end with nothing else new to display.
        if live != self.fighting {
            self.fighting = live;
            cx.notify();
        }
        let copied = self.copied.is_some_and(|(_, at)| at.elapsed() > COPIED_FOR);
        if copied {
            self.copied = None;
        }
        let exported = self
            .exported
            .is_some_and(|(_, _, at)| at.elapsed() > COPIED_FOR);
        if exported {
            self.exported = None;
        }
        let forgotten = self.forget_deleted();
        // The current DPS drops even without a new hit.
        let ticking = live && self.page == Page::Overview;
        // The first screens have delays, and may be still.
        let ticking = ticking || self.ticking();
        if version != self.version {
            self.prepare_team(cx);
        }
        if version != self.version || ticking || copied || exported || forgotten {
            self.version = version;
            cx.notify();
        }
        if quick { REFRESH_TRAINING } else { REFRESH }
    }

    /// Call when the window opens: at launch, then each time it comes back from the
    /// notification area. Everything else goes on without it.
    pub fn enter_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let search = cx.new(|cx| InputState::new(window, cx));
        let enemies = cx.new(|cx| InputState::new(window, cx));
        self.listening = vec![
            cx.subscribe(&search, |_, _, _: &InputEvent, cx| cx.notify()),
            cx.subscribe(&enemies, |_, _, _: &InputEvent, cx| cx.notify()),
            // Windows does not tell when its own choice changes.
            cx.observe_window_activation(window, |this, _, cx| {
                apply_system_reduce_motion(cx);
                this.follow_animations(cx);
            }),
            // What had the focus is gone, with its page for example: without this, Tab
            // would look for it and stay stuck.
            cx.on_focus_lost(window, |_, window, cx| window.blur(cx)),
        ];
        self.search = Some(search);
        self.enemy_search = Some(enemies);
        self.teyvat_key = Some(SecretField::new(Secret::Key, window, cx));
        self.teyvat_token = Some(SecretField::new(Secret::Token, window, cx));
        self.reset_search(window, cx);
        if matches!(self.stage, Stage::Loading) {
            self.loader = Loader::new();
        }
        if !self.opened_once {
            self.opened_once = true;
            // One after the other: the news come after the questions.
            if !self.ask_new_questions(cx) {
                self.look_for_news(Duration::ZERO, window, cx);
            }
        }
    }

    pub fn leave_window(&mut self, cx: &mut App) {
        self.search = None;
        self.enemy_search = None;
        self.teyvat_key = None;
        self.teyvat_token = None;
        self.gift_window = None;
        self.close_map(cx);
    }

    pub fn summary(&self) -> Summary {
        let model = self.engine.model();
        let text = self.text();
        let fighting = model.live_fight().is_some();
        let (_, label) = status(&model.status, text);
        Summary {
            fighting,
            failed: matches!(model.status, Status::Failed(_)),
            tip: if fighting { text.tray.fighting } else { label },
            open: text.tray.open,
            quit: text.tray.quit,
        }
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn stream(&self) -> &Stream {
        &self.stream
    }

    pub fn names(&self) -> &Names {
        &self.names
    }

    pub fn session(&self) -> Option<&Session> {
        self.training_view
            .session
            .as_ref()
            .filter(|s| s.end.is_none())
    }

    fn open_stream(&mut self, cx: &mut Context<Self>) {
        self.stream = Stream::new(&self.settings.streaming, &self.engine, cx);
    }

    /// Whether something is to be drawn over the game.
    pub fn wants_overlay(&self) -> bool {
        self.settings.over_game()
    }

    fn open_overlay(&mut self, cx: &mut Context<Self>) {
        if overlay::AVAILABLE && !self.overlay_open && self.wants_overlay() {
            self.overlay_open = true;
            overlay::open(self.engine.clone(), cx.weak_entity(), cx);
        }
    }

    fn overlay_switch(&self, cx: &mut Context<Self>) -> Toggle {
        Toggle::new("overlay")
            .checked(self.settings.overlay)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.settings.overlay = *on;
                this.open_overlay(cx);
                this.save();
                cx.notify();
            }))
    }

    /// On the Map page and in the settings. The guide of a route needs it too. Whether the DPS
    /// shows changes nothing to it.
    fn chests_switch(&self, cx: &mut Context<Self>) -> Toggle {
        Toggle::new("overlay-chests")
            .checked(self.settings.overlay_chests.on)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.settings.overlay_chests.on = *on;
                this.open_overlay(cx);
                this.save();
                cx.notify();
            }))
    }

    fn text(&self) -> &'static Text {
        Text::of(self.settings.language)
    }

    fn save(&mut self) {
        // Left before the end, the questions come back next time.
        if matches!(self.stage, Stage::Onboarding) {
            return;
        }
        self.error = self.settings.save().err().map(|e| format!("{e:#}"));
    }

    fn set_language(&mut self, lang: Lang, window: &mut Window, cx: &mut Context<Self>) {
        let changed = Names::load(lang).and_then(|names| {
            let texts = Texts::load(lang)?;
            let zones = Zones::project(lang)?;
            self.engine.model().set_language(lang)?;
            Ok((names, zones, texts, QuestTexts::load(lang)?))
        });
        match changed {
            Ok((names, zones, texts, quest_texts)) => {
                self.names = names;
                self.zones = zones;
                self.achievement_texts = texts;
                self.quest_texts = quest_texts;
                self.settings.language = lang;
                self.reset_search(window, cx);
                self.look_for_upcoming(cx);
                self.save();
            }
            Err(e) => self.error = Some(format!("{e:#}")),
        }
        cx.notify();
    }

    /// Escape: closes what was opened over the page, without choosing.
    fn step_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.loader.choosing {
            self.loader.choosing = false;
        } else if self.goal_view.adding {
            self.choose_character(window, cx);
        } else if self.goal_view.editing.is_some() {
            self.goal_view.editing = None;
        } else if self.watched.changing_key {
            self.watched.changing_key = false;
        } else if self.placement.shrink() {
        } else {
            return;
        }
        cx.notify();
    }

    fn go(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        if self.page != page {
            if self.animated {
                self.motion.change_page();
            }
            // Back from a fight, the list is where it was left.
            let same_list = matches!(
                (self.page, page),
                (Page::Fights, Page::Past(_)) | (Page::Past(_), Page::Fights)
            );
            if self.page == Page::Map {
                self.close_map(cx);
            }
            self.page = page;
            (self.goal_view.adding, self.goal_view.editing) = (false, None);
            self.watched.changing_key = false;
            if !same_list {
                self.reset_search(window, cx);
                self.rows.scroll_to_item(0, ScrollStrategy::Top);
            }
        }
        cx.notify();
    }

    fn reset_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.text();
        let placeholder = match self.page {
            Page::Artifacts => text.artifacts.search_sets,
            Page::Inventory => text.inventory.search_items,
            Page::Achievements => text.achievements.search_achievements,
            Page::Quests => text.quests.search,
            Page::Wishes => text.wishes.search_wishes,
            Page::Currencies => text.ledger.search,
            Page::Training => text.training.search_rotations,
            Page::Map if self.map_view.players_open() => text.routes.search_players,
            Page::Map if self.map_view.routes_open() => text.routes.search,
            Page::Map => text.map.search,
            Page::Fights | Page::Past(_) => text.fights.search_fights,
            _ => text.search,
        };
        let fields = [
            (&self.search, placeholder),
            (&self.enemy_search, text.fights.search_enemies),
        ];
        for (search, placeholder) in fields {
            let Some(search) = search else { continue };
            search.update(cx, |search, cx| {
                search.set_placeholder(placeholder, window, cx);
                search.set_value("", window, cx);
            });
        }
    }

    /// Downloads and decodes the team's pictures as soon as it is known, whatever
    /// the page: they are there when the overview or the overlay shows them.
    fn prepare_team(&self, cx: &mut App) {
        let team = self.engine.model().combat.team_avatars();
        // The last one asked for is downloaded first: the large ones.
        for folder in ["avatars", "splash"] {
            for id in &team {
                pictures::prepare(folder, id, cx);
            }
        }
    }

    fn query(&self, cx: &App) -> String {
        let search = self.search.as_ref();
        search.map_or_else(String::new, |s| s.read(cx).value().trim().to_lowercase())
    }

    /// After a change of filter, the long list starts again from the top.
    fn filtered(&mut self, cx: &mut Context<Self>) {
        self.rows.scroll_to_item(0, ScrollStrategy::Top);
        cx.notify();
    }

    fn source(&self, source: Source) -> String {
        match source {
            Source::Avatar {
                avatar, team: true, ..
            } => self.names.avatar(avatar),
            Source::Avatar { avatar, .. } => {
                format!("{} ({})", self.names.avatar(avatar), self.text().fight.coop)
            }
            Source::Monster(id) => self.names.monster(id),
            Source::SelfInflicted => self.text().fight.self_inflicted.into(),
            Source::Unattributed => self.text().fight.reactions.into(),
        }
    }

    fn fighter(&self, fighter: Option<&Fighter>) -> String {
        match fighter.map(|f| f.kind) {
            Some(Kind::Monster(id)) => self.names.monster(id),
            Some(Kind::Avatar(id)) => self.names.avatar(id),
            _ => self.text().fight.unknown_target.into(),
        }
    }

    /// Whether the menu has the pages that need the game. The one on display keeps its row.
    fn shows_live(&self, model: &Model) -> bool {
        model.linked() || self.page.needs_game()
    }

    /// Once the game is gone, its last fight stays on display, as a past one.
    fn follow_link(&mut self, model: &Model, window: &mut Window, cx: &mut Context<Self>) {
        if self.page == Page::Live && !model.linked() {
            let mut fights = model.combat.fights.iter().rev();
            let last = fights.find(|f| f.last_at().is_some());
            let last = last.and_then(Fight::started);
            if let Some(at) = last.filter(|at| !model.marks.is_deleted(*at)) {
                self.page = Page::Past(at);
                self.reset_search(window, cx);
            }
        }
    }

    fn page_content(
        &mut self,
        model: &Model,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let fights = &model.combat.fights;
        let last = fights.back().filter(|f| f.last_at().is_some());
        let last = last.filter(|f| f.started().is_none_or(|at| !model.marks.is_deleted(at)));
        match self.page {
            Page::Overview => self.overview(model, cx),
            Page::Characters => self.characters(model, window, cx),
            Page::Artifacts => self.artifacts(model, window, cx),
            Page::Inventory => self.inventory(model, window, cx),
            Page::Goals => self.to_do(model, window, cx),
            Page::Achievements => self.achievements(model, cx),
            Page::Quests => self.quests(model, cx),
            Page::Wishes => self.wishes(model, cx),
            Page::Currencies => self.currencies(model, cx),
            Page::Training => self.training(model, cx),
            Page::Exploration => self.exploration(model, window, cx),
            Page::Map => self.map(model, window, cx),
            Page::Fights => self.fights(model, cx),
            Page::Settings => self.settings_page(model, window, cx),
            Page::Live => match last {
                Some(fight) => self.fight(fight, model, true, cx),
                None => self.empty(&model.status),
            },
            Page::Past(at) => match (model.fight(at), model.summary(at)) {
                (Some(fight), _) => self.fight(fight, model, false, cx),
                (None, Some(summary)) => self.past_fight(&summary, model, cx),
                (None, None) => self.empty(&model.status),
            },
        }
    }
}

/// Size of the window without the shadow that Aaru draws around it on Linux.
fn inner_size(window: &Window) -> Size<Pixels> {
    let around = window_paddings(window);
    window.viewport_size() - size(around.left + around.right, around.top + around.bottom)
}

impl Render for Stats {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.follow_requests(window, cx);
        let engine = self.engine.clone();
        let model = engine.model();
        self.animated = !cx.reduce_motion();
        self.advance(&model, cx);
        self.follow_ends(window, cx);
        let asking = matches!(self.stage, Stage::Onboarding);
        let title_bar = TitleBar::new()
            .child(
                h_flex()
                    .gap_2()
                    .text_size(px(12.))
                    .text_color(theme::muted())
                    .child(Icon::empty().path(LOGO_ICON).size(px(15.)))
                    .child("Aaru"),
            )
            .children((!asking).then(|| self.notice_sign(&model, cx)).flatten());
        let root = v_flex()
            .size_full()
            .bg(theme::background())
            .text_color(theme::text())
            .text_size(px(13.))
            .child(title_bar)
            .children(self.export_window(&model, cx))
            .children(self.listing_window(&model, window, cx))
            .children(self.import_window(&model, window, cx))
            .children(self.gift_window(&model, cx))
            .children(self.picture_window(window, cx))
            .children(self.delete_window(cx))
            .children(self.hit_window(&model, cx))
            .children(self.whats_new(cx))
            .children(self.request_window(cx));
        if asking {
            let questions = self.onboarding(window, cx);
            return root.child(div().flex_1().min_h_0().w_full().children(questions));
        }
        if !matches!(self.stage, Stage::Open(_)) {
            let loading = self.loading(&model, window, cx);
            // A game too recent to be read never gets past this screen.
            let root = root.children(self.notice_line(&model, cx));
            return root.child(div().flex_1().min_h_0().w_full().child(loading));
        }
        self.follow_link(&model, window, cx);
        self.animate(&model, window);
        self.ask_prices(&model, cx);
        if let Page::Past(at) = self.page {
            self.open_details(at, &model, cx);
        }
        let content = self.page_content(&model, window, cx);
        let menu = self.enter(0.);
        let app = h_flex()
            .size_full()
            .items_start()
            .child(
                div()
                    .h_full()
                    .flex_shrink_0()
                    .ml(px((menu - 1.) * SIDEBAR_WIDTH))
                    .opacity(menu)
                    .child(self.sidebar(&model, window, cx)),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .opacity(self.enter(0.05))
                    // The menu misses the mouse leaving when it has not moved there since a
                    // context menu closed.
                    .on_mouse_move(cx.listener(|this, _, _, cx| this.point_at(None, cx)))
                    .children(self.notice_line(&model, cx))
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .child(self.turn(content))
                            .children(self.undo(cx)),
                    ),
            );
        let root = root.children(self.enlarged_screen(&model, window, cx));
        root.child(
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .w_full()
                .children(self.flight(&model, window))
                .child(app),
        )
    }
}
