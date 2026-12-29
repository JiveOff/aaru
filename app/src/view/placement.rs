//! A small screen in the settings, where the overlay's elements are dragged into
//! place.

use crate::overlay::layout::{Dragged, Element as Part, Layout};
use crate::overlay::{FULL_SIZE, Preview};

use super::settings::{MENU_WIDTH, PADDING};
use super::*;

/// Of the small screen, at most.
pub(super) const WIDTH: f32 = 1040.;
/// The least that still shows something.
const SMALLEST: f32 = 480.;
/// Height of what surrounds the small screen in the window.
const AROUND: f32 = 300.;
/// How far a line catches, on the small screen.
const REACH: f32 = 8.;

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
/// Left, top, width, height and corner radius.
const GAME: [[f32; 5]; 21] = [
    // Map, and icons at the top right.
    [61., 20., 216., 216., 108.],
    [1660., 26., 46., 46., 23.],
    [1742., 26., 46., 46., 23.],
    [1824., 26., 46., 46., 23.],
    // Life of a boss.
    [760., 84., 400., 9., 4.],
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

/// A small screen with the game on it.
pub(super) fn game_screen(width: Pixels) -> Div {
    let scale = width / px(FULL_SIZE.0);
    let game = GAME.map(|[left, top, width, height, radius]| {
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
        .w(width)
        .h(px(FULL_SIZE.1 * scale))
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
    pub(super) fn placement(&self, model: &Model, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let layout = self.settings.overlay_layout;
        let preview = Preview::new(model, &self.settings, &self.names);
        let screen = SmallScreen {
            stats: cx.weak_entity(),
            layout: preview.arranged(layout),
            preview,
            moving: self.moving.as_ref().map(|m| (m.part, m.lines)),
        };
        let reset = Button::new("placement-reset")
            .framed()
            .icon(Icon::new(IconName::Undo2))
            .label(text.overlay.placement_reset)
            .on_click(cx.listener(|this, _, _, cx| {
                this.settings.overlay_layout = Layout::default();
                this.save();
                cx.notify();
            }));
        let moved = layout != Layout::default();
        // Always there, so that nothing jumps while dragging.
        let reset = div().when(!moved, |this| this.invisible()).child(reset);
        let title = settings::setting(
            text.overlay.placement,
            Some(text.overlay.placement_detail),
            reset,
        );
        v_flex()
            .gap_3()
            .child(div().max_w(px(settings::CONTENT_WIDTH)).child(title))
            .child(screen)
    }

    fn move_element(&mut self, to: Point<Pixels>, drag: Drag, free: bool, cx: &mut Context<Self>) {
        let Some(moving) = &mut self.moving else {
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
        if self.moving.take().is_some() {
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
    preview: Preview,
    layout: Layout,
    moving: Option<(Part, [Option<f32>; 2])>,
}

impl SmallScreen {
    /// What the player takes hold of, over the drawing of an element.
    fn handle(&self, part: Part, scale: f32) -> Option<impl IntoElement + use<>> {
        let size = self.preview.size(part)?;
        let place = self.layout.place(part);
        let [left, top] = place.position(size, FULL_SIZE.into());
        let held = self.moving.is_some_and(|(p, _)| p == part);
        let color = theme::accent();
        let stats = self.stats.clone();
        let handle = div()
            .id(match part {
                Part::Damage => "place-damage",
                Part::Action => "place-action",
                Part::Log => "place-log",
                Part::Radar => "place-radar",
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
            .border_color(color.opacity(if held { 1. } else { 0.5 }))
            .when(held, |this| this.bg(color.opacity(0.12)))
            .hover(|style| style.border_color(color).bg(color.opacity(0.12)))
            .cursor_grab()
            .on_drag(part, move |part, held, _, cx| {
                let _ = stats.update(cx, |stats, cx| {
                    stats.moving = Some(Moving {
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
        let screen = FULL_SIZE.into();
        let others = Part::ALL.into_iter().filter(|other| *other != part);
        let others = others.filter_map(|other| {
            let size = self.preview.size(other)?;
            Some((self.layout.place(other).position(size, screen), size))
        });
        Some(Dragged {
            size: self.preview.size(part)?,
            usual: Layout::default().place(part),
            others: others.collect(),
            screen,
        })
    }
}

impl RenderOnce for SmallScreen {
    fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
        let viewport = inner_size(window);
        let ratio = FULL_SIZE.0 / FULL_SIZE.1;
        let wide = viewport.width - px(SIDEBAR_WIDTH + MENU_WIDTH + PADDING * 2.);
        let high = (viewport.height - px(AROUND)) * ratio;
        let width = wide.min(high).min(px(WIDTH)).max(px(SMALLEST));
        let scale = width / px(FULL_SIZE.0);

        let [vertical, horizontal] = self.moving.map_or([None; 2], |(_, lines)| lines);
        // Lines on the very edge stay visible.
        let line = |at: f32, length: f32| px((at * scale).clamp(0., length * scale - 1.));
        let vertical = vertical.map(|x| {
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(line(x, FULL_SIZE.0))
                .w(px(1.))
                .bg(theme::accent())
        });
        let horizontal = horizontal.map(|y| {
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(line(y, FULL_SIZE.1))
                .h(px(1.))
                .bg(theme::accent())
        });
        let handles = Part::ALL.map(|part| self.handle(part, scale));
        let (moved, dropped, dropped_out) =
            (self.stats.clone(), self.stats.clone(), self.stats.clone());
        let drawing = self.preview.draw(self.layout, scale);
        game_screen(width)
            .id("placement")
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
