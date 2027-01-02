//! What a player gave about a point: a few words on its card, and a picture in a window of its
//! own. It can spoil the solution, so it is only asked for when the player wants it.

use super::routes::Answer;
use super::*;
use crate::view::dialog::MARGIN;

const WIDTH: f32 = 1000.;
/// Of the window, what the picture cannot take: the title, the bar and the margins.
const AROUND: f32 = 190.;
const SHAPE: f32 = 16. / 9.;

/// On a card. `rows`: about the room that it takes.
#[derive(Default)]
pub(super) struct Note {
    pub(super) body: Option<Div>,
    pub(super) rows: usize,
}

pub(in crate::view) struct PictureWindow {
    focus: FocusHandle,
    address: String,
    picture: Answer<Picture>,
}

impl Stats {
    pub(super) fn note_of(&self, model: &Model, cx: &mut Context<Self>) -> Note {
        let Some(note) = self.map_view.note(model) else {
            return Note::default();
        };
        let text = self.text().map;
        let words = (!note.words.is_empty()).then(|| note.words.clone());
        let words = words.map(|words| small_text(words).whitespace_normal());
        // The note can date from before the switch.
        let picture = note.picture.clone().filter(|_| self.settings.images);
        let button = picture.map(|address| {
            let button = Button::new("map-picture")
                .framed()
                .icon(Icon::new(IconName::Image))
                .label(text.picture)
                .tooltip(text.picture_detail)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_picture(address.clone(), window, cx);
                }));
            div().pt_1().child(button)
        });
        let rows = note_rows(words.is_some()) + mark_rows(button.is_some());
        let body = (rows > 0).then(|| v_flex().gap_1().children(words).children(button));
        Note { body, rows }
    }

    fn open_picture(&mut self, address: String, window: &mut Window, cx: &mut Context<Self>) {
        if !self.settings.images {
            return;
        }
        let focus = cx.focus_handle();
        // For the keys.
        focus.focus(window, cx);
        self.picture_window = Some(PictureWindow {
            focus,
            address: address.clone(),
            picture: Answer::Asked,
        });
        cx.notify();
        cx.spawn(async move |this, cx| {
            let asked = {
                let address = address.clone();
                let executor = cx.background_executor();
                executor.spawn(async move { images::ask(&address) })
            };
            let found = asked.await;
            let _ = this.update(cx, |this, cx| {
                // It may be closed, or show another one.
                let open = this.picture_window.as_mut();
                if let Some(open) = open.filter(|open| open.address == address) {
                    let found = found.map(|frame| Arc::new(RenderImage::new([frame])));
                    open.picture = Answer::new(found, "picture of the map");
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn close_picture(&mut self, cx: &mut Context<Self>) {
        if let Some(open) = self.picture_window.take()
            && let Answer::Found(picture) = open.picture
        {
            cx.drop_image(picture, None);
        }
        cx.notify();
    }

    /// Its frame has its size from the start: nothing moves when the picture comes.
    pub(in crate::view) fn picture_window(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let open = self.picture_window.as_ref()?;
        let text = self.text().map;
        let room = window.viewport_size();
        let width = (room.width.as_f32() - 2. * MARGIN).min(WIDTH) - 2. * MARGIN;
        let width = width.min((room.height.as_f32() - AROUND) * SHAPE).max(200.);
        let inside = match &open.picture {
            Answer::Asked => small(self.text().routes.loading).into_any_element(),
            Answer::Failed => small(text.no_picture).into_any_element(),
            Answer::Found(picture) => img(ImageSource::Render(picture.clone()))
                .size_full()
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
        };
        let frame = h_flex()
            .w(px(width))
            .h(px(width / SHAPE))
            .justify_center()
            .rounded(px(6.))
            .overflow_hidden()
            .bg(theme::background())
            .child(inside);
        let panel = self
            .dialog_panel(width + 2. * MARGIN, text.official, Self::close_picture, cx)
            .child(frame);
        Some(self.dialog(
            "picture-window",
            &open.focus,
            Self::close_picture,
            |_, _, _| {},
            panel,
            cx,
        ))
    }
}
