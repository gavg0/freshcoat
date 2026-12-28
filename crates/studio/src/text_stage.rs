//! Lies over the picture while words are selected: a box around them with handles, lines where they catch, and the caret
//! while you write on the picture itself.

use freshcoat_kit::{Rect, Size, TextBlock};
use freshcoat_model::tip_on;
use freshcoat_ui::{FADE, Follow, clip, fg, ground, hot, touch, wire_silent};
use gpui::{
    App, AppContext, Bounds, Context, CursorStyle, Div, ElementInputHandler, Entity, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, ParentElement, Pixels, Point, RenderOnce, Styled, WeakEntity, Window, canvas, div, prelude::FluentBuilder, px,
};
use uuid::Uuid;

use crate::{
    editor::{Hand, Selection, StudioEditor},
    hand::{Finish, WRITER, What},
    page::StudioPage,
    plan::Plan,
    text_geometry::{Guides, Handle, Spot, dragged, moved, offset, within},
    writer::{Writer, Written},
};

/// Air between the letters and the box.
const AIR: f64 = 7.0;
const GRIP: f32 = 11.0;
/// How near a line has to be to catch, in points.
const CATCHING: f64 = 7.0;

/// The staged picture's corners.
pub const CORNER: f32 = 12.0;

pub struct StageState {
    pub writer: Option<Entity<Writer>>,
    pub guides: Guides,
    lines: [(Follow, f64); 2],
    /// What it was drawn for last, while it fades out.
    last: Option<(Uuid, TextBlock)>,
    shown: Follow,
    writing: Follow,
}

impl Default for StageState {
    fn default() -> Self {
        Self {
            writer: None,
            guides: Guides::default(),
            lines: [(Follow::new(0.0, FADE), 0.0); 2],
            last: None,
            shown: Follow::new(0.0, FADE),
            writing: Follow::new(0.0, FADE),
        }
    }
}

fn at(area: &Rect) -> Div {
    div().absolute().left(px(area.x as f32)).top(px(area.y as f32)).w(px(area.width as f32)).h(px(area.height as f32))
}

/// Shares of the display as points of the stage.
fn points(share: &Rect, stage: Size) -> Rect {
    Rect::new(share.x * stage.width, share.y * stage.height, share.width * stage.width, share.height * stage.height)
}

fn outset(area: Rect, by: f64) -> Rect {
    Rect::new(area.x - by, area.y - by, area.width + 2.0 * by, area.height + 2.0 * by)
}

impl StudioPage {
    /// The stage as it will stand, and that place in shares of it.
    fn on_stage(&self, position: Point<Pixels>, window: &Window, cx: &App) -> (Size, Spot) {
        let stage = self.plan(window, cx).stage;
        let (x, y) = (f64::from(f32::from(position.x)), f64::from(f32::from(position.y)));
        (stage.size(), Spot::new((x - stage.x) / stage.width, (y - stage.y) / stage.height))
    }

    pub(crate) fn move_words(&mut self, start: &TextBlock, way: (f32, f32), is_free: bool, window: &Window, cx: &mut Context<Self>) {
        let stage = self.plan(window, cx).stage.size();
        // Command moves freely.
        let reach = if is_free { 0.0 } else { CATCHING };
        let delta = Spot::new(f64::from(way.0) / stage.width, f64::from(way.1) / stage.height);
        let (block, guides) = moved(start, delta, stage, Spot::new(reach / stage.width, reach / stage.height));
        self.stage.guides = guides;
        self.editor.act(cx, |editor| editor.change_text(Some("move"), |own| *own = block));
    }

    pub(crate) fn resize_words(&mut self, start: &TextBlock, handle: Handle, way: (f32, f32), window: &Window, cx: &mut Context<Self>) {
        let stage = self.plan(window, cx).stage.size();
        // From the corner of the words, not from where the grip was pressed.
        let corner = Spot::of(&start.frame(stage), handle.unit());
        let to = Spot::new(corner.x + f64::from(way.0) / stage.width, corner.y + f64::from(way.1) / stage.height);
        let block = dragged(start, handle, to, stage);
        self.editor.act(cx, |editor| editor.change_text(Some("resize"), |own| *own = block));
    }

    pub(crate) fn select_letters(&mut self, position: Point<Pixels>, window: &Window, cx: &mut Context<Self>) {
        let (_, spot) = self.on_stage(position, window, cx);
        if let Some(writer) = &self.stage.writer {
            writer.update(cx, |writer, cx| writer.press(spot, true, 1, cx));
        }
    }

    /// Puts the caret before the letter nearest to the click, or at the end.
    pub(crate) fn write(&mut self, position: Option<Point<Pixels>>, window: &mut Window, cx: &mut Context<Self>) {
        let editor = self.editor.read(cx);
        let (Selection::Layer(layer), Some(block)) = (editor.selection(), editor.text_on_picture().cloned()) else { return };
        let letter = position.map_or(usize::MAX, |position| {
            let (stage, spot) = self.on_stage(position, window, cx);
            offset(&block, spot, stage)
        });
        let (editor, stage) = (self.editor.clone(), self.plan(window, cx).stage.size());
        let writer = cx.new(|cx| Writer::new(editor, layer, letter, stage, cx));
        let focus = writer.read(cx).focus.clone();
        cx.observe(&writer, |_, _, cx| cx.notify()).detach();
        // A click into a field ends it.
        let mine = writer.entity_id();
        let blurred = move |own: &mut Self, _: &mut Window, cx: &mut Context<Self>| {
            // By now another one may write.
            if own.stage.writer.as_ref().is_some_and(|writer| writer.entity_id() == mine) {
                own.stop_writing(cx);
            }
        };
        cx.on_blur(&focus, window, blurred).detach();
        window.focus(&focus, cx);
        self.stage.writer = Some(writer);
        self.know_tip("studio/words", cx);
        self.held = None;
        cx.notify();
    }

    pub(crate) fn stop_writing(&mut self, cx: &mut Context<Self>) {
        if self.stage.writer.take().is_some() {
            self.editor.act(cx, StudioEditor::rest);
            cx.notify();
        }
    }

    fn press_box(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.click_count == 2 {
            // The page would take the keys back.
            window.prevent_default();
            self.write(Some(event.position), window, cx);
        } else if let Some(block) = self.editor.read(cx).text().cloned() {
            self.hold(What::Words(block), event.position, cx);
        }
    }

    /// `area` is where the picture is in this frame; everything is measured on the stage it goes to.
    pub(crate) fn text_stage(
        &mut self,
        area: Rect,
        plan: &Plan,
        is_staged: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let editor = self.editor.read(cx);
        let words = match (editor.selection(), editor.text_on_picture()) {
            // What is pointed at has its words elsewhere.
            (Selection::Layer(id), Some(text)) if is_staged && editor.ghost().is_none() => Some((id, text.clone())),
            _ => None,
        };
        let own = &mut self.stage;
        own.shown.to(f32::from(words.is_some()));
        own.writing.to(f32::from(own.writer.is_some()));
        let (shown, writing) = (own.shown.now(window), own.writing.now(window));
        let is_live = words.is_some();
        if words.is_some() {
            own.last = words;
        } else if shown == 0.0 {
            own.last = None;
        }
        let (_, block) = own.last.clone()?;
        let stage = plan.stage.size();
        if let Some(writer) = &own.writer {
            writer.update(cx, |writer, _| writer.display = stage);
        }
        let lines: Vec<_> = [own.guides.x, own.guides.y]
            .into_iter()
            .zip(&mut own.lines)
            .map(|(line, (much, place))| {
                *place = line.unwrap_or(*place);
                much.to(f32::from(line.is_some()));
                (much.now(window), *place)
            })
            .collect();
        // Everything is in points of the stage; while the picture moves they shrink or grow with it.
        let scale = area.width / stage.width;
        let now = Size::new(stage.width * scale, stage.height * scale);
        let frame = self.words_on_the_way(points(&block.frame(stage), now), |from| points(&from.frame(stage), now));
        let has_words = frame.width > 0.0;
        let frame = outset(frame, AIR);
        let has_hand = self.held.as_ref().is_some_and(|held| held.is_on);
        let page = cx.weak_entity();
        let guides = [
            div().absolute().top_0().bottom_0().w(px(1.5)).left(px((lines[0].1 * now.width) as f32 - 0.75)).opacity(lines[0].0),
            div().absolute().left_0().right_0().h(px(1.5)).top(px((lines[1].1 * now.height) as f32 - 0.75)).opacity(lines[1].0),
        ];
        let has_box = has_words && writing < 1.0;
        let text_box = has_box.then(|| TextBox { frame, page: page.clone(), shown: 1.0 - writing, has_hand, is_live });
        // They are never out of reach: words larger than the picture have them at its edge.
        let held = within(frame, now);
        let grips = has_box.then(|| {
            let grips = Handle::ALL.map(|handle| Grip { handle, frame: held, page: page.clone(), is_live });
            div().absolute().inset_0().opacity(1.0 - writing).children(grips)
        });
        let words = div().absolute().left(px(held.x as f32)).top(px(held.y as f32)).w(px(held.width as f32)).h(px(held.height as f32));
        // Between two of the grips.
        let words = tip_on("studio/words", (&self.model, &self.navigator), words).aim((area.x + held.x + held.width * 0.25) as f32);
        let words = words.shown(is_live && has_box && self.is_calm());
        let writer = self.stage.writer.clone();
        let written = writer.map(|writer| self.written(&writer, &block, frame, now, writing, cx).into_any_element());
        let beside = self.stage.writer.is_some().then(|| {
            // A click beside the words ends writing.
            div().absolute().inset_0().on_mouse_down(
                MouseButton::Left,
                cx.listener(|own, _, window, cx| {
                    own.stop_writing(cx);
                    window.focus(&own.focus, cx);
                }),
            )
        });
        let on_picture = div().size_full().relative().children(beside).children(guides.map(|line| line.bg(hot())));
        let on_picture = clip(CORNER, on_picture.children(text_box).children(written));
        Some(at(&area).opacity(shown).child(div().absolute().inset_0().child(on_picture)).children(grips).child(words))
    }

    fn written(
        &self,
        writer: &Entity<Writer>,
        block: &TextBlock,
        frame: Rect,
        stage: Size,
        shown: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let own = writer.read(cx);
        let (caret, chosen, composing, is_dim) = (own.caret_at(block), own.chosen(block), own.composing(block), own.is_dim);
        let focus = own.focus.clone();
        let frame = Rect::new(frame.x, frame.y, frame.width.max(30.0), frame.height.max(20.0));
        let pressed = {
            let writer = writer.clone();
            cx.listener(move |own, event: &MouseDownEvent, window, cx| {
                let (_, spot) = own.on_stage(event.position, window, cx);
                writer.update(cx, |writer, cx| writer.press(spot, event.modifiers.shift, event.click_count, cx));
                if event.click_count == 1 {
                    own.hold(What::Letters, event.position, cx);
                }
                cx.stop_propagation();
            })
        };
        let hears = {
            let (writer, focus) = (writer.clone(), focus.clone());
            canvas(
                |_, _, _| (),
                move |bounds: Bounds<Pixels>, (), window, cx| {
                    window.handle_input(&focus, ElementInputHandler::new(bounds, writer), cx);
                },
            )
        };
        let types = writer.clone();
        let finish = |own: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            own.stop_writing(cx);
            window.focus(&own.focus, cx);
            cx.stop_propagation();
        };
        div()
            .absolute()
            .inset_0()
            .opacity(shown)
            .track_focus(&focus)
            .key_context(WRITER)
            .on_action(cx.listener(move |own, _: &Finish, window, cx| finish(own, window, cx)))
            .on_key_down(cx.listener(move |own, event, window, cx| match types.update(cx, |writer, cx| writer.key(event, window, cx)) {
                Written::Going => cx.stop_propagation(),
                Written::Finished => finish(own, window, cx),
                Written::Other => {}
            }))
            .child(hears.absolute().inset_0())
            .children(chosen.iter().map(|part| at(&points(part, stage)).bg(fg().opacity(0.35))))
            .children(composing.iter().map(|part| {
                let part = points(part, stage);
                if block.align == freshcoat_kit::Align::Upright {
                    return at(&Rect::new(part.max_x() + 3.0, part.y, 2.0, part.height)).bg(hot());
                }
                at(&Rect::new(part.x, part.max_y() + 5.0, part.width, 2.0)).bg(hot())
            }))
            .children(caret.map(|share| {
                let place = points(&share, stage);
                // It lies between upright letters.
                let place = if place.width > place.height {
                    Rect::new(place.x, place.y - 1.5, place.width, 3.0)
                } else {
                    Rect::new(place.x - 1.5, place.y - 5.0, 3.0, place.height + 10.0)
                };
                let edge = at(&outset(place, 1.0)).rounded_full().bg(ground().opacity(0.8));
                edge.p(px(1.0)).child(div().size_full().rounded_full().bg(fg())).opacity(if is_dim { 0.15 } else { 1.0 })
            }))
            .child(
                at(&frame)
                    .id("written")
                    .border_1()
                    .border_dashed()
                    .border_color(fg().opacity(0.55))
                    .cursor(CursorStyle::IBeam)
                    .on_mouse_down(MouseButton::Left, pressed),
            )
    }
}

/// The box around the words, moved by its inside.
#[derive(IntoElement)]
struct TextBox {
    frame: Rect,
    page: WeakEntity<StudioPage>,
    shown: f32,
    has_hand: bool,
    /// Not fading out.
    is_live: bool,
}

impl RenderOnce for TextBox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { frame, page, shown, has_hand, is_live } = self;
        let (own, now) = touch("box", false, false, window, cx);
        let fill = fg().opacity(0.06 * now.hover * f32::from(!has_hand));
        let shade = ground().opacity(0.35);
        // A dark hairline on both sides keeps the line visible on any picture.
        let edges = |by: f64, color, width: f32| {
            at(&outset(Rect::new(0.0, 0.0, frame.width, frame.height), by)).border(px(width)).border_color(color)
        };
        let body =
            at(&frame).id("box").bg(fill).child(edges(1.0, shade, 1.0)).child(edges(-1.25, shade, 1.0)).child(edges(0.0, fg(), 1.25));
        let body = if is_live {
            wire_silent(body, &own, false)
                .cursor(if has_hand { CursorStyle::ClosedHand } else { CursorStyle::OpenHand })
                .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                    _ = page.update(cx, |page, cx| page.press_box(event, window, cx))
                })
        } else {
            body
        };
        div().absolute().inset_0().opacity(shown).child(body)
    }
}

#[derive(IntoElement)]
struct Grip {
    handle: Handle,
    frame: Rect,
    page: WeakEntity<StudioPage>,
    is_live: bool,
}

impl RenderOnce for Grip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { handle, frame, page, is_live } = self;
        let (own, now) = touch(("grip", handle as usize), false, false, window, cx);
        // Easier to hit than it looks.
        const ROOM: f32 = GRIP + 16.0;
        let size = GRIP * (1.0 + 0.25 * now.hover);
        let place = Spot::of(&frame, handle.unit());
        let cursor = match handle {
            Handle::Top | Handle::Bottom => CursorStyle::ResizeUpDown,
            Handle::Left | Handle::Right => CursorStyle::ResizeLeftRight,
            Handle::TopLeft | Handle::BottomRight => CursorStyle::ResizeUpLeftDownRight,
            Handle::TopRight | Handle::BottomLeft => CursorStyle::ResizeUpRightDownLeft,
        };
        let knob = div().size(px(size + 2.0)).rounded(px(4.0)).bg(ground().opacity(0.75)).p(px(1.0));
        let el = div()
            .id(("grip", handle as usize))
            .absolute()
            .left(px(place.x as f32 - ROOM / 2.0))
            .top(px(place.y as f32 - ROOM / 2.0))
            .size(px(ROOM))
            .flex()
            .items_center()
            .justify_center()
            .child(knob.child(div().size_full().rounded(px(3.0)).bg(fg())));
        el.when(is_live, |el| {
            wire_silent(el, &own, false).cursor(cursor).occlude().on_mouse_down(MouseButton::Left, move |event, _, cx| {
                cx.stop_propagation();
                let from = event.position;
                page.update(cx, |page, cx| {
                    if let Some(block) = page.editor.read(cx).text().cloned() {
                        page.hold(What::Handle(block, handle), from, cx);
                    }
                })
                .ok();
            })
        })
    }
}
