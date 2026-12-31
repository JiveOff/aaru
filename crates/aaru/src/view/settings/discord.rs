//! What Discord shows, piece by piece.

use super::{block, choices};
use crate::presence::{Card, Line, Picture, Piece, Presence, Visual};
use crate::view::*;

/// A piece being dragged, also what is drawn under the mouse.
#[derive(Clone, Copy)]
pub(super) struct DraggedPiece {
    piece: Piece,
    line: Line,
    label: &'static str,
}

impl Render for DraggedPiece {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        chip(self.label, true)
    }
}

impl Stats {
    pub(in crate::view) fn set_discord(&mut self, on: bool) {
        self.settings.discord = on;
        {
            let mut model = self.engine.model();
            model.discord = on && model.status != Status::Replay;
            model.touch();
        }
        self.save();
    }

    pub(super) fn discord(&self, model: &Model, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.text();
        let replay = model.status == Status::Replay;
        let detail = if replay {
            text.settings.show_zone_replay
        } else {
            text.settings.show_zone_detail
        };
        let shown = &self.settings.presence;
        let switch = Toggle::new("discord")
            .checked(self.settings.discord)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.set_discord(*on);
                cx.notify();
            }));
        let time = Toggle::new("time")
            .checked(shown.time)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                let on = *on;
                this.edit_presence(|p| p.time = on, cx);
            }));
        let stage = Toggle::new("stage")
            .checked(shown.stage)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                let on = *on;
                this.edit_presence(|p| p.stage = on, cx);
            }));
        let place = [shown.large, shown.small].contains(&Picture::Place);
        let favorite = [shown.large, shown.small].contains(&Picture::Favorite);
        v_flex()
            .gap_6()
            .child(switch.row(text.discord.show_on_discord, Some(detail)))
            .child(self.discord_card(model))
            .child(block(
                text.discord.first_line,
                self.pieces("first", Line::First, cx),
            ))
            .child(
                v_flex()
                    .gap_2()
                    .child(block(
                        text.discord.second_line,
                        self.pieces("second", Line::Second, cx),
                    ))
                    .child(small(text.discord.lines_detail)),
            )
            .child(block(
                text.discord.large_image,
                self.pictures("large", shown.large, |p| &mut p.large, cx),
            ))
            .child(block(
                text.discord.small_image,
                self.pictures("small", shown.small, |p| &mut p.small, cx),
            ))
            .when(favorite, |this| {
                this.child(block(text.discord.favorite, self.favorites(model, cx)))
            })
            .when(place && self.settings.stage_names, |this| {
                this.child(stage.row(
                    text.discord.stage_picture,
                    Some(text.discord.stage_picture_detail),
                ))
            })
            .child(time.row(text.discord.play_time, None))
    }

    pub(super) fn edit_presence(
        &mut self,
        edit: impl FnOnce(&mut Presence),
        cx: &mut Context<Self>,
    ) {
        edit(&mut self.settings.presence);
        {
            let mut model = self.engine.model();
            model.presence = self.settings.presence.clone();
            model.touch();
        }
        self.save();
        cx.notify();
    }

    /// The pieces of the line in their order, then the others. Clicking adds or
    /// removes, dragging moves.
    fn pieces(&self, id: &'static str, line: Line, cx: &mut Context<Self>) -> impl IntoElement {
        let used = self.settings.presence.line(line);
        let others = Piece::ALL.into_iter().filter(|p| !used.contains(p));
        let mut chips = Vec::new();
        for piece in used.iter().copied().chain(others) {
            let label = self.text().piece(piece);
            let dragged = DraggedPiece { piece, line, label };
            chips.push(
                chip(label, used.contains(&piece))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.edit_presence(|p| p.toggle(line, piece), cx);
                    }))
                    .on_drag(dragged, |dragged, _, _, cx| cx.new(|_| *dragged))
                    .drag_over::<DraggedPiece>(|style, _, _, _| {
                        style.bg(theme::accent().opacity(0.35))
                    })
                    .on_drop(cx.listener(move |this, dragged: &DraggedPiece, _, cx| {
                        this.drop_piece(*dragged, line, Some(piece), cx);
                    })),
            );
        }
        choices(id, chips)
            .drag_over::<DraggedPiece>(|style, _, _, _| style.border_color(theme::accent()))
            .on_drop(cx.listener(move |this, dragged: &DraggedPiece, _, cx| {
                this.drop_piece(*dragged, line, None, cx);
            }))
    }

    fn drop_piece(
        &mut self,
        dragged: DraggedPiece,
        line: Line,
        target: Option<Piece>,
        cx: &mut Context<Self>,
    ) {
        self.edit_presence(
            |p| p.move_piece(dragged.piece, dragged.line, line, target),
            cx,
        );
    }

    fn favorites(&self, model: &Model, cx: &mut Context<Self>) -> impl IntoElement {
        let chosen = self.settings.presence.favorite;
        let mut faces = Vec::new();
        for character in &model.roster.characters {
            let avatar = character.avatar;
            faces.push(
                press(("favorite", avatar), self.names.avatar(avatar))
                    .p(px(2.))
                    .rounded_full()
                    .border_2()
                    .border_color(if chosen == Some(avatar) {
                        theme::accent()
                    } else {
                        theme::border().opacity(0.)
                    })
                    .hover(|style| style.bg(theme::hover()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.edit_presence(|p| p.favorite = Some(avatar), cx);
                    }))
                    .child(portrait(avatar, 36.)),
            );
        }
        h_flex().flex_wrap().gap(px(2.)).children(faces)
    }

    /// What others will see, with current data.
    fn discord_card(&self, model: &Model) -> impl IntoElement {
        let text = self.text();
        let card = Card::new(model, text);
        // Game closed: the names of the chosen pieces instead of their values.
        let empty = card.first.is_none();
        let names = |pieces: &[Piece]| {
            let names: Vec<_> = pieces.iter().map(|p| text.piece(*p)).collect();
            (empty && !names.is_empty()).then(|| names.join(" · "))
        };
        let shown = &self.settings.presence;
        let line = |value: Option<String>| {
            value.map(|value| {
                div()
                    .truncate()
                    .text_size(px(13.))
                    .line_height(px(18.))
                    .when(empty, |this| this.text_color(theme::muted()))
                    .child(value)
            })
        };
        let image = |visual: &Visual, size: f32| {
            picture(visual.folder, &visual.file)
                .size(px(size))
                .object_fit(ObjectFit::Cover)
        };
        let elapsed = model
            .since
            .map_or(0, |since| (Local::now().timestamp() - since).max(0));
        v_flex()
            .w(px(360.))
            .p_4()
            .gap_3()
            .rounded(px(10.))
            .border_1()
            .border_color(theme::border())
            .bg(theme::raised())
            .when(!self.settings.discord, |this| this.opacity(0.5))
            .child(small(text.discord.preview))
            .child(activity(
                card.large.as_ref().map(|large| image(large, 68.)),
                card.small.as_ref().map(|small| image(small, 24.)),
                [
                    line(card.first.or_else(|| names(&shown.first))),
                    line(card.second.or_else(|| names(&shown.second))),
                ],
                shown.time.then_some(elapsed),
            ))
    }
}

/// An activity as Discord shows it: a large image with a small one on its corner,
/// two lines, and for how many seconds.
pub(in crate::view) fn activity(
    large: Option<Arriving>,
    small: Option<Arriving>,
    lines: [Option<Div>; 2],
    elapsed: Option<i64>,
) -> Div {
    let small = small.map(|small| {
        div()
            .absolute()
            .right_0()
            .bottom_0()
            .size(px(28.))
            .rounded_full()
            .overflow_hidden()
            .border_2()
            .border_color(theme::raised())
            .bg(theme::selected())
            .child(small.rounded_full())
    });
    h_flex()
        .gap_3()
        .items_center()
        .children(large.map(|large| {
            div()
                .relative()
                .size(px(72.))
                .flex_shrink_0()
                .child(
                    div()
                        .size(px(68.))
                        .rounded(px(8.))
                        .overflow_hidden()
                        .bg(theme::selected())
                        .child(large.rounded(px(8.))),
                )
                .children(small)
        }))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(div().font_weight(FontWeight::SEMIBOLD).child("Aaru"))
                .children(lines.into_iter().flatten())
                .children(elapsed.map(|elapsed| {
                    div()
                        .text_size(px(12.))
                        .text_color(theme::green())
                        .child(format!("{}:{:02}", elapsed / 60, elapsed % 60))
                })),
        )
}
