//! The window: sidebar, history, and what the pages share.

mod accounts;
mod achievements;
mod artifacts;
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
mod goals;
mod inventory;
mod ledger;
mod listing;
mod loading;
mod logo;
mod look;
mod map;
pub(crate) mod motion;
mod notice;
mod onboarding;
mod overview;
mod placement;
mod press;
mod quests;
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
mod whats_new;
mod wishes;
mod zoom;

pub use reminders::Reminder;

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use aaru_core::account::achievements::Texts;
use aaru_core::account::gear;
use aaru_core::account::quests::{QUESTS, Texts as QuestTexts};
use aaru_core::capture::report;
use aaru_core::combat::training::{AVAILABLE as TRAINING, Session};
use aaru_core::combat::{Count, Element as Affinity, Entity as Fighter, Fight, Kind, Source};
use aaru_core::lang::Lang;
use aaru_core::local::discord::Link;
use aaru_core::map::zones::Zones;
use aaru_core::names::Names;
use aaru_core::online::github::Schedule;
use aaru_core::online::updates;
use aaru_core::wishes::wish_log;
use chrono::{DateTime, Local, NaiveDate};
use gpui_kit::assets::IconName;
use gpui_kit::base::{Button as Press, apply_system_reduce_motion};
use gpui_kit::component::button::Button;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{
    Icon, Sizable as _, TITLE_BAR_HEIGHT, TitleBar, h_flex, v_flex, window_paddings,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::arrival::Arriving;
use crate::assets::{LOGO_ICON, has_image};
use crate::engine::{Engine, Model, Status};
use crate::listing::Listing;
use crate::overlay;
use crate::overlay::web::Stream;
use crate::pictures::{self, picture};
use crate::restart;
use crate::settings::Settings;
use crate::text::Text;
use crate::theme;
use crate::tray::Summary;

use aaru_core::wishes::ledger::Coin;
use achievements::AchievementView;
use artifacts::ArtifactView;
use characters::CharacterView;
use export::ExportWindow;
use fight::FightView;
use fights::FightsView;
use goals::GoalView;
use inventory::Shelf;
use loading::{Loader, Stage};
use look::{CONTROL, CORNER, Look as _};
use map::{ImportWindow, MapView};
use motion::{Motion, Spot, rise, slide};
use notice::News;
use onboarding::Onboarding;
use overview::shown_team;
use placement::Placement;
use press::{press, press_column, press_if};
use quests::QuestView;
use releases::Releases;
use sessions::SessionsView;
use settings::Tab;
use skills::Sheets;
use teyvat::KeyField;
use toggle::Toggle;
use tools::Watched;
use training::TrainingView;
use upcoming::Soon;
use whats_new::WhatsNew;
use wishes::WishView;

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

/// Version and commit.
pub fn build() -> String {
    COMMIT.map_or_else(
        || updates::VERSION.to_owned(),
        |commit| format!("{} · {commit}", updates::VERSION),
    )
}

const REFRESH: Duration = Duration::from_millis(200);
/// The button to press next cannot wait that long.
const REFRESH_TRAINING: Duration = Duration::from_millis(30);
/// Width of the lists next to the menu.
const LIST_WIDTH: f32 = 256.;
/// Opacity of an artifact's substat not unlocked yet.
const INACTIVE: f32 = 0.6;
/// Width of the menu and history.
const SIDEBAR_WIDTH: f32 = 232.;
const MENU_ROW: f32 = CONTROL;
const MENU_GAP: f32 = 2.;
/// From one row of the menu to the next.
const MENU_PITCH: f32 = MENU_ROW + MENU_GAP;
/// Above the first row.
const MENU_MARGIN: f32 = 6.;
/// Of the account at the top of the menu, in the lowest window and in a high enough one.
const PROFILE_HEIGHTS: (f32, f32) = (60., 112.);
/// What the menu needs besides the account, with a past fight in sight.
const MENU_HEIGHT: f32 = 590. + MENU_PITCH;
/// Height of the settings row, over the bottom of the past fights.
const SETTINGS_ROW: f32 = MENU_ROW + SETTINGS_PADDING * 2.;
const SETTINGS_PADDING: f32 = 8.;
/// Between that row and the help beside it.
const SETTINGS_GAP: f32 = 4.;
/// Bottom of that row where nothing shows through, behind its text.
const SETTINGS_SOLID: f32 = 28.;
/// Height over which the past fights fade out above the settings row: four rows.
const PAST_FADE: f32 = 120.;
/// The same at the top, under the rows that stay.
const TOP_FADE: f32 = 20.;
/// GPUI's gradients have two colours: a curve takes several, one above the other.
const FADE_STEPS: u8 = 12;
/// Line of the title of a group.
const HEADING_LINE: f32 = 22.;
const COPIED_FOR: Duration = Duration::from_secs(2);
/// Pictures at most in front of a fight, in the history and on its page.
const ENEMY_ICONS: usize = 3;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Overview,
    /// The current fight, or the last one.
    Live,
    /// A past fight, identified by the time of its first hit.
    Past(i64),
    /// All of them.
    Fights,
    Characters,
    Artifacts,
    Inventory,
    Goals,
    Achievements,
    Quests,
    Training,
    Wishes,
    Exploration,
    Map,
    Settings,
}

/// Over the bottom of the list: its rows melt into the menu, slowly at both ends
/// so that no edge shows. At the end of the list, only the settings row is covered.
fn fade_out(list: &UniformListScrollHandle) -> impl IntoElement {
    let scroll = list.0.borrow().base_handle.clone();
    // Painted after the list, which has just updated its position.
    let paint = move |bounds: Bounds<Pixels>, (), window: &mut Window, _: &mut App| {
        let below = scroll.max_offset().y + scroll.offset().y;
        let height = SETTINGS_ROW - SETTINGS_SOLID + below.as_f32().clamp(0., PAST_FADE);
        let shade = |place: f32| {
            let eased = place * place * (3. - 2. * place);
            theme::sidebar().opacity(eased)
        };
        // On whole pixels of the screen, or lines show between the steps.
        let scale = window.scale_factor();
        let edge = |place: f32| {
            let y = bounds.bottom() - px(SETTINGS_SOLID + height * (1. - place));
            px((y.as_f32() * scale).round() / scale)
        };
        for step in 0..FADE_STEPS {
            let from = f32::from(step) / f32::from(FADE_STEPS);
            let to = f32::from(step + 1) / f32::from(FADE_STEPS);
            let area = Bounds::from_corners(
                point(bounds.left(), edge(from)),
                point(bounds.right(), edge(to)),
            );
            let gradient = linear_gradient(
                180.,
                linear_color_stop(shade(from), 0.),
                linear_color_stop(shade(to), 1.),
            );
            window.paint_quad(fill(area, gradient));
        }
        let solid = Bounds::from_corners(point(bounds.left(), edge(1.)), bounds.bottom_right());
        window.paint_quad(fill(solid, theme::sidebar()));
        // At the top too, once something is hidden there.
        let above = (-scroll.offset().y).clamp(px(0.), px(TOP_FADE));
        let area = Bounds::new(bounds.origin, size(bounds.size.width, above));
        let gradient = linear_gradient(
            180.,
            linear_color_stop(theme::sidebar(), 0.),
            linear_color_stop(theme::sidebar().opacity(0.), 1.),
        );
        window.paint_quad(fill(area, gradient));
    };
    canvas(|_, _, _| (), paint).absolute().inset_0()
}

/// What the part of the menu that scrolls depends on.
#[derive(PartialEq)]
struct PastKey {
    account: Option<u64>,
    /// Fights saved, deleted and pinned.
    saved: usize,
    deleted: usize,
    pinned: usize,
    last: Option<i64>,
    /// The last one of this session, and whether it still goes on: it may be hidden after.
    current: Option<i64>,
    fighting: bool,
    listing: Listing,
    count: Count,
    /// Whether the pages that need the game are there.
    live: bool,
}

/// A row of the part of the menu that scrolls. They all have the same height.
enum MenuRow {
    Account,
    World,
    Fights,
    Page(Page),
    Day(NaiveDate),
    /// By the time of its first hit.
    Fight(i64),
    NoFight,
    /// Nothing, at the end.
    Space,
}

impl MenuRow {
    /// The page it opens.
    fn page(&self) -> Option<Page> {
        match *self {
            Self::Page(page) => Some(page),
            Self::Fight(at) => Some(Page::Past(at)),
            _ => None,
        }
    }
}

/// What a fight's file holds.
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
    /// The desktop is asking for the password.
    Running,
    /// This desktop cannot ask: a command does it.
    Failed,
}

/// Where the installation of an update is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Installing {
    No,
    Running,
    /// Installed, but this is still the previous version running.
    Done,
    Failed,
    /// Not signed as it should be: nothing to open, nor to install by hand.
    Refused,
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
    /// Section open in the settings.
    tab: Tab,
    /// Last failure, shown in the settings.
    error: Option<String>,
    page: Page,
    fight_view: FightView,
    character_view: CharacterView,
    soon: Soon,
    artifact_view: ArtifactView,
    /// Filter of the Inventory page.
    shelf: Option<Shelf>,
    /// The history on display instead of the bag.
    coin: Option<Coin>,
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
    /// The same among the enemies whose fights can be hidden.
    enemy_search: Option<Entity<InputState>>,
    /// For the key of Teyvat.me, in the settings. The same.
    teyvat_key: Option<KeyField>,
    /// What listens to the window.
    listening: Vec<Subscription>,
    /// Whether Aaru opens with the computer, once the system has answered.
    startup: Option<bool>,
    /// Scroll position of the long list on display.
    rows: UniformListScrollHandle,
    /// The same for the fights in the menu.
    menu: UniformListScrollHandle,
    /// The fights in the menu as last worked out, and from what.
    menu_rows: RefCell<Option<(PastKey, Rc<[MenuRow]>)>>,
    /// "Copy" button used, and when.
    copied: Option<(&'static str, Instant)>,
    /// "Export" button last used: whether the file was written, and when.
    exported: Option<(&'static str, bool, Instant)>,
    overlay_open: bool,
    /// Newer version published on GitHub.
    update: Option<String>,
    installing: Installing,
    allowing: Allowing,
    /// Looks for it; dropping it stops the search.
    update_search: Option<Task<()>>,
    /// What the last update changed, until it is closed.
    whats_new: Option<WhatsNew>,
    releases: Releases,
    export_window: Option<ExportWindow>,
    import_window: Option<ImportWindow>,
    /// Whether the window has opened since Aaru started.
    opened_once: bool,
    news: News,
    /// Whether the menu shows a fight going on.
    fighting: bool,
    /// The overlay in the settings.
    placement: Placement,
    /// The overlay as a web page.
    stream: Stream,
    /// On the settings page of the WebSocket.
    watched: Watched,
    sessions_view: SessionsView,
    stage: Stage,
    /// Kept until Aaru closes for someone who has just been through it.
    onboarding: Option<Onboarding>,
    loader: Loader,
    motion: Motion,
    version: u64,
}

impl Stats {
    #[expect(clippy::too_many_lines, reason = "older than the limit")]
    pub fn new(
        engine: Arc<Engine>,
        names: Names,
        zones: Zones,
        achievement_texts: Texts,
        quest_texts: QuestTexts,
        settings: Settings,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.spawn(async move |this, cx| {
            let mut wait = REFRESH;
            let mut drawn = Instant::now();
            loop {
                cx.background_executor().timer(wait).await;
                let refreshed = this.update(cx, |this, cx| {
                    let training = this.page == Page::Training;
                    if training && this.new_attempt() {
                        cx.notify();
                    }
                    // The player's marker must not wait: it would stop, then catch up.
                    let on_map = this.page == Page::Map && this.search.is_some();
                    if on_map {
                        let player = this.engine.model().world.player;
                        if this.map_view.is_behind(player) {
                            cx.notify();
                        }
                    }
                    let quick = training || on_map;
                    // Everything else keeps its usual pace.
                    if quick && drawn.elapsed() < REFRESH {
                        return REFRESH_TRAINING;
                    }
                    drawn = Instant::now();
                    let (version, live) = {
                        let model = this.engine.model();
                        let live = model.live_fight();
                        (model.version, live.is_some())
                    };
                    // A fight can end with nothing else new to display.
                    if live != this.fighting {
                        this.fighting = live;
                        cx.notify();
                    }
                    let copied = this.copied.is_some_and(|(_, at)| at.elapsed() > COPIED_FOR);
                    if copied {
                        this.copied = None;
                    }
                    let exported = this
                        .exported
                        .is_some_and(|(_, _, at)| at.elapsed() > COPIED_FOR);
                    if exported {
                        this.exported = None;
                    }
                    let forgotten = this.forget_deleted();
                    // The current DPS drops even without a new hit.
                    let ticking = live && this.page == Page::Overview;
                    // The first screens have delays, and may be still.
                    let ticking = ticking || this.ticking();
                    if version != this.version {
                        this.prepare_team(cx);
                    }
                    if version != this.version || ticking || copied || exported || forgotten {
                        this.version = version;
                        cx.notify();
                    }
                    if quick { REFRESH_TRAINING } else { REFRESH }
                });
                match refreshed {
                    Ok(next) => wait = next,
                    Err(_) => break,
                }
            }
        })
        .detach();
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
            coin: None,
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
            opened_once: false,
            news: News::default(),
            fighting: false,
            placement: Placement::default(),
            stream: Stream::default(),
            watched: Watched::default(),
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
        self.teyvat_key = Some(KeyField::new(window, cx));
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

    /// The window is closed, and Aaru goes on in the notification area.
    pub fn leave_window(&mut self, cx: &mut App) {
        self.search = None;
        self.enemy_search = None;
        self.teyvat_key = None;
        self.close_map(cx);
    }

    /// For the notification area and the taskbar.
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

    /// Follows the setting: looks now then every few minutes, or forgets about it.
    fn look_for_updates(&mut self, cx: &mut Context<Self>) {
        // An update being installed stays on display.
        if !matches!(self.installing, Installing::Running | Installing::Done) {
            self.update = None;
            self.installing = Installing::No;
        }
        self.update_search = self.settings.updates.then(|| {
            cx.spawn(async move |this, cx| {
                let mut schedule = Schedule::updates();
                loop {
                    let search = cx.background_executor().spawn(async { updates::newer() });
                    let answer = search.await;
                    let wait = schedule.next(answer.is_ok());
                    let found = answer.ok().flatten();
                    let shown = this.update(cx, |this, cx| {
                        // No answer does not undo an earlier one.
                        if found.is_some() && this.installing == Installing::No {
                            this.update = found;
                            cx.notify();
                        }
                    });
                    if shown.is_err() {
                        break;
                    }
                    cx.background_executor().timer(wait).await;
                }
            })
        });
    }

    /// The training under way.
    pub fn session(&self) -> Option<&Session> {
        self.training_view
            .session
            .as_ref()
            .filter(|s| s.end.is_none())
    }

    /// Opens or closes the web page of the overlay, as the settings say.
    fn open_stream(&mut self, cx: &mut Context<Self>) {
        self.stream = Stream::new(&self.settings.streaming, &self.engine, cx);
    }

    /// Whether something is to be drawn over the game.
    pub fn wants_overlay(&self) -> bool {
        self.settings.over_game()
    }

    /// Opens the overlay's window the first time it is wanted.
    fn open_overlay(&mut self, cx: &mut Context<Self>) {
        if overlay::AVAILABLE && !self.overlay_open && self.wants_overlay() {
            self.overlay_open = true;
            overlay::open(self.engine.clone(), cx.weak_entity(), cx);
        }
    }

    /// The same setting on the Training page and in the settings.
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

    /// Opens a page, with an empty search.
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
            Page::Inventory if self.coin.is_some() => text.ledger.search,
            Page::Inventory => text.inventory.search_items,
            Page::Achievements => text.achievements.search_achievements,
            Page::Quests => text.quests.search,
            Page::Wishes => text.wishes.search_wishes,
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

    /// The search, ready to compare with lowercase names.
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

    fn nav(
        &self,
        id: impl Into<ElementId>,
        icon: IconName,
        label: String,
        detail: Option<String>,
        page: Page,
        cx: &mut Context<Self>,
    ) -> Press {
        self.nav_with(id, menu_icon(icon), label, detail, page, cx)
    }

    fn nav_with(
        &self,
        id: impl Into<ElementId>,
        lead: impl IntoElement,
        label: String,
        detail: Option<String>,
        page: Page,
        cx: &mut Context<Self>,
    ) -> Press {
        let active = self.page == page;
        self.menu_spot(
            menu_line(id, label.clone(), lead, active),
            Spot::Page(page),
            cx,
        )
        .on_click(cx.listener(move |this, _, window, cx| this.go(page, window, cx)))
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

    fn sidebar(&self, model: &Model, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let (color, label) = status(&model.status, text);
        let (discord, hint) = match model.link {
            Link::Off => (theme::muted(), text.discord.off),
            Link::Searching => (theme::yellow(), text.discord.searching),
            Link::Connected => (theme::green(), text.discord.connected),
        };
        // A low window takes from the namecard, not from the fights.
        let (low, high) = PROFILE_HEIGHTS;
        let height = (f32::from(inner_size(window).height) - MENU_HEIGHT).clamp(low, high);

        v_flex()
            .w(px(SIDEBAR_WIDTH))
            .flex_shrink_0()
            .h_full()
            .bg(theme::sidebar())
            .border_r_1()
            .border_color(theme::border())
            .children(self.account_header(model, height, cx))
            .child(
                v_flex()
                    .id("menu")
                    .flex_1()
                    .min_h_0()
                    .on_hover(cx.listener(|this, over: &bool, _, cx| {
                        if !over {
                            this.point_at(None, cx);
                        }
                    }))
                    .relative()
                    .child(self.menu_marks())
                    .child(self.menu_top(model, cx))
                    .child(
                        v_flex()
                            .relative()
                            .flex_1()
                            .min_h_0()
                            .child(self.menu_list(model, cx))
                            .child(self.menu_marks_above())
                            .child(self.settings_row(cx)),
                    ),
            )
            .child(
                h_flex()
                    .h(px(36.))
                    .flex_shrink_0()
                    .px_4()
                    .gap_2()
                    .border_t_1()
                    .border_color(theme::border())
                    .text_size(px(12.))
                    .text_color(theme::muted())
                    .child(dot(color))
                    .child(label)
                    .child(div().flex_1())
                    .child(
                        h_flex()
                            .id("discord-link")
                            .flex_shrink_0()
                            .gap_2()
                            .child(dot(discord))
                            .child("Discord")
                            .tooltip(move |window, cx| Tooltip::new(hint).build(window, cx)),
                    ),
            )
            .child(self.build_info(cx))
    }

    /// A row of the menu, whose background is drawn apart: one for all of them, which slides
    /// to the row under the mouse.
    fn menu_spot(&self, row: Press, spot: Spot, cx: &mut Context<Self>) -> Press {
        // Not `hover`: it stays on a row that the wheel took away from the mouse.
        let lit = self.motion.menu.is_lit(spot);
        row.when(lit, |this| this.text_color(theme::text()))
            .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                // The menu itself tells when the mouse leaves: going from one row to the
                // next must not send the background back.
                if *over {
                    this.point_at(Some(spot), cx);
                }
            }))
    }

    fn point_at(&mut self, spot: Option<Spot>, cx: &mut Context<Self>) {
        if self.motion.menu.pointed != spot {
            self.motion.menu.pointed = spot;
            cx.notify();
        }
    }

    /// Keeps a row lit until its context menu closes.
    fn hold_row(&mut self, spot: Spot, menu: &Entity<PopupMenu>, cx: &mut Context<Self>) {
        let id = menu.entity_id();
        self.motion.menu.held = Some((spot, id));
        cx.subscribe(menu, move |this, _, _: &DismissEvent, cx| {
            this.release_row(id, cx);
        })
        .detach();
        // A menu whose row is gone never says that it closes.
        cx.observe_release(menu, move |this, _, cx| this.release_row(id, cx))
            .detach();
        cx.notify();
    }

    fn release_row(&mut self, menu: EntityId, cx: &mut Context<Self>) {
        // Another row may have opened its own since.
        if self.motion.menu.held.is_some_and(|(_, held)| held == menu) {
            self.motion.menu.held = None;
            self.motion.menu.released = true;
            cx.notify();
        }
    }

    /// The pages that stay in sight.
    fn menu_top(&self, model: &Model, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = Page::MENU[0].iter();
        v_flex()
            .relative()
            .flex_shrink_0()
            .overflow_hidden()
            .pt(px(MENU_MARGIN))
            .children(rows.map(|page| menu_slot().child(self.page_row(*page, model, cx))))
    }

    /// One of the pages of `Page::MENU`.
    fn page_row(&self, page: Page, model: &Model, cx: &mut Context<Self>) -> Press {
        let text = self.text();
        let count = |n: usize| (n > 0).then(|| text.number(n as f64));
        let (icon, label, detail) = match page {
            Page::Overview => (IconName::House, text.menu.overview, None),
            Page::Goals => (
                IconName::ListTodo,
                text.menu.to_do,
                count(model.plans().len()),
            ),
            Page::Characters => (
                IconName::Users,
                text.menu.characters,
                count(model.roster.characters.len()),
            ),
            Page::Artifacts => (
                IconName::Gem,
                text.menu.artifacts,
                count(model.roster.artifact_count()),
            ),
            Page::Inventory => (IconName::Backpack, text.menu.inventory, None),
            Page::Achievements => {
                let done = model.account.achievements.values().filter(|p| p.done);
                (
                    IconName::Trophy,
                    text.menu.achievements,
                    count(done.count()),
                )
            }
            Page::Quests => {
                let done = &model.account.quests;
                let done = QUESTS.iter().filter(|quest| quest.is_done(done));
                (IconName::BookOpen, text.quests.title, count(done.count()))
            }
            Page::Wishes => (
                IconName::Sparkles,
                text.menu.wishes,
                count(model.wishes.wishes.len()),
            ),
            Page::Exploration => {
                let ratio = exploration::explored(model);
                let detail = ratio.map(|ratio| text.explored(ratio));
                (IconName::Compass, text.menu.exploration, detail)
            }
            Page::Map => (IconName::Map, text.map.title, None),
            Page::Live => (IconName::Activity, text.menu.live, None),
            Page::Training => (IconName::Target, text.menu.training, None),
            Page::Fights => {
                let rows = self.menu_rows(model);
                let fights = rows.iter().filter(|row| matches!(row, MenuRow::Fight(_)));
                (
                    IconName::List,
                    text.fights.all_fights,
                    count(fights.count()),
                )
            }
            Page::Past(_) | Page::Settings => unreachable!("not in the menu"),
        };
        let fighting = page == Page::Live && model.live_fight().is_some();
        self.nav(label, icon, label.into(), detail, page, cx)
            .when(fighting, |this| this.child(dot(theme::red())))
    }

    /// Alone at the bottom, with no background: the past fights go on under it, and
    /// one gradient hides them both above and behind it.
    fn settings_row(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let (settings, help) = (text.menu.settings, text.settings.help);
        let shown = self.page == Page::Settings;
        let helped = shown && self.tab == Tab::Help;
        h_flex()
            .absolute()
            .bottom_0()
            .left_0()
            .right_0()
            .h(px(SETTINGS_ROW))
            .px_2()
            .py(px(SETTINGS_PADDING))
            .gap(px(SETTINGS_GAP))
            // A click here is never for the fight behind.
            .block_mouse_except_scroll()
            .child(
                self.menu_spot(
                    menu_line(
                        "settings",
                        settings,
                        menu_icon(IconName::Settings),
                        shown && !helped,
                    ),
                    Spot::Page(Page::Settings),
                    cx,
                )
                .flex_1()
                .min_w_0()
                .on_click(cx.listener(|this, _, window, cx| {
                    // The help has its own button.
                    let tab = match this.tab {
                        Tab::Help => Tab::General,
                        tab => tab,
                    };
                    this.open_settings(tab, window, cx);
                }))
                .child(settings),
            )
            .child(
                self.menu_spot(
                    menu_line("help", help, menu_icon(IconName::LifeBuoy), helped),
                    Spot::Help,
                    cx,
                )
                .w(px(MENU_ROW))
                .flex_shrink_0()
                .px_0()
                .justify_center()
                .on_click(cx.listener(|this, _, window, cx| {
                    this.open_settings(Tab::Help, window, cx);
                }))
                .tooltip(move |window, cx| Tooltip::new(help).build(window, cx)),
            )
    }

    /// The groups of pages, then every fight by day, which scroll together. Only the
    /// visible rows are drawn.
    fn menu_list(&self, model: &Model, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = self.menu_rows(model);
        let count = rows.len();
        let draw =
            move |this: &mut Self, range: Range<usize>, _: &mut Window, cx: &mut Context<Self>| {
                let engine = this.engine.clone();
                let model = engine.model();
                let today = Local::now().date_naive();
                let shown = rows.get(range).unwrap_or_default().iter();
                let shown = shown.map(|row| {
                    let text = this.text();
                    let line = match *row {
                        MenuRow::Account => menu_heading(text.export.account).into_any_element(),
                        MenuRow::World => menu_heading(text.menu.world).into_any_element(),
                        MenuRow::Fights => menu_heading(text.menu.fights).into_any_element(),
                        MenuRow::Page(page) => this.page_row(page, &model, cx).into_any_element(),
                        MenuRow::Day(day) => h_flex()
                            .size_full()
                            .px_2()
                            .text_size(px(11.))
                            .text_color(theme::muted())
                            .child(text.day(day, today))
                            .into_any_element(),
                        MenuRow::Fight(at) => this.past_row(at, &model, cx),
                        MenuRow::NoFight => h_flex()
                            .h(px(MENU_ROW))
                            .px_2()
                            .text_color(theme::muted())
                            .child(text.no_fight)
                            .into_any_element(),
                        MenuRow::Space => div().into_any_element(),
                    };
                    menu_slot().child(line)
                });
                shown.collect::<Vec<_>>()
            };
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .child(
                uniform_list("menu-list", count, cx.processor(draw))
                    .size_full()
                    .track_scroll(&self.menu),
            )
            .child(fade_out(&self.menu))
            .vertical_scrollbar(&self.menu)
    }

    fn past_row(&self, at: i64, model: &Model, cx: &mut Context<Self>) -> AnyElement {
        let Some(fight) = model.summary(at) else {
            return div().into_any_element();
        };
        let text = self.text();
        let stats = cx.entity();
        let pinned = model.marks.pinned.contains(&at);
        // A fight still going on would come back at the next hit.
        let live = model.live_fight().and_then(Fight::started) == Some(at);
        self.nav_with(
            ("fight", at as u64),
            enemy_icons(&fight.enemies),
            self.title(&fight.enemies),
            Some(clock(at, "%H:%M")),
            Page::Past(at),
            cx,
        )
        .context_menu(move |menu, _, cx| {
            let open = cx.entity();
            stats.update(cx, |this, cx| {
                this.hold_row(Spot::Page(Page::Past(at)), &open, cx);
            });
            let (pin, delete) = (stats.clone(), stats.clone());
            let label = if pinned {
                text.fights.unpin
            } else {
                text.fights.pin_short
            };
            let item = PopupMenuItem::new(label).icon(Icon::new(IconName::Pin));
            let menu = menu.item(item.on_click(move |_, _, cx| {
                pin.update(cx, |this, cx| this.pin_fight(at, cx));
            }));
            let item = PopupMenuItem::new(text.fights.delete).icon(Icon::new(IconName::Trash));
            menu.item(item.disabled(live).on_click(move |_, _, cx| {
                delete.update(cx, |this, cx| this.delete_fight(at, cx));
            }))
        })
        .into_any_element()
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

    /// Worked out again only when a fight is added, or when the game comes or goes.
    fn menu_rows(&self, model: &Model) -> Rc<[MenuRow]> {
        let current = model.combat.fights.back().and_then(Fight::started);
        let last = model.history.last().map(|f| f.at);
        let live = self.shows_live(model);
        let key = PastKey {
            account: model.uid,
            saved: model.history.len(),
            deleted: model.marks.deleted.len(),
            pinned: model.marks.pinned.len(),
            last,
            current,
            fighting: model.live_fight().is_some(),
            listing: model.listing.clone(),
            count: model.count,
            live,
        };
        if let Some((known, rows)) = &*self.menu_rows.borrow()
            && *known == key
        {
            return rows.clone();
        }
        let pages = |group: usize| {
            let shown = Page::MENU[group].iter();
            let shown = shown.filter(|page| page.exists() && (live || !page.needs_game()));
            shown.map(|page| MenuRow::Page(*page))
        };
        let mut rows = vec![MenuRow::Account];
        rows.extend(pages(1));
        rows.push(MenuRow::World);
        rows.extend(pages(2));
        rows.push(MenuRow::Fights);
        rows.extend(pages(3));
        let mut before = None;
        for fight in model.listed() {
            let day = day_of(fight.at);
            if day != before {
                rows.extend(day.map(MenuRow::Day));
                before = day;
            }
            rows.push(MenuRow::Fight(fight.at));
        }
        if before.is_none() {
            rows.push(MenuRow::NoFight);
        }
        // At the end of the list, the last fights rise above the settings row.
        let height = SETTINGS_ROW / MENU_PITCH;
        rows.extend((0..height.ceil() as usize).map(|_| MenuRow::Space));
        let rows: Rc<[MenuRow]> = rows.into();
        *self.menu_rows.borrow_mut() = Some((key, rows.clone()));
        rows
    }

    /// A click on the version at the bottom left, when there is a newer one.
    fn click_update(&mut self, cx: &mut Context<Self>) {
        match self.installing {
            Installing::No => self.install_update(cx),
            Installing::Running | Installing::Refused => {}
            Installing::Done => restart::try_now(cx),
            Installing::Failed => cx.open_url(updates::PAGE),
        }
    }

    fn install_update(&mut self, cx: &mut Context<Self>) {
        let Some(version) = self.update.clone() else {
            return;
        };
        self.installing = Installing::Running;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let install = cx.background_executor().spawn(async move {
                let program = updates::download(&version)?;
                updates::install(restart::program()?, &program)
            });
            let installed = install.await;
            let _ = this.update(cx, |this, cx| {
                this.installing = match installed {
                    Ok(()) => Installing::Done,
                    Err(e) => {
                        eprintln!("cannot update: {e:#}");
                        if e.is::<updates::Refused>() {
                            Installing::Refused
                        } else {
                            Installing::Failed
                        }
                    }
                };
                if this.installing == Installing::Done {
                    restart::try_now(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Name, version and commit. A click opens the release notes or, with a newer version
    /// and its orange dot, installs it.
    fn build_info(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let (label, tip) = match (self.installing, &self.update) {
            (Installing::No, None) => (None, None),
            (Installing::No, Some(version)) => {
                (None, Some(format!("{} {version}", text.updates.ready)))
            }
            (Installing::Running, _) => (
                Some(text.updates.updating),
                Some(text.updates.updating_detail.into()),
            ),
            (Installing::Done, _) => (
                Some(text.updates.done),
                Some(text.updates.done_detail.into()),
            ),
            (Installing::Failed, _) => (
                Some(text.updates.failed),
                Some(text.updates.failed_detail.into()),
            ),
            (Installing::Refused, _) => (
                Some(text.updates.refused),
                Some(text.updates.refused_detail.into()),
            ),
        };
        let build = label.map_or_else(build, str::to_owned);
        let clickable = !matches!(self.installing, Installing::Running | Installing::Refused);
        press_if(clickable, "about", format!("Aaru {build}"))
            .h(px(if OFFICIAL { 36. } else { 50. }))
            .flex_shrink_0()
            .px_4()
            .gap_2()
            .border_t_1()
            .border_color(theme::border())
            .text_size(px(12.))
            .text_color(theme::muted())
            .child(Icon::empty().path(LOGO_ICON).size(px(14.)))
            .child(
                v_flex()
                    .flex_1()
                    .child(
                        h_flex()
                            .gap_2()
                            .child(div().text_color(theme::secondary()).child("Aaru"))
                            .child(build),
                    )
                    .when(!OFFICIAL, |this| this.child(text.status.unofficial)),
            )
            .when(tip.is_none(), |this| {
                let notes = text.updates.release_notes;
                this.hover(|style| style.bg(theme::hover()))
                    .tooltip(move |window, cx| Tooltip::new(notes).build(window, cx))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_settings(Tab::Releases, window, cx);
                    }))
            })
            .when_some(tip, |this, tip| {
                this.child(dot(theme::orange()))
                    .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                    .when(clickable, |this| {
                        this.hover(|style| style.bg(theme::hover()))
                            .on_click(cx.listener(|this, _, _, cx| this.click_update(cx)))
                    })
            })
    }

    fn search_box(&self) -> Div {
        h_flex()
            .h(px(44.))
            .flex_shrink_0()
            .px_2()
            .border_b_1()
            .border_color(theme::border())
            .children(self.search.as_ref().map(|search| {
                Input::new(search).appearance(false).cleanable(true).prefix(
                    Icon::new(IconName::Search)
                        .size(px(14.))
                        .text_color(theme::muted()),
                )
            }))
    }

    /// Left column of a page: search, then list.
    fn side_list(&self, rows: Vec<impl IntoElement>) -> impl IntoElement {
        self.side_list_with(rows, None, None)
    }

    /// The same, with buttons beside the search and filters under it.
    fn side_list_with(
        &self,
        rows: Vec<impl IntoElement>,
        tools: Option<AnyElement>,
        filters: Option<AnyElement>,
    ) -> impl IntoElement {
        let blocks = self.blocks();
        let rows = rows.into_iter().enumerate();
        let rows = rows.map(|(i, row)| rise(blocks.step(i), row));
        v_flex()
            .w(px(LIST_WIDTH))
            .h_full()
            .flex_shrink_0()
            .border_r_1()
            .border_color(theme::border())
            .child(self.search_box().children(tools))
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

    /// Long list where only the visible rows are drawn.
    fn long_list<R: IntoElement>(
        &self,
        id: &'static str,
        count: usize,
        rows: impl 'static + Fn(Range<usize>, &mut Window, &mut App) -> Vec<R>,
    ) -> AnyElement {
        // The rows come in one after the other.
        let blocks = self.blocks();
        let rows = move |range: Range<usize>, window: &mut Window, cx: &mut App| {
            let first = range.start;
            let rows = rows(range, window, cx).into_iter().enumerate();
            rows.map(|(i, row)| rise(blocks.step(first + i), row).w_full())
                .collect()
        };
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

    /// To complete with its look.
    fn copy_button(
        &self,
        id: &'static str,
        label: &'static str,
        content: impl Fn(&mut App) -> String + 'static,
        cx: &mut Context<Self>,
    ) -> Button {
        let copied = self.copied.is_some_and(|(button, _)| button == id);
        let (icon, label) = if copied {
            (IconName::Check, self.text().export.copied)
        } else {
            (IconName::Copy, label)
        };
        Button::new(id)
            .icon(Icon::new(icon))
            .label(label)
            .on_click(cx.listener(move |this, _, _, cx| {
                let content = content(cx);
                cx.write_to_clipboard(ClipboardItem::new_string(content));
                this.copied = Some((id, Instant::now()));
                cx.notify();
            }))
    }

    /// To complete with its look. Copies what helps to understand a problem, see `report`.
    fn copy_diagnostics(
        &self,
        label: &'static str,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Button {
        let graphics = window.gpu_specs().map(|gpu| {
            let software = if gpu.is_software_emulated {
                ", software"
            } else {
                ""
            };
            let GpuSpecs {
                device_name,
                driver_name,
                driver_info,
                ..
            } = gpu;
            format!("{device_name}, {driver_name} {driver_info}{software}")
        });
        let on = |on| if on { "on" } else { "off" };
        let settings = &self.settings;
        let mut chosen = format!(
            "{}, Discord {}, tools {}, images {}",
            settings.language.name(),
            on(settings.discord),
            on(settings.tools.on),
            on(settings.images)
        );
        if overlay::AVAILABLE {
            chosen += &format!(", overlay {}", on(settings.overlay));
            chosen += &format!(", buffs {}", on(settings.shows_buffs()));
            chosen += &format!(", pity {}", on(settings.shows_pity()));
            chosen += &format!(", radiance {}", on(settings.shows_radiance()));
        }
        chosen += &format!(", OBS {}", on(settings.streaming.on));
        let content = move |_: &mut App| {
            if let Some(graphics) = &graphics {
                report::note("Graphics", graphics);
            }
            report::note("Settings", &chosen);
            let found = wish_log::finds_game();
            report::note(
                "Game folder found, for the wishes",
                if found { "yes" } else { "no" },
            );
            report::text()
        };
        self.copy_button("copy-diagnostics", label, content, cx)
    }

    /// Empty page until the game has sent something.
    fn nothing_yet(&self, icon: IconName, title: &'static str) -> AnyElement {
        self.nothing(icon, title, self.text().filled_by_game)
    }

    fn nothing(&self, icon: IconName, title: &'static str, detail: &'static str) -> AnyElement {
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .gap_2()
            .child(Icon::new(icon).size(px(24.)).text_color(theme::muted()))
            .child(div().font_weight(FontWeight::MEDIUM).child(title))
            .child(div().text_color(theme::muted()).child(detail))
            .into_any_element()
    }

    /// An enemy's resistances, all eight. The usual 10% stays in the background. `now` when
    /// they can have changed: red when it resists more than usual, green when it is weaker.
    fn resists(&self, enemy: u64, usual: [f32; 8], now: Option<[f32; 8]>) -> Div {
        let text = self.text();
        let now = now.unwrap_or(usual).into_iter().zip(usual);
        let values = gear::RESISTS.into_iter().zip(now).enumerate();
        h_flex()
            .flex_wrap()
            .gap_x(px(14.))
            .gap_y(px(4.))
            .child(small(text.fight.resistances))
            .children(values.map(|(i, (element, (value, usual)))| {
                let color = match value - usual {
                    change if change > 0.001 => theme::red(),
                    change if change < -0.001 => theme::green(),
                    _ if (value - 0.1).abs() < 0.001 => theme::muted(),
                    _ => theme::text(),
                };
                h_flex()
                    .id(("resist", enemy * 8 + i as u64))
                    .gap(px(5.))
                    .text_size(px(12.))
                    .text_color(color)
                    .child(element_icon(element, 14.))
                    .child(text.percent(f64::from(value)))
                    .tooltip(move |window, cx| {
                        Tooltip::new(text.element(element)).build(window, cx)
                    })
            }))
    }

    /// The fight's enemies, most numerous first.
    fn title(&self, enemies: &[(u64, usize)]) -> String {
        let names = enemies.iter().map(|(id, n)| (self.names.monster(*id), *n));
        let names: Vec<String> = most_numerous(names)
            .into_iter()
            .map(|(name, count)| match count {
                1 => name,
                _ => format!("{name} ×{count}"),
            })
            .collect();
        match names.is_empty() {
            true => self.text().fight.name.into(),
            false => names.join(", "),
        }
    }

    fn header(&self, icon: impl IntoElement, title: String, detail: Option<String>) -> Div {
        h_flex()
            .h(px(44.))
            .flex_shrink_0()
            .px_5()
            .gap_2()
            .border_b_1()
            .border_color(theme::border())
            .child(icon)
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

    fn explain(&self, status: &Status) -> (IconName, &'static str, &'static str) {
        let text = self.text();
        match status {
            Status::Starting => (
                IconName::Radio,
                text.status.starting,
                text.status.starting_detail,
            ),
            Status::Waiting => (IconName::Radio, text.status.ready, text.status.ready_detail),
            Status::Opened => (
                IconName::Radio,
                text.status.opened,
                text.status.opened_detail,
            ),
            Status::Connecting => (
                IconName::Radio,
                text.status.connecting,
                text.status.connecting_detail,
            ),
            Status::LoginMissed => (
                IconName::Power,
                text.status.login_missed,
                text.status.login_missed_detail,
            ),
            Status::KeyLost => (
                IconName::KeyRound,
                text.status.key_lost,
                text.status.key_lost_detail,
            ),
            Status::Incomplete => (
                IconName::TriangleAlert,
                text.status.incomplete,
                text.status.incomplete_detail,
            ),
            Status::Failed(_) => (
                IconName::TriangleAlert,
                text.status.failed,
                text.status.failed_detail,
            ),
            Status::Playing | Status::Replay => {
                (IconName::Swords, text.no_fight, text.fight.no_hits_detail)
            }
        }
    }

    /// What to do when the session cannot be read.
    fn restart_steps(&self, status: &Status) -> Option<AnyElement> {
        let text = &self.text().status;
        let steps = match status {
            Status::LoginMissed | Status::KeyLost => text.restart_steps,
            Status::Incomplete => text.login_steps,
            _ => return None,
        };
        let steps = steps.iter().enumerate().map(|(i, step)| {
            h_flex()
                .gap_2()
                .child(
                    div()
                        .size(px(20.))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(theme::selected())
                        .text_size(px(11.))
                        .child((i + 1).to_string()),
                )
                .child(*step)
        });
        Some(v_flex().mt_3().gap_2().children(steps).into_any_element())
    }

    fn empty(&self, status: &Status) -> AnyElement {
        let text = self.text();
        let (icon, title, detail) = self.explain(status);
        v_flex()
            .size_full()
            .child(self.header(menu_icon(IconName::Activity), text.menu.live.into(), None))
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
                    .children(self.restart_steps(status))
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

/// Size of the window without the shadow that Aaru draws around it on Linux.
fn inner_size(window: &Window) -> Size<Pixels> {
    let around = window_paddings(window);
    window.viewport_size() - size(around.left + around.right, around.top + around.bottom)
}

impl Render for Stats {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
            .children(self.hit_window(&model, cx))
            .children(self.whats_new(cx));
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

fn status(status: &Status, text: &'static Text) -> (Hsla, &'static str) {
    match status {
        Status::Starting => (theme::muted(), text.status.starting),
        Status::Waiting => (theme::yellow(), text.status.waiting),
        Status::Opened => (theme::yellow(), text.status.opened),
        Status::Connecting => (theme::yellow(), text.status.connecting),
        Status::Playing => (theme::green(), text.status.playing),
        Status::LoginMissed | Status::KeyLost => (theme::red(), text.status.restart_game),
        Status::Incomplete => (theme::red(), text.status.login_again),
        Status::Replay => (theme::muted(), text.status.replay),
        Status::Failed(_) => (theme::red(), text.status.failed),
    }
}

/// Groups what is identical, largest groups first.
fn most_numerous<T: PartialEq>(items: impl Iterator<Item = (T, usize)>) -> Vec<(T, usize)> {
    let mut counts: Vec<(T, usize)> = Vec::new();
    for (item, n) in items {
        match counts.iter_mut().find(|(known, _)| *known == item) {
            Some((_, count)) => *count += n,
            None => counts.push((item, n)),
        }
    }
    counts.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    counts
}

/// The enemies hit, in the order of the fight's title. Crossed swords when
/// there is no picture of them, for example right after a game update.
fn enemy_icons(enemies: &[(u64, usize)]) -> AnyElement {
    let icons = enemies.iter();
    let icons = icons.filter_map(|(id, n)| Some((gear::monster_icon(*id)?, *n)));
    let icons = icons.filter(|(icon, _)| has_image(&format!("monsters/{icon}")));
    let icons = most_numerous(icons);
    if icons.is_empty() {
        return menu_icon(IconName::Swords).into_any_element();
    }
    // The last place tells how many are left out.
    let shown = match icons.len() {
        0..=ENEMY_ICONS => icons.len(),
        _ => ENEMY_ICONS - 1,
    };
    let left_out = icons.len() - shown;
    let badge = || {
        h_flex()
            .size(px(20.))
            .flex_shrink_0()
            .justify_center()
            .rounded_full()
            .overflow_hidden()
            .bg(theme::raised())
    };
    h_flex()
        .flex_shrink_0()
        .gap(px(2.))
        .children(
            icons.iter().take(shown).map(|(icon, _)| {
                badge().child(picture("monsters", icon).size(px(20.)).rounded_full())
            }),
        )
        .when(left_out > 0, |this| {
            this.child(
                badge()
                    .text_size(px(10.))
                    .text_color(theme::muted())
                    .child(format!("+{left_out}")),
            )
        })
        .into_any_element()
}

fn portrait(avatar: u64, size: f32) -> impl IntoElement {
    round(picture("avatars", avatar), size)
}

fn round(face: Arriving, size: f32) -> impl IntoElement {
    div()
        .size(px(size))
        .flex_shrink_0()
        .rounded_full()
        .overflow_hidden()
        .bg(theme::selected())
        .child(face.size(px(size)).rounded_full())
}

/// Profile picture chosen in game.
fn avatar_picture(id: u64, size: f32) -> impl IntoElement {
    div()
        .size(px(size))
        .flex_shrink_0()
        .rounded_full()
        .overflow_hidden()
        .bg(theme::raised())
        .child(picture("pictures", id).size(px(size)).rounded_full())
}

/// An element's icon, or a grey dot for physical damage.
fn element_icon(element: Affinity, size: f32) -> AnyElement {
    match element.key() {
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

/// A remark beside a label.
fn faint(label: &'static str) -> Div {
    // Any fainter cannot be read by everyone: 4.5 to 1 at least.
    small(label).opacity(0.88)
}

/// First row of a side list, which removes its filter.
fn all_row(label: &'static str, count: String, active: bool) -> Press {
    press("all-rows", label)
        .min_h(px(36.))
        .flex_shrink_0()
        .px_2()
        .gap(px(10.))
        .rounded(px(6.))
        .hover(|style| style.bg(theme::hover()))
        .when(active, |this| this.bg(theme::selected()))
        .child(div().flex_1().font_weight(FontWeight::MEDIUM).child(label))
        .child(small_text(count))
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

/// One choice in a row, to complete with `on_click`.
fn chip(label: impl Into<SharedString>, active: bool) -> Press {
    let label = label.into();
    press(label.clone(), label.clone())
        .selected(active)
        .flex_shrink_0()
        .h(px(CONTROL))
        .px(px(9.))
        .rounded(px(CORNER))
        .text_color(if active {
            theme::text()
        } else {
            theme::muted()
        })
        .when(active, |this| this.bg(theme::selected()))
        .hover(|style| style.bg(theme::hover()))
        .child(label)
}

fn menu_icon(icon: IconName) -> Icon {
    Icon::new(icon).size(px(14.)).text_color(theme::muted())
}

/// A row of the menu or of the settings, to complete with `on_click`.
fn menu_row(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    lead: impl IntoElement,
    active: bool,
) -> Press {
    menu_line(id, name, lead, active)
        .when(active, |this| this.bg(theme::selected()))
        .hover(|style| style.bg(theme::hover()))
}

/// The same without a background.
fn menu_line(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    lead: impl IntoElement,
    active: bool,
) -> Press {
    press(id, name)
        .selected(active)
        .h(px(MENU_ROW))
        .px_2()
        .gap_2()
        .rounded(px(6.))
        .text_color(if active {
            theme::text()
        } else {
            theme::secondary()
        })
        .child(lead)
}

/// Above a group of pages, in line with their icons.
fn menu_heading(label: &'static str) -> Div {
    h_flex()
        .h(px(MENU_PITCH))
        .flex_shrink_0()
        .items_end()
        .px_2()
        .pb_1()
        .child(
            small(label)
                .line_height(px(HEADING_LINE))
                .font_weight(FontWeight::MEDIUM),
        )
}

/// Where a row of the menu goes, whatever it is.
fn menu_slot() -> Div {
    div().w_full().flex_shrink_0().h(px(MENU_PITCH)).px_2()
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

/// Height of a line in the lists of a page.
const ROW: f32 = 32.;

fn row() -> Div {
    as_row(h_flex())
}

fn as_row<T: Styled>(row: T) -> T {
    row.h(px(ROW)).flex_shrink_0().px_5().gap_3()
}

/// Column of figures, right-aligned.
fn cell(width: f32) -> Div {
    h_flex().w(px(width)).flex_shrink_0().justify_end()
}

fn dot(color: Hsla) -> impl IntoElement {
    div().size(px(7.)).flex_shrink_0().rounded_full().bg(color)
}

/// For what is not sure.
fn hollow_dot(color: Hsla) -> impl IntoElement {
    let ring = div().size(px(7.)).flex_shrink_0().rounded_full();
    ring.border_1().border_color(color)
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

fn day_of(at: i64) -> Option<NaiveDate> {
    let at = DateTime::from_timestamp_millis(at)?;
    Some(at.with_timezone(&Local).date_naive())
}

fn clock(at: i64, format: &str) -> String {
    DateTime::from_timestamp_millis(at)
        .map(|at| at.with_timezone(&Local).format(format).to_string())
        .unwrap_or_default()
}
