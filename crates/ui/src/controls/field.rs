use bezel::{
    theme::{Metrics, TextStyle},
    ui::input::{FieldEvent, InsertNewline, Shape, TextField},
};
use gpui::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, Font, FontWeight, HoverListenerMode, InteractiveElement,
    IntoElement, KeyBinding, ParentElement, Pixels, Render, SharedString, StatefulInteractiveElement, Styled, Subscription, TextRun,
    Window, actions, div, font, prelude::FluentBuilder, px,
};

use crate::{
    icons::{Icon, icon},
    motion::{FADE, Follow, HOVER, grow},
    poster::{poster_family, poster_fit},
    theme::{MONO, SANS, fg, ground, hot, leading, look, mix, text},
};

actions!(freshcoat_field, [KeepText, LeaveText]);

const CONTEXT: &str = "FreshcoatField";
/// Where Enter begins a new line.
const LINES: &str = "FreshcoatLines";

pub(crate) fn bind(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("enter", KeepText, Some(CONTEXT)),
        KeyBinding::new("escape", LeaveText, Some(CONTEXT)),
        KeyBinding::new("shift-enter", InsertNewline, Some(CONTEXT)),
        KeyBinding::new("escape", KeepText, Some(LINES)),
        KeyBinding::new("cmd-enter", KeepText, Some(LINES)),
        KeyBinding::new("shift-enter", InsertNewline, Some(LINES)),
    ]);
}

/// What came of typing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FieldDid {
    Change(SharedString),
    /// Enter, or a click somewhere else.
    Done(SharedString),
    /// Escape. The text is again what it was before.
    Cancel,
}

#[derive(Clone, Copy, PartialEq)]
enum Set {
    Sans(f32),
    Mono(f32),
    /// Size, width and the room it has to fit in.
    Poster(f32, f32, Option<f32>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Frame {
    None,
    Small,
    Well,
    Full,
}

/// A text field: an entity to subscribe to, drawn with `text_field(&field)`.
pub struct Field {
    input: Entity<TextField>,
    set: Set,
    frame: Frame,
    icon: Option<Icon>,
    shape: Shape,
    wrong: Follow,
    focused: Follow,
    hover: Follow,
    /// The text as far as is known here: another one in `input` was typed.
    held: SharedString,
    /// What it held when typing began, while it lasts.
    before: Option<SharedString>,
    _heard: [Subscription; 3],
}

impl EventEmitter<FieldDid> for Field {}

impl Focusable for Field {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

pub fn text_field(field: &Entity<Field>) -> Entity<Field> {
    field.clone()
}

impl Field {
    pub fn new(text: impl Into<SharedString>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let text = text.into();
        let input = cx.new(|cx| {
            let mut input = TextField::new(cx).with_frame(false).with_key_context(CONTEXT);
            input.set_content(text.clone(), cx);
            input
        });
        let focus = input.focus_handle(cx);
        let heard = [
            cx.subscribe(&input, |own, input, event, cx| {
                let text = input.read(cx).content().clone();
                if matches!(event, FieldEvent::Changed(_)) && text != own.held {
                    own.before.get_or_insert(std::mem::replace(&mut own.held, text.clone()));
                    cx.emit(FieldDid::Change(text));
                    cx.notify();
                }
            }),
            cx.on_focus(&focus, window, |own, _, cx| own.begin(cx)),
            cx.on_blur(&focus, window, |own, _, cx| own.finish(cx)),
        ];
        Self {
            input,
            set: Set::Sans(14.0),
            frame: Frame::Full,
            icon: None,
            shape: Shape::Line,
            wrong: Follow::new(0.0, FADE),
            focused: Follow::new(0.0, FADE),
            hover: Follow::new(0.0, HOVER),
            held: text,
            before: None,
            _heard: heard,
        }
    }

    pub fn placeholder(self, text: impl Into<SharedString>, cx: &mut App) -> Self {
        self.input.update(cx, |input, cx| input.set_placeholder(text, cx));
        self
    }
    pub fn size(mut self, size: f32) -> Self {
        self.set = Set::Sans(size);
        self
    }
    pub fn mono(mut self, size: f32) -> Self {
        self.set = Set::Mono(size);
        self
    }
    /// In poster type, without a frame.
    pub fn poster(mut self, size: f32, width: f32) -> Self {
        (self.set, self.frame) = (Set::Poster(size, width, None), Frame::None);
        self
    }
    /// Gets narrower and then smaller while the text is longer than that. For poster type.
    pub fn fit(mut self, room: f32) -> Self {
        if let Set::Poster(size, width, _) = self.set {
            self.set = Set::Poster(size, width, Some(room));
        }
        self
    }
    /// A number in a row: small, mono, as wide as what it holds.
    pub fn small(mut self) -> Self {
        (self.set, self.frame) = (Set::Mono(12.0), Frame::Small);
        self
    }
    /// A value on a slider: in its type and at its place.
    fn figure(mut self) -> Self {
        (self.set, self.frame) = (Set::Sans(text::LABEL), Frame::Well);
        self
    }
    pub fn frameless(mut self) -> Self {
        self.frame = Frame::None;
        self
    }
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }
    /// That many lines high. Enter still ends it, shift and Enter begin a new line.
    pub fn lines(self, lines: usize, cx: &mut App) -> Self {
        self.shaped(Shape::Rows(lines), CONTEXT, cx)
    }
    /// As high as its text, from `min` to `max` lines, then it scrolls. Enter begins a new line; Escape, cmd-Enter or a click
    /// somewhere else end it, and it keeps what was typed.
    pub fn growing(self, min: usize, max: usize, cx: &mut App) -> Self {
        self.shaped(Shape::Grow { min, max }, LINES, cx)
    }

    fn shaped(mut self, shape: Shape, context: &'static str, cx: &mut App) -> Self {
        self.shape = shape;
        self.input.update(cx, |input, cx| {
            let old = std::mem::replace(input, TextField::new(cx));
            *input = old.with_shape(shape).with_key_context(context);
            // As a single line it took the line breaks out.
            input.set_content(self.held.clone(), cx);
        });
        self
    }

    /// Another size of type from now on, in the middle of typing too.
    pub fn resize(&mut self, to: f32, cx: &mut Context<Self>) {
        let (Set::Sans(size) | Set::Mono(size) | Set::Poster(size, ..)) = &mut self.set;
        if *size != to {
            *size = to;
            cx.notify();
        }
    }

    /// Other room for poster type to fit in.
    pub fn refit(&mut self, room: f32, cx: &mut Context<Self>) {
        if let Set::Poster(.., held) = &mut self.set
            && *held != Some(room)
        {
            *held = Some(room);
            cx.notify();
        }
    }

    pub fn text(&self, cx: &App) -> SharedString {
        self.input.read(cx).content().clone()
    }

    /// Holds `text` from now on, unless somebody is typing.
    pub fn show(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        let text = text.into();
        if self.before.is_none() && self.text(cx) != text {
            self.write(text, cx);
        }
    }

    /// Holds `text` from now on, also while somebody is typing: undo, or words that are written elsewhere too.
    pub fn set(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        let text = text.into();
        if self.held != text {
            self.write(text, cx);
        }
    }

    /// What it holds isn't good enough: its edge turns red.
    pub fn set_wrong(&mut self, wrong: bool, cx: &mut Context<Self>) {
        self.wrong.to(f32::from(wrong));
        cx.notify();
    }

    /// Takes the keys, with everything in it selected.
    pub fn take(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.begin(cx);
        self.input.update(cx, |input, cx| input.select(0..input.content().len(), cx));
        window.focus(&self.input.focus_handle(cx), cx);
    }

    fn write(&mut self, text: SharedString, cx: &mut Context<Self>) {
        self.held = text.clone();
        self.input.update(cx, |input, cx| input.set_content(text, cx));
    }

    fn begin(&mut self, cx: &mut Context<Self>) {
        if self.before.is_none() {
            self.before = Some(self.text(cx));
            cx.notify();
        }
    }

    fn finish(&mut self, cx: &mut Context<Self>) {
        if self.before.take().is_some() {
            cx.emit(FieldDid::Done(self.text(cx)));
            cx.notify();
        }
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        if let Some(before) = self.before.take() {
            if self.text(cx) != before {
                self.write(before, cx);
            }
            cx.emit(FieldDid::Cancel);
            cx.notify();
        }
    }
}

/// Has a value on a row typed. `done` gets what was typed, or nothing after Escape and when it still says the same: what is
/// shown may be a rounded value, and that stays as it is.
pub(crate) fn ask(
    text: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
    done: impl Fn(Option<SharedString>, &mut Window, &mut App) + 'static,
) -> (Entity<Field>, Subscription) {
    let text = text.into();
    let field = cx.new(|cx| Field::new(text.clone(), window, cx).figure());
    let heard = window.subscribe(&field, cx, move |_, did: &FieldDid, window, cx| match did {
        FieldDid::Change(_) => {}
        FieldDid::Done(typed) => done((*typed != text).then(|| typed.clone()), window, cx),
        FieldDid::Cancel => done(None, window, cx),
    });
    field.update(cx, |field, cx| field.take(window, cx));
    (field, heard)
}

/// How wide a line of `text` runs in `font`.
fn measure(text: &str, font: Font, size: f32, window: &Window) -> Pixels {
    let run = TextRun { len: text.len(), font, color: gpui::black(), background_color: None, underline: None, strikethrough: None };
    window.text_system().layout_line(text, px(size), &[run], None).width
}

impl Render for Field {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focus = self.input.focus_handle(cx);
        let has_keys = focus.is_focused(window);
        self.focused.to(f32::from(has_keys));
        let (focused, hover, wrong) = (self.focused.now(window), self.hover.now(window), self.wrong.now(window));
        let text = self.text(cx);
        let weight = if self.frame == Frame::Well { FontWeight::MEDIUM } else { FontWeight::NORMAL };
        let (family, size, line, weight, box_size) = match self.set {
            Set::Sans(size) => (SharedString::from(SANS), size, leading(size) / size, weight, size),
            Set::Mono(size) => (SharedString::from(MONO), size, leading(size) / size, FontWeight::NORMAL, size),
            Set::Poster(size, width, room) => {
                let (small, narrow) = room.map_or((size, width), |room| poster_fit(&text, size, width, room - 4.0));
                (poster_family(narrow), small, 1.035, FontWeight::BLACK, size)
            }
        };
        let metrics = Metrics::new(TextStyle::Body, line, weight).scaled(size / TextStyle::Body.painted());
        self.input.update(cx, |input, cx| {
            input.text_color = Some(fg());
            input.set_metrics(metrics, cx);
        });
        let is_poster = matches!(self.set, Set::Poster(..));
        let hugs = match self.frame {
            Frame::Small => measure(&text, font(MONO), 12.0, window) + px(4.0),
            Frame::Well => measure(&text, Font { weight, ..font(SANS) }, size, window) + px(2.0),
            _ => px(0.0),
        };
        let input = match self.shape {
            Shape::Grow { .. } => grow("lines", self.input.clone()).into_any_element(),
            _ => self.input.clone().into_any_element(),
        };
        let input = div().flex_1().min_w_0().font_family(family).child(input);
        div()
            .on_action(cx.listener(|own, _: &KeepText, window, cx| {
                own.finish(cx);
                window.blur(cx);
            }))
            .on_action(cx.listener(|own, _: &LeaveText, window, cx| {
                own.cancel(cx);
                window.blur(cx);
            }))
            .when(has_keys, |el| {
                el.on_mouse_down_out(cx.listener(|own, _, window, cx| {
                    own.finish(cx);
                    window.blur(cx);
                }))
            })
            .flex()
            .items_center()
            .map(|el| match self.frame {
                Frame::None if is_poster => {
                    // The same box a `Poster` has, with the letters at the same place in it.
                    let above = box_size * crate::poster::BASELINE - size * 0.795 - (box_size - size) * crate::poster::CAPITAL / 2.0;
                    el.w_full().items_start().h(px(box_size * crate::poster::HEIGHT)).child(input.mt(px(above))).into_any_element()
                }
                Frame::None => el.w_full().child(input).into_any_element(),
                Frame::Small => el
                    .flex_none()
                    .h(px(20.0))
                    .px(px(6.0))
                    .mr(px(-6.0))
                    .rounded(px(6.0))
                    .bg(fg().opacity(0.12))
                    .child(div().w(hugs.max(px(20.0))).font_family(MONO).child(self.input.clone()))
                    .into_any_element(),
                Frame::Well => el
                    .flex_none()
                    .h(px(24.0))
                    .pl(px(6.0))
                    .pr(px(4.0))
                    .rounded(px(6.0))
                    .bg(ground().opacity(0.62))
                    .child(div().w(hugs.max(px(14.0))).font_family(SANS).child(self.input.clone()))
                    .into_any_element(),
                Frame::Full => el
                    .id("frame")
                    .hover_listener_mode(HoverListenerMode::InputModalityIndependent)
                    .on_hover(cx.listener(|own, on: &bool, _, cx| {
                        own.hover.to(f32::from(*on));
                        cx.notify();
                    }))
                    .w_full()
                    .gap(px(8.0))
                    .px(px(12.0))
                    .map(|el| if self.shape == Shape::Line { el.h(px(look::BUTTON)) } else { el.py(px(10.0)) })
                    .rounded(px(look::RADIUS))
                    .bg(fg().opacity(0.09 + 0.02 * hover * (1.0 - focused) + 0.04 * focused))
                    .border_1()
                    .border_color(mix(fg().opacity(0.18 + 0.08 * hover * (1.0 - focused) + 0.32 * focused), hot(), wrong))
                    .children(self.icon.map(|name| icon(name, 16.0).text_color(fg().opacity(0.62 + 0.38 * focused))))
                    .child(input)
                    .into_any_element(),
            })
    }
}
