//! The picture under each question.

use super::{BUFFS, Step, dim_sand, pale_sand, sand};
use crate::assets::{GAME, TRAY, TRAY_FIGHT};
use crate::overlay::layout::{Element as Part, Layout, Scene};
use crate::overlay::nearby::Shape;
use crate::overlay::{DEMO, FULL_SIZE, Preview};
use crate::startup;
use crate::view::motion::{glide, smooth};
use crate::view::placement::game_screen;
use crate::view::settings::activity;
use crate::view::*;

/// Where the picture of the game is on a screen of `FULL_SIZE`: left, top, width and height.
/// It only has what the examples show.
const GAME_PLACE: [f32; 4] = [0., 140., 1360., 940.];

/// How much of the screen the DPS and the buffs show, their numbers have to be readable, then
/// the last actions.
const FIGHT_AROUND: f32 = 420.;

const LOG_AROUND: f32 = 768.;

/// Height of these pictures, for their width.
const FIGHT_SHAPE: f32 = 0.62;

const LOG_SHAPE: f32 = 0.142;

/// The same for the pity, over the wish screen.
const WISHES_AROUND: f32 = 640.;

const WISHES_SHAPE: f32 = 0.56;

const CORNER: f32 = 8.;

const CARDS_GAP: f32 = 16.;

/// How much of the screen each way to show the chests shows.
const RADAR_AROUND: f32 = 350.;

const CIRCLE_AROUND: f32 = 800.;

/// The corner of a desktop: its bar, the clock, and what the mouse shows over Aaru's icon.
const BAR: f32 = 64.;

const CLOCK: f32 = 44.;

const TIP: f32 = 260.;

/// The clock, two other icons and half of Aaru's are on the right of the bubble's middle.
const TIP_RIGHT: f32 = 22. + CLOCK + 3. * 16. + 2. * 22. + 25. - TIP / 2.;

/// Areas and characters of the made-up activity, in turn.
const PLAYED: [(u64, u64); 3] = [(44, 10000106), (35, 10000103), (5, 10000107)];

/// Once the page itself has nearly arrived.
const BEGINS: f32 = 0.5;

const PLAYED_FOR: f32 = 4.;

/// In each place, the character on the field changes after this long.
const SWAPS: f32 = 2.;

/// The computer starts: its icons, Aaru's, the game, a fight, then the game closes.
const ICONS: [f32; 3] = [0.5, 0.65, 0.8];

const AARU: f32 = 1.3;

const TELLS: f32 = 1.7;

const GAME_OPENS: f32 = 4.2;

const FIGHTS: [f32; 2] = [5.8, 8.8];

const GAME_CLOSES: f32 = 9.6;

const STARTING: f32 = 12.;

/// Everything about the example that does not move.
const WAITING: f32 = 3.5;

pub(super) fn chosen(offer: &str, settings: &Settings) -> bool {
    match offer {
        "discord" => settings.discord,
        "overlay" => settings.overlay,
        "chests" => settings.overlay_chests.on,
        // Until then, these follow the DPS.
        BUFFS => settings.overlay_buffs.is_some(),
        // Left off, or used before they were on for everyone.
        "tools" => !settings.tools.by_default,
        "pity" => settings.overlay_pity.is_some(),
        // Without an answer from the system, nothing to offer. In a thread: Windows wants
        // its own way to be asked, other than the window's.
        "startup" => {
            let on = std::thread::spawn(startup::is_on).join();
            on.is_ok_and(|on| on.unwrap_or(true))
        }
        _ => true,
    }
}

impl Stats {
    /// Since an example began. `None`: without animations, it stays still.
    fn played(&self, time: f32) -> Option<f32> {
        self.animated.then(|| (time - BEGINS).max(0.))
    }

    /// What friends would see, on a made-up profile.
    pub(super) fn discord_example(&self, time: f32, width: f32) -> Div {
        let text = self.text();
        let time = self.played(time).unwrap_or_default();
        let (place, arrived) = changing(time, PLAYED_FOR);
        let (area, _) = PLAYED[place % PLAYED.len()];
        let (swap, swapped) = changing(time + PLAYED_FOR - SWAPS, PLAYED_FOR);
        let (_, avatar) = PLAYED[swap % PLAYED.len()];
        let zone = self.zones.zone(area);
        let region = zone
            .and_then(|zone| self.zones.image(&zone.region))
            .and_then(|link| link.rsplit('/').next()?.strip_suffix(".png"))
            .unwrap_or_default();
        let line = |value: &str| {
            div()
                .truncate()
                .line_height(px(18.))
                .opacity(arrived)
                .child(value.to_owned())
        };
        let face = div()
            .relative()
            .size(px(48.))
            .child(
                div()
                    .size_full()
                    .rounded_full()
                    .overflow_hidden()
                    .bg(theme::raised())
                    .child(picture("avatars", DEMO[0].0).size_full().rounded_full()),
            )
            .child(
                div()
                    .absolute()
                    .right(px(-2.))
                    .bottom(px(-2.))
                    .size(px(16.))
                    .rounded_full()
                    .border_3()
                    .border_color(theme::sidebar())
                    .bg(theme::green()),
            );
        let playing = h_flex()
            .gap_1()
            .text_size(px(12.))
            .text_color(theme::muted())
            .child(text.onboarding.discord_playing)
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::secondary())
                    .child("Aaru"),
            );
        let profile = h_flex().gap_3().child(face).child(
            v_flex()
                .child(
                    div()
                        .text_size(px(16.))
                        .line_height(px(22.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(text.onboarding.traveler),
                )
                .child(playing),
        );
        let card = activity(
            Some(picture("regions", region).size(px(68.)).opacity(arrived)),
            Some(picture("avatars", avatar).size(px(24.)).opacity(swapped)),
            [
                zone.map(|zone| line(&zone.region)),
                zone.map(|zone| line(&zone.name)),
            ],
            Some(754 + time as i64),
        );
        h_flex().w(px(width)).justify_center().child(
            v_flex()
                .w(px(width.min(440.)))
                .gap(px(18.))
                .child(profile)
                .child(
                    card.p_4()
                        .rounded(px(10.))
                        .border_1()
                        .border_color(theme::border())
                        .bg(theme::raised()),
                ),
        )
    }

    pub(super) fn over_fights(&self) -> [bool; 3] {
        let onboarding = self.onboarding.as_ref();
        onboarding.map_or([true; 3], |o| o.over_fights)
    }

    pub(super) fn over_wishes(&self) -> [bool; 2] {
        let onboarding = self.onboarding.as_ref();
        onboarding.map_or([true; 2], |o| o.over_wishes)
    }

    /// The real last actions, DPS and buffs over a rough copy of the game, placed as they are
    /// there. Each one can be ticked.
    pub(super) fn overlay_example(&self, time: f32, width: f32, cx: &mut Context<Self>) -> Div {
        let time = self.played(time);
        let text = self.text();
        let chosen = self.over_fights();
        let adds = self
            .onboarding
            .as_ref()
            .is_some_and(|o| o.adds(Step::Combat));
        let half = (width - CARDS_GAP) / 2.;
        let parts = [
            (
                0,
                Part::Log,
                text.onboarding.actions,
                [width, width * LOG_SHAPE],
                LOG_AROUND,
            ),
            (
                1,
                Part::Damage,
                text.onboarding.damage,
                [half, half * FIGHT_SHAPE],
                FIGHT_AROUND,
            ),
            (
                2,
                Part::Buffs,
                text.onboarding.buffs,
                [half, half * FIGHT_SHAPE],
                FIGHT_AROUND,
            ),
        ];
        let [log, damage, buffs] = parts.map(|(at, part, name, size, around)| {
            let played = Preview::fighting(text, &self.names, None);
            let element = played.size(part).unwrap_or_default();
            let preview = Preview::fighting(text, &self.names, time).only(part);
            let picture = piece(size, around, &preview, (part, element), None);
            let new = (adds && part == Part::Buffs).then_some(text.onboarding.new_here);
            card(name, chosen[at], new, picture).on_click(cx.listener(move |this, _, _, cx| {
                if let Some(onboarding) = &mut this.onboarding {
                    onboarding.over_fights = ticking(onboarding.over_fights, at);
                }
                cx.notify();
            }))
        });
        let below = h_flex()
            .items_start()
            .gap(px(CARDS_GAP))
            .child(damage)
            .child(buffs);
        let cards = v_flex()
            .w(px(width))
            .gap(px(CARDS_GAP))
            .child(log)
            .child(below);
        made_up(cards, text.onboarding.overlay_example)
    }

    /// The real pity, in the corner of a wish screen: its lines can be ticked.
    pub(super) fn wishes_example(&self, time: f32, width: f32, cx: &mut Context<Self>) -> Div {
        let text = self.text();
        let chosen = self.over_wishes();
        let time = self.played(time);
        let preview = Preview::wishing(text, chosen, time);
        let element = preview.size(Part::Pity).unwrap_or_default();
        let size = [width, width * WISHES_SHAPE];
        let banner = picture("splash", DEMO[0].0)
            .absolute()
            .size_full()
            .object_fit(ObjectFit::Cover);
        let gold = |light: f32| theme::yellow().opacity(light * time.map_or(0., Preview::golden));
        let gold = linear_gradient(
            0.,
            linear_color_stop(gold(0.75), 0.),
            linear_color_stop(gold(0.15), 1.),
        );
        let banner = div()
            .absolute()
            .size_full()
            .child(banner)
            .child(div().absolute().size_full().bg(gold));
        let picture = piece(
            size,
            WISHES_AROUND,
            &preview,
            (Part::Pity, element),
            Some(banner.into_any_element()),
        );
        let lines = [(0, text.onboarding.pity), (1, text.wishes.radiance)];
        let ticks = lines.map(|(at, name)| {
            tick(name, chosen[at], None).on_click(cx.listener(move |this, _, _, cx| {
                if let Some(onboarding) = &mut this.onboarding {
                    onboarding.over_wishes = ticking(onboarding.over_wishes, at);
                }
                cx.notify();
            }))
        });
        let ticks = h_flex().justify_center().gap(px(40.)).children(ticks);
        let example = v_flex().gap(px(10.)).child(picture).child(ticks);
        made_up(example, text.onboarding.pity_example)
    }

    /// The real radar and the real circle, side by side over the game. Each one can be ticked.
    pub(super) fn chests_example(&self, time: f32, width: f32, cx: &mut Context<Self>) -> Div {
        let side = (width - CARDS_GAP) / 2.;
        let cards = [Shape::Radar, Shape::Circle].map(|shape| {
            let before = Preview::exploring(&self.settings, shape, None);
            let time = self.played(time);
            let preview = Preview::exploring(&self.settings, shape, time);
            let (middle, around) = match before.size(Part::Radar) {
                Some(size) => {
                    let [left, top] = Layout::default().radar.position(size, FULL_SIZE.into());
                    ([left + size[0] / 2., top + size[1] / 2.], RADAR_AROUND)
                }
                None => ([FULL_SIZE.0 / 2., FULL_SIZE.1 / 2.], CIRCLE_AROUND),
            };
            let name = self.text().overlay.shape(shape);
            let chosen = self.settings.overlay_chests.shape;
            let ticked = chosen == shape || chosen == Shape::Both;
            let picture = in_game([side; 2], middle, side / around, &preview);
            card(name, ticked, None, picture).on_click(cx.listener(move |this, _, _, cx| {
                let chosen = &mut this.settings.overlay_chests.shape;
                *chosen = chosen.ticking(shape);
                cx.notify();
            }))
        });
        let cards = h_flex()
            .w(px(width))
            .items_start()
            .gap(px(CARDS_GAP))
            .children(cards);
        made_up(cards, self.text().onboarding.chests_example)
    }

    /// The corner of a desktop, with Aaru waiting there. Its crystal turns red from time to
    /// time, as in a fight.
    pub(super) fn startup_example(&self, time: f32, width: f32) -> Div {
        let text = self.text();
        let time = self.played(time).map_or(WAITING, |time| time % STARTING);
        // Off then on again, as the computer.
        let on = smooth(time, (0., 0.5)) - smooth(time, (STARTING - 0.5, 0.5));
        let red = smooth(time, (FIGHTS[0], 0.3)) - smooth(time, (FIGHTS[1], 0.3));
        let game = glide((time - GAME_OPENS) / 0.5) - smooth(time, (GAME_CLOSES, 0.25));
        let tip = if red > 0.5 {
            text.tray.fighting
        } else if game > 0.5 {
            text.status.playing
        } else {
            text.status.waiting
        };
        let logo = |path: &'static str| img(path).absolute().size_full();
        let icon = div()
            .relative()
            .size(px(34.))
            .child(logo(TRAY))
            .when(red > 0., |this| this.child(logo(TRAY_FIGHT).opacity(red)));
        // Other programs, that nobody has to recognise.
        let other = |came: f32| {
            div()
                .size(px(22.))
                .rounded(px(6.))
                .bg(rgba(0xffffff1f))
                .opacity(smooth(time, (came, 0.3)))
        };
        let [first, second, clock] = ICONS;
        let bar = h_flex()
            .absolute()
            .bottom_0()
            .w_full()
            .h(px(BAR))
            .px(px(22.))
            .gap(px(16.))
            .justify_end()
            .bg(rgba(0x0c0c0cd9))
            .child(
                h_flex()
                    .justify_center()
                    .size(px(50.))
                    .rounded(px(8.))
                    .bg(rgba(0xffffff14))
                    .opacity(smooth(time, (AARU, 0.35)))
                    .child(icon),
            )
            .child(other(second))
            .child(other(first))
            .child(
                div()
                    .w(px(CLOCK))
                    .text_right()
                    .text_size(px(15.))
                    .text_color(theme::secondary())
                    .opacity(smooth(time, (clock, 0.3)))
                    .child("20:04"),
            );
        // Its middle is the icon's.
        let bubble = h_flex()
            .absolute()
            .bottom(px(BAR + 12.))
            .right(px(TIP_RIGHT))
            .w(px(TIP))
            .justify_center()
            .opacity(smooth(time, (TELLS, 0.35)))
            .child(
                h_flex()
                    .gap(px(8.))
                    .px(px(14.))
                    .py(px(8.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(theme::border())
                    .bg(theme::raised())
                    .text_size(px(13.))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child("Aaru"))
                    .child(div().text_color(theme::muted()).child(tip)),
            );
        let height = width * 0.56;
        div()
            .relative()
            .w(px(width))
            .h(px(height))
            .rounded(px(8.))
            .overflow_hidden()
            .bg(theme::scenery())
            .child(
                div()
                    .absolute()
                    .size_full()
                    .opacity(on)
                    .when(game > 0., |this| {
                        this.child(game_window([width, height], game))
                    })
                    .child(bar)
                    .child(bubble),
            )
    }
}

/// The game in its window, on a desktop of this size. `open`: from 0 to 1.
fn game_window([width, height]: [f32; 2], open: f32) -> Div {
    let wide = width * 0.5 * (0.94 + 0.06 * open);
    let high = wide * 0.6;
    v_flex()
        .absolute()
        .left(px(width * 0.34 - wide / 2.))
        .top(px((height - BAR - high) / 2. - 14.))
        .w(px(wide))
        .h(px(high))
        .rounded(px(6.))
        .overflow_hidden()
        .border_1()
        .border_color(rgba(0xffffff24))
        .opacity(open.max(0.))
        .child(
            div()
                .h(px(20.))
                .px(px(9.))
                .bg(theme::raised())
                .text_size(px(11.))
                .line_height(px(20.))
                .text_color(theme::muted())
                .child("Genshin Impact"),
        )
        .child(
            div().relative().flex_1().overflow_hidden().child(
                // Without its corner, where the quest was painted out.
                img(GAME)
                    .absolute()
                    .left(px(wide * -0.18))
                    .top(px(wide * -0.14))
                    .w(px(wide * 1.18))
                    .h(px(wide * 1.18 * GAME_PLACE[3] / GAME_PLACE[2])),
            ),
        )
}

/// Over a question: whether an update brought it, and when the overlay shows it.
pub(super) fn above(text: &Text, update: bool, scene: Option<&'static str>) -> Option<Div> {
    let dim = |words: &'static str| div().text_color(dim_sand()).child(words);
    let words = match (update, scene) {
        (true, Some(scene)) => vec![dim(text.onboarding.new), dim("·"), div().child(scene)],
        (true, None) => vec![div().child(text.onboarding.new)],
        (false, Some(scene)) => vec![div().child(scene)],
        (false, None) => return None,
    };
    let above = h_flex()
        .gap(px(6.))
        .mb(px(10.))
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme::accent())
        .children(words);
    Some(above)
}

/// Something to tick, by its name. `new`: said beside it.
fn tick(name: &'static str, ticked: bool, new: Option<&'static str>) -> Press {
    let mark = h_flex()
        .justify_center()
        .size(px(18.))
        .rounded(px(5.))
        .border_1()
        .border_color(if ticked { sand() } else { dim_sand() })
        .when(ticked, |this| {
            let mark = Icon::new(IconName::Check).size(px(13.));
            this.bg(sand()).text_color(rgb(0x1d1a12)).child(mark)
        });
    let new = new.map(|new| {
        div()
            .px(px(6.))
            .rounded(px(5.))
            .border_1()
            .border_color(theme::accent().opacity(0.4))
            .text_size(px(11.))
            .text_color(theme::accent())
            .child(new)
    });
    press(name, name)
        .role(Role::CheckBox)
        .aria_toggled(ticked.into())
        .text_color(pale_sand())
        .hover(|style| style.text_color(sand()))
        .child(h_flex().gap(px(8.)).child(mark).child(name).children(new))
}

/// The same with its picture, above.
fn card(name: &'static str, ticked: bool, new: Option<&'static str>, picture: Div) -> Press {
    tick(name, ticked, new)
        .flex_col_reverse()
        .gap(px(10.))
        .child(picture.when(!ticked, |this| this.opacity(0.45)))
}

/// Once one of them is ticked, or no longer is. There is always one.
pub(super) fn ticking<const N: usize>(mut chosen: [bool; N], one: usize) -> [bool; N] {
    chosen[one] = !chosen[one];
    if chosen == [false; N] {
        chosen[one] = true;
    }
    chosen
}

/// A piece of the screen around an element of the overlay of this size, `around` wide. `behind`: over the
/// whole piece, or a rough copy of the game.
fn piece(
    size: [f32; 2],
    around: f32,
    preview: &Preview,
    (part, element): (Part, [f32; 2]),
    behind: Option<AnyElement>,
) -> Div {
    let scale = size[0] / around;
    let layout = Layout::default();
    let place = layout.place(part).position(element, FULL_SIZE.into());
    // Nothing from outside the screen.
    let from = |axis: usize, screen: f32| {
        let shown = size[axis] / scale;
        let from = place[axis] + (element[axis] - shown) / 2.;
        px(-from.clamp(0., screen - shown) * scale)
    };
    let width = px(FULL_SIZE.0 * scale);
    let screen = if behind.is_some() {
        div().w(width).h(px(FULL_SIZE.1 * scale))
    } else {
        game_screen(Scene::Fight, FULL_SIZE.into(), scale)
    };
    let screen = screen
        .absolute()
        .left(from(0, FULL_SIZE.0))
        .top(from(1, FULL_SIZE.1))
        .child(preview.draw(layout, FULL_SIZE.into(), scale));
    div()
        .relative()
        .w(px(size[0]))
        .h(px(size[1]))
        .rounded(px(CORNER))
        .overflow_hidden()
        .bg(theme::scenery())
        .children(behind)
        .child(screen)
        .child(rounding())
}

/// `note`: says that what is on the picture is not real.
pub(super) fn made_up(picture: Div, note: &'static str) -> Div {
    let note = div().text_size(px(12.)).text_color(dim_sand()).child(note);
    v_flex()
        .items_center()
        .gap(px(12.))
        .child(picture)
        .child(note)
}

/// A piece of the game with the overlay on it. `middle`: what is there on a screen of
/// `FULL_SIZE`, drawn at `scale`.
fn in_game(size: [f32; 2], middle: [f32; 2], scale: f32, overlay: &Preview) -> Div {
    let [left, top] = [0, 1].map(|axis| size[axis] / 2. - middle[axis] * scale);
    let [x, y, width, height] = GAME_PLACE;
    let game = img(GAME)
        .absolute()
        .left(px(left + x * scale))
        .top(px(top + y * scale))
        .w(px(width * scale))
        .h(px(height * scale));
    let overlay = div()
        .absolute()
        .left(px(left))
        .top(px(top))
        .w(px(FULL_SIZE.0 * scale))
        .h(px(FULL_SIZE.1 * scale))
        .child(overlay.draw(Layout::default(), FULL_SIZE.into(), scale));
    div()
        .relative()
        .w(px(size[0]))
        .h(px(size[1]))
        .rounded(px(CORNER))
        .overflow_hidden()
        .bg(theme::scenery())
        .child(game)
        .child(overlay)
        .child(rounding())
}

/// What a picture holds is only cut straight: this frame, outside but for its corners, rounds
/// it.
fn rounding() -> Div {
    div()
        .absolute()
        .inset(px(-CORNER))
        .rounded(px(CORNER * 2.))
        .border(px(CORNER))
        .border_color(theme::sidebar())
}

/// Which one is there when they take turns, this long each, and how clear it is as it
/// gives way to the next.
fn changing(time: f32, each: f32) -> (usize, f32) {
    let (which, since) = ((time / each) as usize, time % each);
    let came = if which == 0 {
        1.
    } else {
        smooth(since, (0., 0.35))
    };
    (which, came - smooth(since, (each - 0.2, 0.2)))
}
