//! The settings of the overlay, by scene: a small screen where its elements are dragged into
//! place, and clicked to find their switch.

use crate::overlay::layout::{Dragged, Element as Part, Layout, Place, Scene};
use crate::overlay::{FULL_SIZE, Preview};
use crate::settings::Settings;

use gpui_kit::component::Disableable as _;

use super::motion::glide;
use super::settings::{MENU_WIDTH, PADDING, choices};
use super::*;

/// Of the small screen and of the rows around it, at most.
pub(super) const WIDTH: f32 = 800.;
/// The least that still shows something.
const SMALLEST: f32 = 320.;
/// Around the small screen, once enlarged.
const MARGIN: f32 = 24.;
/// Height of the bar over it.
const BAR: f32 = 48.;
/// How far a line catches, on the small screen.
const REACH: f32 = 8.;
/// The name of an element that is off stays readable.
const SMALLEST_NAME: f32 = 10.;
/// The setting found with a click lights up this long, and fades at the end.
const LIT: Duration = Duration::from_millis(2_400);
const LIT_FADES: f32 = 0.75;
/// Seconds to get there.
const TRAVEL: f32 = 0.45;
/// What must be seen above and below the setting.
const AROUND_ROW: [f32; 2] = [24., 88.];
/// Shapes of screen to choose from, for a picture as large as the game's interface at full size:
/// 3440 × 1440 is 21:9.
const FORMATS: [(&str, [f32; 2]); 4] = [
    ("16:9", [1920., 1080.]),
    ("16:10", [1920., 1200.]),
    ("21:9", [2580., 1080.]),
    ("32:9", [3840., 1080.]),
];

/// What the settings show of the overlay. Never saved.
#[derive(Default)]
pub(super) struct Placement {
    pub(super) scene: Scene,
    /// Among `FORMATS`. `None`: the game's.
    format: Option<usize>,
    /// Over the whole window.
    enlarged: bool,
    moving: Option<Moving>,
    lit: Option<Lit>,
    /// Of the page.
    pub(super) scroll: ScrollHandle,
    /// From an offset to another.
    travel: Option<(Pixels, Pixels, Instant)>,
}

impl Placement {
    /// True if it was enlarged.
    pub(super) fn shrink(&mut self) -> bool {
        std::mem::take(&mut self.enlarged)
    }
}

/// The element whose setting is lit up.
struct Lit {
    part: Part,
    /// The page has to go there first.
    sought: bool,
    since: Instant,
    _end: Task<()>,
}

/// A screen of this size, in the lengths of the game's interface.
fn at_full_size([width, height]: [f32; 2]) -> [f32; 2] {
    let scale = (width / FULL_SIZE.0).min(height / FULL_SIZE.1);
    [width / scale, height / scale]
}

/// Its usual name, or its size.
fn format_name([width, height]: [u32; 2]) -> String {
    let ratio = |[width, height]: [f32; 2]| width / height;
    let own = ratio([width as f32, height as f32]);
    // 2560 × 1080 and 3440 × 1440 are not quite the same.
    let usual = FORMATS
        .iter()
        .find(|(_, size)| (ratio(*size) / own - 1.).abs() < 0.03);
    usual.map_or_else(
        || format!("{width}\u{a0}×\u{a0}{height}"),
        |(name, _)| (*name).to_owned(),
    )
}

/// The element in the player's hand.
pub(super) struct Moving {
    part: Part,
    /// From its corner to the mouse.
    held: Point<Pixels>,
    /// Lines it caught: a vertical one, and a horizontal one.
    lines: [Option<f32>; 2],
}

/// Nothing follows the mouse: the element itself moves.
struct Hand;

impl Render for Hand {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

/// Roughly the game's own interface, to see what the overlay would hide.
/// Left, top, width, height and corner radius, on a screen of `FULL_SIZE`.
const GAME: [[f32; 5]; 20] = [
    // Map, and icons at the top right.
    [61., 20., 216., 216., 108.],
    [1660., 26., 46., 46., 23.],
    [1742., 26., 46., 46., 23.],
    [1824., 26., 46., 46., 23.],
    // Team.
    [1690., 324., 70., 10., 5.],
    [1690., 415., 70., 10., 5.],
    [1690., 513., 70., 10., 5.],
    [1690., 597., 70., 10., 5.],
    [1772., 296., 66., 66., 33.],
    [1772., 387., 66., 66., 33.],
    [1772., 485., 66., 66., 33.],
    [1772., 569., 66., 66., 33.],
    [1856., 316., 30., 26., 5.],
    [1856., 407., 30., 26., 5.],
    [1856., 505., 30., 26., 5.],
    [1856., 589., 30., 26., 5.],
    // Gadget, skill and burst.
    [1777., 785., 80., 80., 40.],
    [1661., 956., 72., 72., 36.],
    [1759., 913., 116., 116., 58.],
    // Life of the character.
    [808., 1006., 304., 10., 5.],
];
/// Life of a boss, and the timer.
const FIGHT: [[f32; 5]; 2] = [[760., 84., 400., 9., 4.], [880., 108., 160., 40., 8.]];
/// Banners, primogems, buttons on both sides of the bottom, then the picture.
const WISHES: [[f32; 5]; 5] = [
    [610., 28., 700., 70., 12.],
    [1470., 22., 422., 46., 23.],
    [90., 970., 470., 56., 28.],
    [1190., 962., 640., 68., 34.],
    [410., 170., 1100., 700., 16.],
];

/// A small screen with the game on it, as during this scene. `screen`: its size in the lengths
/// of the game's interface, drawn at `scale`.
pub(super) fn game_screen(scene: Scene, screen: [f32; 2], scale: f32) -> Div {
    let parts: Vec<[f32; 5]> = match scene {
        Scene::Exploration => GAME.to_vec(),
        Scene::Fight => GAME.into_iter().chain(FIGHT).collect(),
        Scene::Wishes => WISHES.to_vec(),
    };
    let game = parts.into_iter().map(|[left, top, width, height, radius]| {
        // On another shape of screen, each one most likely keeps to its edge.
        let size = [width, height];
        let place = Place::nearest([left, top], size, FULL_SIZE.into());
        let [left, top] = place.position(size, screen);
        div()
            .absolute()
            .left(px(left * scale))
            .top(px(top * scale))
            .w(px(width * scale))
            .h(px(height * scale))
            .rounded(px(radius * scale))
            .bg(rgba(0xffffff14))
    });
    div()
        .relative()
        .w(px(screen[0] * scale))
        .h(px(screen[1] * scale))
        .rounded(px(8.))
        .overflow_hidden()
        .bg(linear_gradient(
            180.,
            linear_color_stop(rgb(0x2b3a55), 0.),
            linear_color_stop(rgb(0x1a2130), 1.),
        ))
        .children(game)
}

impl Stats {
    /// The overlay was over the game, whose picture has this size.
    pub fn saw_game(&mut self, size: [u32; 2], cx: &mut Context<Self>) {
        // Not a window being opened, or made tiny.
        let usual = size[0] >= 640 && size[1] >= 360;
        if usual && self.settings.game_size != Some(size) {
            self.settings.game_size = Some(size);
            self.save();
            cx.notify();
        }
    }

    /// In the lengths of the game's interface.
    fn preview_screen(&self) -> [f32; 2] {
        match (self.placement.format, self.settings.game_size) {
            (Some(chosen), _) => FORMATS[chosen].1,
            (None, Some(size)) => at_full_size(size.map(|side| side as f32)),
            (None, None) => FORMATS[0].1,
        }
    }

    pub(super) fn scene_choice(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let names = self.text().overlay.scenes;
        let scenes = Scene::ALL.into_iter().zip(names).map(|(scene, name)| {
            chip(name, self.placement.scene == scene).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.placement.scene = scene;
                    this.placement.lit = None;
                    cx.notify();
                },
            ))
        });
        h_flex().child(choices("scenes", scenes.collect()))
    }

    fn format_choice(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let text = self.text().overlay;
        let game = self.settings.game_size;
        let game = game.map(|size| {
            (
                None,
                format!("{} ({})", text.format_game, format_name(size)),
            )
        });
        let others = FORMATS.iter().enumerate();
        let others = others.map(|(place, (name, _))| (Some(place), (*name).to_owned()));
        // Without the game's, the first one is on display.
        let chosen = self.placement.format.or(match game {
            Some(_) => None,
            None => Some(0),
        });
        let chips = game.into_iter().chain(others).map(|(format, name)| {
            chip(name, chosen == format).on_click(cx.listener(move |this, _, _, cx| {
                this.placement.format = format;
                cx.notify();
            }))
        });
        h_flex()
            .gap_3()
            .child(text.format)
            .child(choices("formats", chips.collect()))
    }

    fn reset_places(&self, cx: &mut Context<Self>) -> Button {
        let scene = self.placement.scene;
        let mut usual = self.settings.overlay_layout;
        usual.reset(scene);
        Button::new("placement-reset")
            .icon(Icon::new(IconName::Undo2))
            .label(self.text().overlay.placement_reset)
            .disabled(usual == self.settings.overlay_layout)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.settings.overlay_layout.reset(scene);
                this.save();
                cx.notify();
            }))
    }

    fn small_screen(&self, model: &Model, width: f32, cx: &mut Context<Self>) -> SmallScreen {
        let scene = self.placement.scene;
        let all = self.settings.with_all_elements();
        let of = |settings: &Settings| Preview::of_scene(scene, model, settings, &self.names);
        let shown = of(&self.settings);
        let screen = self.preview_screen();
        let moving = self.placement.moving.as_ref();
        SmallScreen {
            stats: cx.weak_entity(),
            text: self.text(),
            scene,
            layout: shown.arranged(self.settings.overlay_layout),
            shown,
            all: of(&all),
            screen,
            scale: width / screen[0],
            moving: moving.map(|m| (m.part, m.lines)),
            lit: self.placement.lit.as_ref().map(|lit| lit.part),
        }
    }

    /// The shape of the screen, and the small screen itself.
    pub(super) fn placement(
        &self,
        model: &Model,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let text = self.text().overlay;
        let enlarge = Button::new("placement-enlarge")
            .framed()
            .icon(Icon::new(IconName::Maximize))
            .label(text.enlarge)
            .on_click(cx.listener(|this, _, _, cx| {
                this.placement.enlarged = true;
                cx.notify();
            }));
        let buttons = h_flex()
            .gap_2()
            .child(enlarge)
            .child(self.reset_places(cx).framed());
        let room = inner_size(window).width / px(1.) - SIDEBAR_WIDTH - MENU_WIDTH - PADDING * 2.;
        let width = room.clamp(SMALLEST, WIDTH);
        let [wide, high] = self.preview_screen();
        // Only one at a time follows the mouse.
        let screen = if self.placement.enlarged {
            div().h(px(high * width / wide)).into_any_element()
        } else {
            self.small_screen(model, width, cx).into_any_element()
        };
        v_flex()
            .gap_3()
            .child(
                h_flex()
                    .flex_wrap()
                    .justify_between()
                    .gap_3()
                    .child(self.format_choice(cx))
                    .child(buttons),
            )
            .child(small(text.scene_details[self.placement.scene as usize]))
            .child(screen)
            .child(small(text.placement_detail))
    }

    /// The small screen over the whole window, but for the title bar.
    pub(super) fn enlarged_screen(
        &self,
        model: &Model,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        if !self.placement.enlarged || self.page != Page::Settings {
            return None;
        }
        let [wide, high] = self.preview_screen();
        let room = inner_size(window);
        let height = room.height - TITLE_BAR_HEIGHT - px(BAR + MARGIN * 2.);
        let width = (room.width / px(1.) - MARGIN * 2.).min(height / px(1.) * wide / high);
        let close = Button::new("placement-close")
            .quiet()
            .icon(Icon::new(IconName::Minimize))
            .label(self.text().overlay.shrink)
            .on_click(cx.listener(|this, _, _, cx| {
                this.placement.enlarged = false;
                cx.notify();
            }));
        let bar = h_flex()
            .h(px(BAR))
            .flex_shrink_0()
            .px(px(MARGIN))
            .gap_4()
            .border_b_1()
            .border_color(theme::border())
            .child(self.scene_choice(cx))
            .child(self.format_choice(cx))
            .child(div().flex_1())
            .child(self.reset_places(cx).quiet())
            .child(close);
        let screen = self.small_screen(model, width.max(SMALLEST), cx);
        let layer = v_flex()
            .absolute()
            .top(TITLE_BAR_HEIGHT)
            .bottom_0()
            .left_0()
            .right_0()
            .bg(theme::background())
            .occlude()
            .child(bar)
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .justify_center()
                    .items_center()
                    .child(screen),
            );
        // Drawn last, wherever it is in the window.
        Some(deferred(layer))
    }

    /// To the setting of an element, which lights up.
    fn go_to_setting(&mut self, part: Part, cx: &mut Context<Self>) {
        // They only have a setting along with the DPS.
        let part = match part {
            Part::Log | Part::Action if !self.shows_fights() => Part::Damage,
            part => part,
        };
        self.placement.enlarged = false;
        self.placement.lit = Some(Lit {
            part,
            sought: true,
            since: Instant::now(),
            _end: cx.spawn(async move |this, cx| {
                cx.background_executor().timer(LIT).await;
                let _ = this.update(cx, |this, cx| {
                    this.placement.lit = None;
                    cx.notify();
                });
            }),
        });
        cx.notify();
    }

    /// The setting of an element: it can be looked for with a click on the small screen.
    pub(super) fn lit_row(
        &self,
        part: Part,
        row: impl IntoElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let row = div().relative().child(row);
        let lit = self.placement.lit.as_ref().filter(|lit| lit.part == part);
        let Some(lit) = lit else {
            return row.into_any_element();
        };
        let light = div()
            .absolute()
            .top(px(-9.))
            .bottom(px(-9.))
            .left(px(-13.))
            .right(px(-13.))
            .rounded(px(9.))
            .border_1()
            .border_color(theme::accent().opacity(0.6))
            .bg(theme::text().opacity(0.05));
        let light = if self.animated {
            let id = SharedString::from(format!("lit-{:?}", lit.since));
            let fades = move |light: Div, done: f32| {
                light.opacity(1. - ((done - LIT_FADES) / (1. - LIT_FADES)).max(0.))
            };
            light
                .with_animation(id, Animation::new(LIT), fades)
                .into_any_element()
        } else {
            light.into_any_element()
        };
        let stats = cx.weak_entity();
        // Where the row is, is only known once laid out.
        let place = lit.sought.then(|| {
            let look = move |bounds, _: &mut Window, cx: &mut App| {
                cx.defer(move |cx| {
                    let _ = stats.update(cx, |stats, cx| stats.go_to_row(bounds, cx));
                });
            };
            canvas(look, |_, (), _, _| {}).absolute().size_full()
        });
        row.child(light).children(place).into_any_element()
    }

    /// Moves the page as little as it takes to see the row.
    fn go_to_row(&mut self, row: Bounds<Pixels>, cx: &mut Context<Self>) {
        let Some(lit) = &mut self.placement.lit else {
            return;
        };
        lit.sought = false;
        let scroll = &self.placement.scroll;
        let (page, now) = (scroll.bounds(), scroll.offset());
        let [above, below] = AROUND_ROW.map(px);
        let too_high = (page.top() + above - row.top()).max(px(0.));
        let too_low = (row.bottom() + below - page.bottom()).max(px(0.));
        let to = (now.y + too_high - too_low).clamp(-scroll.max_offset().y, px(0.));
        if self.animated {
            self.placement.travel = Some((now.y, to, Instant::now()));
        } else {
            scroll.set_offset(point(now.x, to));
        }
        cx.notify();
    }

    /// Call before drawing the page.
    pub(super) fn travel(&self, window: &Window) {
        let Some((from, to, since)) = self.placement.travel else {
            return;
        };
        let done = since.elapsed().as_secs_f32() / TRAVEL;
        // Then the page is the player's again.
        if done > 1.2 {
            return;
        }
        let scroll = &self.placement.scroll;
        let y = from + (to - from) * glide(done);
        scroll.set_offset(point(scroll.offset().x, y));
        window.request_animation_frame();
    }

    fn move_element(&mut self, to: Point<Pixels>, drag: Drag, free: bool, cx: &mut Context<Self>) {
        let Some(moving) = &mut self.placement.moving else {
            return;
        };
        let corner = to - moving.held;
        let position = [corner.x, corner.y].map(|l| l / px(drag.scale));
        let reach = if free { 0. } else { REACH / drag.scale };
        let (place, lines) = drag.element.catch(position, reach);
        // Exactly on a line by chance: nothing caught it.
        moving.lines = if free { [None; 2] } else { lines };
        *self.settings.overlay_layout.place_mut(moving.part) = place;
        cx.notify();
    }

    fn drop_element(&mut self, cx: &mut Context<Self>) {
        if self.placement.moving.take().is_some() {
            self.save();
            cx.notify();
        }
    }
}

struct Drag {
    element: Dragged,
    scale: f32,
}

#[derive(IntoElement)]
struct SmallScreen {
    stats: WeakEntity<Stats>,
    text: &'static Text,
    scene: Scene,
    /// What is on, and everything there could be.
    shown: Preview,
    all: Preview,
    layout: Layout,
    screen: [f32; 2],
    scale: f32,
    moving: Option<(Part, [Option<f32>; 2])>,
    lit: Option<Part>,
}

impl SmallScreen {
    /// Its size, and whether it is on.
    fn size(&self, part: Part) -> Option<([f32; 2], bool)> {
        if let Some(size) = self.shown.size(part) {
            return Some((size, true));
        }
        // Its usual place is that of the buffs, and few players have a rotation to follow.
        let size = self.all.size(part).filter(|_| part != Part::Action)?;
        Some((size, false))
    }

    /// What the player takes hold of, over the drawing of an element.
    fn handle(&self, part: Part) -> Option<impl IntoElement + use<>> {
        let scale = self.scale;
        let (size, on) = self.size(part)?;
        let [left, top] = self.layout.place(part).position(size, self.screen);
        let held = self.moving.is_some_and(|(p, _)| p == part) || self.lit == Some(part);
        let color = theme::accent();
        let stats = self.stats.clone();
        let clicked = self.stats.clone();
        let handle = div()
            .id(match part {
                Part::Damage => "place-damage",
                Part::Action => "place-action",
                Part::Log => "place-log",
                Part::Radar => "place-radar",
                Part::FightRadar => "place-fight-radar",
                Part::Buffs => "place-buffs",
                Part::Pity => "place-pity",
            })
            .absolute()
            .left(px(left * scale))
            .top(px(top * scale))
            .w(px(size[0] * scale))
            .h(px(size[1] * scale))
            .rounded(px(12. * scale))
            .border_1()
            .map(|this| {
                if on {
                    return this.border_color(color.opacity(if held { 1. } else { 0.5 }));
                }
                let color = if held { color } else { theme::muted() };
                this.flex()
                    .items_center()
                    .justify_center()
                    .overflow_hidden()
                    .border_dashed()
                    .border_color(color.opacity(0.7))
                    .text_color(theme::secondary())
                    .text_center()
                    .text_size(px((22. * scale).max(SMALLEST_NAME)))
                    .line_height(relative(1.25))
                    // On several lines if needed.
                    .child(div().w_full().child(self.text.overlay.off(part)))
            })
            .when(held, |this| this.bg(color.opacity(0.12)))
            .hover(|style| style.border_color(color).bg(color.opacity(0.12)))
            .cursor_grab()
            .on_click(move |_, _, cx| {
                let _ = clicked.update(cx, |stats, cx| stats.go_to_setting(part, cx));
            })
            .on_drag(part, move |part, held, _, cx| {
                let _ = stats.update(cx, |stats, cx| {
                    stats.placement.moving = Some(Moving {
                        part: *part,
                        held,
                        lines: [None; 2],
                    });
                    cx.notify();
                });
                cx.new(|_| Hand)
            });
        Some(handle)
    }

    fn dragged(&self, part: Part) -> Option<Dragged> {
        let others = self.scene.elements().iter();
        let others = others.filter(|other| **other != part);
        let others = others.filter_map(|other| {
            let (size, _) = self.size(*other)?;
            Some((self.layout.place(*other).position(size, self.screen), size))
        });
        Some(Dragged {
            size: self.size(part)?.0,
            usual: Layout::default().place(part),
            others: others.collect(),
            screen: self.screen,
        })
    }
}

impl RenderOnce for SmallScreen {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let (scale, [width, height]) = (self.scale, self.screen);
        let [vertical, horizontal] = self.moving.map_or([None; 2], |(_, lines)| lines);
        // Lines on the very edge stay visible.
        let line = |at: f32, length: f32| px((at * scale).clamp(0., length * scale - 1.));
        let vertical = vertical.map(|x| {
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(line(x, width))
                .w(px(1.))
                .bg(theme::accent())
        });
        let horizontal = horizontal.map(|y| {
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(line(y, height))
                .h(px(1.))
                .bg(theme::accent())
        });
        // What is on stays on top of what is off.
        let mut parts = self.scene.elements().to_vec();
        parts.sort_by_key(|part| self.shown.size(*part).is_some());
        let handles: Vec<_> = parts.into_iter().map(|part| self.handle(part)).collect();
        let (moved, dropped, dropped_out) =
            (self.stats.clone(), self.stats.clone(), self.stats.clone());
        let drawing = self.shown.draw(self.layout, self.screen, scale);
        game_screen(self.scene, self.screen, scale)
            .id("placement")
            .flex_shrink_0()
            .child(drawing)
            .children(vertical)
            .children(horizontal)
            .children(handles.into_iter().flatten())
            .on_drag_move(move |event: &DragMoveEvent<Part>, _, cx| {
                let Some(element) = self.dragged(*event.drag(cx)) else {
                    return;
                };
                let to = event.event.position - event.bounds.origin;
                let free = event.event.modifiers.shift;
                let _ = moved.update(cx, |stats, cx| {
                    stats.move_element(to, Drag { element, scale }, free, cx);
                });
            })
            .on_drop(move |_: &Part, _, cx| {
                let _ = dropped.update(cx, |stats, cx| stats.drop_element(cx));
            })
            .on_mouse_up_out(MouseButton::Left, move |_, _, cx| {
                let _ = dropped_out.update(cx, |stats, cx| stats.drop_element(cx));
            })
    }
}

#[cfg(test)]
mod tests {
    use super::{at_full_size, format_name};

    #[test]
    fn knows_the_shape_of_the_game() {
        assert_eq!(at_full_size([3440., 1440.]), [2580., 1080.]);
        assert_eq!(at_full_size([1280., 800.]), [1920., 1200.]);
        let names = [
            ([2560, 1440], "16:9"),
            ([2560, 1600], "16:10"),
            ([2560, 1080], "21:9"),
            ([3840, 1600], "21:9"),
            ([5120, 1440], "32:9"),
            ([1024, 768], "1024\u{a0}×\u{a0}768"),
        ];
        for (size, name) in names {
            assert_eq!(format_name(size), name);
        }
    }
}
