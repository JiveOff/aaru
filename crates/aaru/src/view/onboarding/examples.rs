//! The picture under each question.

use super::{BUFFS, Step, dim_sand, pale_sand, sand};
use crate::assets::{GAME, TRAY, TRAY_FIGHT};
use crate::overlay::layout::{Element as Part, Layout, Scene};
use crate::overlay::nearby::Shape;
use crate::overlay::{DEMO, FULL_SIZE, Preview};
use crate::startup;
use crate::view::motion::smooth;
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

/// Rounding of these examples.
const CORNER: f32 = 8.;

/// Between two pictures to tick.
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

/// Areas of Natlan and characters of the made-up activity, in turn.
const PLAYED: [(u64, u64); 3] = [(44, 10000106), (45, 10000103), (43, 10000107)];

const PLAYED_FOR: i64 = 3;

/// Whether the player already chose it in the settings.
pub(super) fn chosen(offer: &str, settings: &Settings) -> bool {
    match offer {
        "discord" => settings.discord,
        "overlay" => settings.overlay,
        "chests" => settings.overlay_chests.on,
        // Until then, these follow the DPS.
        BUFFS => settings.overlay_buffs.is_some(),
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
    /// What friends would see, on a made-up profile.
    pub(super) fn discord_example(&self, time: f32, width: f32) -> Div {
        let text = self.text();
        let time = time as i64;
        let (area, avatar) = PLAYED[(time / PLAYED_FOR) as usize % PLAYED.len()];
        let zone = self.zones.zone(area);
        let region = zone
            .and_then(|zone| self.zones.image(&zone.region))
            .and_then(|link| link.rsplit('/').next()?.strip_suffix(".png"))
            .unwrap_or_default();
        let line = |value: &str| {
            div()
                .truncate()
                .line_height(px(18.))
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
            Some(picture("regions", region).size(px(68.))),
            Some(picture("avatars", avatar).size(px(24.))),
            [
                zone.map(|zone| line(&zone.region)),
                zone.map(|zone| line(&zone.name)),
            ],
            Some(754 + time),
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
        let time = if self.animated { time } else { 0. };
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
            let preview = Preview::fighting(text, &self.names, time).only(part);
            let picture = piece(size, around, &preview, part, None);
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
    pub(super) fn wishes_example(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let text = self.text();
        let chosen = self.over_wishes();
        let preview = Preview::wishing(text, chosen);
        let size = [width, width * WISHES_SHAPE];
        let banner = picture("splash", DEMO[0].0)
            .absolute()
            .size_full()
            .object_fit(ObjectFit::Cover);
        let picture = piece(
            size,
            WISHES_AROUND,
            &preview,
            Part::Pity,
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
    pub(super) fn chests_example(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let side = (width - CARDS_GAP) / 2.;
        let cards = [Shape::Radar, Shape::Circle].map(|shape| {
            let preview = Preview::exploring(&self.settings, shape);
            let (middle, around) = match preview.size(Part::Radar) {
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
        let red = if self.animated { fight(time) } else { 0. };
        let tip = if red > 0.5 {
            text.tray.fighting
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
        let other = || div().size(px(22.)).rounded(px(6.)).bg(rgba(0xffffff1f));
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
                    .child(icon),
            )
            .child(other())
            .child(other())
            .child(
                div()
                    .w(px(CLOCK))
                    .text_right()
                    .text_size(px(15.))
                    .text_color(theme::secondary())
                    .child("20:04"),
            );
        // Its middle is the icon's.
        let bubble = h_flex()
            .absolute()
            .bottom(px(BAR + 12.))
            .right(px(TIP_RIGHT))
            .w(px(TIP))
            .justify_center()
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
        div()
            .relative()
            .w(px(width))
            .h(px(width * 0.56))
            .rounded(px(8.))
            .overflow_hidden()
            .bg(theme::scenery())
            .child(bar)
            .child(bubble)
    }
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

/// A piece of the screen around this element of the overlay, `around` wide. `behind`: over the
/// whole piece, or a rough copy of the game.
fn piece(
    size: [f32; 2],
    around: f32,
    preview: &Preview,
    part: Part,
    behind: Option<AnyElement>,
) -> Div {
    let scale = size[0] / around;
    let layout = Layout::default();
    let element = preview.size(part).unwrap_or_default();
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
fn made_up(picture: Div, note: &'static str) -> Div {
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

/// How red the crystal of the example is: a fight of 3 s, every 7 s.
fn fight(time: f32) -> f32 {
    let time = time.rem_euclid(7.);
    smooth(time, (3., 0.3)) - smooth(time, (6., 0.3))
}
