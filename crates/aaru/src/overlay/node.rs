//! What the overlay is made of. It is described once, with GPUI's own style methods,
//! then drawn by GPUI over the game, or written in HTML for OBS (`web`).

use std::fmt::{Display, Write as _};

use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::{
    AbsoluteLength, AlignContent, AlignItems, App, AssetSource as _, Bounds, Canvas,
    DefiniteLength, Display as Layout, Div, Fill, FlexDirection, Hsla, IntoElement, Length,
    Overflow, ParentElement as _, PathBuilder, Pixels, Position, Rgba, SharedString,
    StyleRefinement, Styled, WhiteSpace, Window, canvas, phi, point, px,
};

use super::cut::{Cuts, is_clear};
use super::land::Land;
use crate::assets::{Files, has_image};
use crate::pictures::picture;

/// A box, with the methods of GPUI's `Div` that the overlay needs.
#[derive(Default)]
pub struct Node {
    style: StyleRefinement,
    children: Vec<Child>,
}

pub enum Child {
    Node(Box<Node>),
    Text(SharedString),
    /// One of the game's images, such as "avatars/10000087", in a square.
    Picture {
        folder: &'static str,
        name: String,
        size: Pixels,
    },
    /// The same, not cut in a circle.
    Whole {
        folder: &'static str,
        name: String,
        size: Pixels,
    },
    /// The same, that is not a square.
    Film {
        folder: &'static str,
        name: &'static str,
        size: [Pixels; 2],
    },
    Icon {
        icon: IconName,
        color: Hsla,
        size: Pixels,
    },
    Polygon(Polygon),
    Land(Land),
}

/// In a square of this size, whose corner is the origin.
pub struct Polygon {
    pub corners: Vec<[Pixels; 2]>,
    pub color: Hsla,
    pub size: Pixels,
}

pub fn div() -> Node {
    Node::default()
}

pub fn h_flex() -> Node {
    div().flex().flex_row().items_center()
}

pub fn v_flex() -> Node {
    div().flex().flex_col()
}

impl Node {
    pub fn child(mut self, child: impl Into<Child>) -> Self {
        self.children.push(child.into());
        self
    }

    pub fn children(mut self, children: impl IntoIterator<Item = impl Into<Child>>) -> Self {
        self.children.extend(children.into_iter().map(Into::into));
        self
    }

    /// `size`: of the text around it.
    pub fn html(&self, size: Pixels) -> String {
        let mut html = String::new();
        let around = Around { size, line: phi() };
        self.write(around, &mut html);
        html
    }

    fn write(&self, around: Around, html: &mut String) {
        let mut css = Css::default();
        let around = css.style(self.style.clone(), around);
        *html += "<div style=\"";
        *html += &css.0;
        *html += "\">";
        for child in &self.children {
            match child {
                Child::Node(node) => node.write(around, html),
                Child::Text(text) => escape(text, html),
                Child::Picture { folder, name, size } => image(folder, name, [*size; 2], "", html),
                Child::Whole { folder, name, size } => {
                    image(folder, name, [*size; 2], ";border-radius:0", html);
                }
                Child::Film { folder, name, size } => {
                    image(folder, name, *size, ";border-radius:0", html);
                }
                Child::Icon { icon, color, size } => *html += &svg(icon, *color, *size),
                Child::Polygon(shape) => shape.write(html),
                Child::Land(land) => land.write(html),
            }
        }
        *html += "</div>";
    }
}

impl Styled for Node {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl IntoElement for Node {
    type Element = Div;

    fn into_element(self) -> Div {
        self.element(None)
    }
}

impl Node {
    /// `cuts`: to be told where something is drawn.
    pub fn element(self, cuts: Option<&Cuts>) -> Div {
        let cuts = cuts.filter(|_| !is_clear(&self.style));
        let mark = cuts.filter(|_| self.shows()).map(|c| c.mark(&self.style));
        let mut element = gpui_kit::div();
        *element.style() = self.style;
        let children = self.children.into_iter().map(|child| match child {
            Child::Node(node) => node.element(cuts).into_any_element(),
            Child::Text(text) => text.into_any_element(),
            Child::Picture { folder, name, size } => {
                let picture = picture(folder, name).without_shape();
                picture.size(size).rounded_full().into_any_element()
            }
            Child::Whole { folder, name, size } => {
                let picture = picture(folder, name).without_shape();
                picture.size(size).into_any_element()
            }
            Child::Film { folder, name, size } => {
                let picture = picture(folder, name).without_shape();
                picture.w(size[0]).h(size[1]).into_any_element()
            }
            Child::Icon { icon, color, size } => {
                let icon = Icon::new(icon).size(size).text_color(color);
                icon.into_any_element()
            }
            Child::Polygon(shape) => shape.element(cuts.cloned()).into_any_element(),
            Child::Land(land) => land.into_any_element(),
        });
        element.children(mark).children(children)
    }

    /// Whether it draws something by itself. Not a border alone: what is inside would be
    /// black too.
    fn shows(&self) -> bool {
        let inside = |child: &Child| !matches!(child, Child::Node(_) | Child::Polygon(_));
        self.style.background.is_some() || self.children.iter().any(inside)
    }
}

impl Polygon {
    fn write(&self, html: &mut String) {
        let side = f32::from(self.size);
        let _ = write!(
            html,
            "<svg style=\"display:block\" width=\"{side}\" height=\"{side}\"><polygon fill=\"{}\" points=\"",
            color(self.color)
        );
        for [x, y] in &self.corners {
            let _ = write!(html, "{:.2},{:.2} ", f32::from(*x), f32::from(*y));
        }
        *html += "\"/></svg>";
    }

    fn element(self, cuts: Option<Cuts>) -> Canvas<()> {
        let size = self.size;
        let paint = move |bounds: Bounds<Pixels>, (), window: &mut Window, _: &mut App| {
            let corners = self.corners.iter();
            let corners: Vec<_> = corners
                .map(|[x, y]| bounds.origin + point(*x, *y))
                .collect();
            let mut path = PathBuilder::fill();
            path.add_polygon(&corners, true);
            if let Some(cuts) = cuts {
                cuts.polygon(&corners);
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, self.color);
            }
        };
        canvas(|_, _, _| (), paint).size(size)
    }
}

impl From<Polygon> for Child {
    fn from(shape: Polygon) -> Self {
        Self::Polygon(shape)
    }
}

impl From<Node> for Child {
    fn from(node: Node) -> Self {
        Self::Node(node.into())
    }
}

impl From<String> for Child {
    fn from(text: String) -> Self {
        Self::Text(text.into())
    }
}

impl From<&'static str> for Child {
    fn from(text: &'static str) -> Self {
        Self::Text(text.into())
    }
}

/// `more`: style of this one. Asked for by `has_image` when it is missing, and there a
/// moment later.
fn image(folder: &str, name: &str, size: [Pixels; 2], more: &str, html: &mut String) {
    if has_image(&format!("{folder}/{name}")) {
        let [width, height] = size.map(f32::from);
        *html += &format!(
            "<img src=\"/images/{folder}/{name}\" style=\"width:{width}px;height:{height}px{more}\">"
        );
    }
}

fn svg(icon: &IconName, tint: Hsla, size: Pixels) -> String {
    let file = Files.load(&icon.path()).ok().flatten();
    let file = file.and_then(|file| String::from_utf8(file.into_owned()).ok());
    let style = format!(
        "<svg style=\"display:block;width:{size};height:{size};color:{}\"",
        color(tint),
        size = pixels(size),
    );
    file.map_or_else(String::new, |file| file.replacen("<svg", &style, 1))
}

fn escape(text: &str, html: &mut String) {
    for c in text.chars() {
        match c {
            '&' => *html += "&amp;",
            '<' => *html += "&lt;",
            '>' => *html += "&gt;",
            '"' => *html += "&quot;",
            c => html.push(c),
        }
    }
}

#[derive(Clone, Copy)]
struct Around {
    size: Pixels,
    line: DefiniteLength,
}

/// Declarations for a `style` attribute. The page sets what GPUI does by default.
#[derive(Default)]
struct Css(String);

impl Css {
    fn set(&mut self, name: &str, value: impl Display) {
        // A string never refuses.
        let _ = write!(self.0, "{name}:{value};");
    }

    fn set_some(&mut self, name: &str, value: Option<impl Display>) {
        if let Some(value) = value {
            self.set(name, value);
        }
    }

    /// Top, right, bottom and left, or the corners from the top left one.
    fn around<T>(&mut self, names: [&str; 4], values: [Option<T>; 4], css: fn(T) -> String) {
        for (name, value) in names.into_iter().zip(values) {
            self.set_some(name, value.map(css));
        }
    }

    /// Every field used has to be here: what remains would only show over the game.
    fn style(&mut self, mut style: StyleRefinement, around: Around) -> Around {
        self.set_some("display", style.display.take().map(display));
        self.set_some("position", style.position.take().map(position));
        let e = std::mem::take(&mut style.inset);
        self.around(INSET, [e.top, e.right, e.bottom, e.left], length);
        self.set_some("width", style.size.width.take().map(length));
        self.set_some("height", style.size.height.take().map(length));
        self.set_some("min-width", style.min_size.width.take().map(length));
        self.set_some("min-height", style.min_size.height.take().map(length));
        let e = std::mem::take(&mut style.margin);
        self.around(MARGIN, [e.top, e.right, e.bottom, e.left], length);
        let e = std::mem::take(&mut style.padding);
        self.around(PADDING, [e.top, e.right, e.bottom, e.left], definite);
        let e = std::mem::take(&mut style.border_widths);
        self.around(BORDER, [e.top, e.right, e.bottom, e.left], absolute);
        self.set_some("align-items", style.align_items.take().map(align));
        self.set_some("justify-content", style.justify_content.take().map(justify));
        self.set_some("column-gap", style.gap.width.take().map(definite));
        self.set_some("row-gap", style.gap.height.take().map(definite));
        self.set_some("flex-direction", style.flex_direction.take().map(direction));
        self.set_some("flex-basis", style.flex_basis.take().map(length));
        self.set_some("flex-grow", style.flex_grow.take());
        self.set_some("flex-shrink", style.flex_shrink.take());
        self.set_some("overflow-x", style.overflow.x.take().map(overflow));
        self.set_some("overflow-y", style.overflow.y.take().map(overflow));
        if let Some(Fill::Color(background)) = style.background.take() {
            self.set_some("background", background.as_solid().map(color));
        }
        self.set_some("border-color", style.border_color.take().map(color));
        let c = std::mem::take(&mut style.corner_radii);
        let corners = [c.top_left, c.top_right, c.bottom_right, c.bottom_left];
        self.around(CORNERS, corners, absolute);
        self.set_some("opacity", style.opacity.take());
        let around = self.text(&mut style, around);
        debug_assert_eq!(style, StyleRefinement::default(), "not written in HTML");
        around
    }

    fn text(&mut self, style: &mut StyleRefinement, around: Around) -> Around {
        let text = &mut style.text;
        self.set_some("color", text.color.take().map(color));
        self.set_some("font-weight", text.font_weight.take().map(|w| w.0));
        let nowrap = text.white_space.take();
        let nowrap = nowrap.map(|space| match space {
            WhiteSpace::Normal => "normal",
            WhiteSpace::Nowrap => "nowrap",
        });
        self.set_some("white-space", nowrap);
        let (size, line) = (text.font_size.take(), text.line_height.take());
        let changed = size.is_some() || line.is_some();
        let around = Around {
            size: size.map_or(around.size, |size| size.to_pixels(REM)),
            line: line.unwrap_or(around.line),
        };
        if changed {
            self.set("font-size", pixels(around.size));
            // GPUI rounds it.
            let line = around.line.to_pixels(around.size.into(), REM);
            self.set("line-height", pixels(line.round()));
        }
        around
    }
}

const REM: Pixels = px(16.);
const INSET: [&str; 4] = ["top", "right", "bottom", "left"];
const MARGIN: [&str; 4] = ["margin-top", "margin-right", "margin-bottom", "margin-left"];
const PADDING: [&str; 4] = [
    "padding-top",
    "padding-right",
    "padding-bottom",
    "padding-left",
];
const BORDER: [&str; 4] = [
    "border-top-width",
    "border-right-width",
    "border-bottom-width",
    "border-left-width",
];
const CORNERS: [&str; 4] = [
    "border-top-left-radius",
    "border-top-right-radius",
    "border-bottom-right-radius",
    "border-bottom-left-radius",
];

fn pixels(length: Pixels) -> String {
    format!("{}px", f32::from(length))
}

fn absolute(length: AbsoluteLength) -> String {
    pixels(length.to_pixels(REM))
}

fn definite(length: DefiniteLength) -> String {
    match length {
        DefiniteLength::Absolute(length) => absolute(length),
        DefiniteLength::Fraction(share) => format!("{}%", share * 100.),
    }
}

fn length(length: Length) -> String {
    match length {
        Length::Definite(length) => definite(length),
        Length::Auto => "auto".into(),
    }
}

fn color(color: Hsla) -> String {
    let Rgba { r, g, b, a } = color.into();
    let [r, g, b] = [r, g, b].map(|part| (part * 255.).round());
    format!("rgba({r},{g},{b},{a})")
}

fn display(display: Layout) -> &'static str {
    match display {
        Layout::Block => "block",
        Layout::Flex => "flex",
        Layout::Grid => "grid",
        Layout::None => "none",
    }
}

fn position(position: Position) -> &'static str {
    match position {
        Position::Relative => "relative",
        Position::Absolute => "absolute",
    }
}

fn overflow(overflow: Overflow) -> &'static str {
    match overflow {
        Overflow::Visible => "visible",
        Overflow::Clip => "clip",
        _ => "hidden",
    }
}

fn direction(direction: FlexDirection) -> &'static str {
    match direction {
        FlexDirection::Row => "row",
        FlexDirection::Column => "column",
        FlexDirection::RowReverse => "row-reverse",
        FlexDirection::ColumnReverse => "column-reverse",
    }
}

fn align(align: AlignItems) -> &'static str {
    match align {
        AlignItems::Start => "start",
        AlignItems::End => "end",
        AlignItems::FlexStart => "flex-start",
        AlignItems::FlexEnd => "flex-end",
        AlignItems::Center => "center",
        AlignItems::Baseline => "baseline",
        AlignItems::Stretch => "stretch",
    }
}

fn justify(justify: AlignContent) -> &'static str {
    match justify {
        AlignContent::Start => "start",
        AlignContent::End => "end",
        AlignContent::FlexStart => "flex-start",
        AlignContent::FlexEnd => "flex-end",
        AlignContent::Center => "center",
        AlignContent::Stretch => "stretch",
        AlignContent::SpaceBetween => "space-between",
        AlignContent::SpaceEvenly => "space-evenly",
        AlignContent::SpaceAround => "space-around",
    }
}
