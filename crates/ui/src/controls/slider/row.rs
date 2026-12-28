//! How a row is drawn, and what on it hears the mouse.

use gpui::{
    App, Bounds, ContentMask, Corners, CursorStyle, DispatchPhase, Entity, Font, FontWeight, HitboxBehavior, Hsla, IntoElement,
    MouseButton, MouseDownEvent, MouseExitEvent, MouseMoveEvent, MouseUpEvent, Pixels, Rgba, ShapedLine, SharedString, Styled, TextAlign,
    TextRun, Window, canvas, fill, font, linear_color_stop, linear_gradient, point, px, size,
};

use super::hand::{self, Hand, Place};
use crate::{
    controls::Paint,
    motion::{lerp, smoothstep},
    theme::{SANS, fg, ground, leading, text},
};

pub(crate) const HIGH: f32 = 34.0;
const RADIUS: f32 = 9.0;
/// From its sides to the words.
pub(crate) const PAD: f32 = 11.0;
/// From its sides to what a value is typed into.
pub(super) const WELL: f32 = 5.0;
/// Where the middle colour is.
const MIDDLE: f32 = 0.55;
const EDGE: f32 = 2.0;
const GRIP: f32 = 3.0;
/// From the grip to the upper and the lower side.
const OVER: f32 = 7.0;
const MARK: [f32; 2] = [1.0, 8.0];
/// So much room there is at least for a click on the value.
const VALUE: f32 = 36.0;

#[derive(Clone, Default)]
pub(super) enum Words {
    #[default]
    None,
    Value(SharedString),
    Ends(SharedString, SharedString),
}

pub(super) struct Look {
    pub share: f32,
    pub hover: f32,
    pub grab: f32,
    pub types: f32,
    pub stretch: f32,
    pub seen: f32,
    pub marks: usize,
    pub paint: Paint,
    pub value: SharedString,
    pub is_typing: bool,
}

/// One line of the words on a row, in figures that are all as wide.
pub(crate) fn words(text: impl Into<SharedString>, color: Hsla, room: Option<f32>, window: &Window) -> ShapedLine {
    let text = text.into();
    let font = Font { weight: FontWeight::MEDIUM, ..font(SANS) };
    let run = |len| TextRun { len, font: font.clone(), color, background_color: None, underline: None, strikethrough: None };
    let size = px(text::LABEL);
    let system = window.text_system();
    let line = system.shape_line(text.clone(), size, &[run(text.len())], None);
    let Some(room) = room.filter(|room| f32::from(line.width()) > *room) else { return line };
    let mut cut = system.line_wrapper(font.clone(), size);
    let runs = [run(text.len())];
    let (text, _) = cut.truncate_line(text, px(room.max(0.0)), "…", &runs, gpui::TruncateFrom::End);
    system.shape_line(text.clone(), size, &[run(text.len())], None)
}

/// Writes them in the middle of a row, from `left` on.
pub(crate) fn write(line: &ShapedLine, left: Pixels, row: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    let high = px(leading(text::LABEL));
    line.paint(point(left, row.center().y - high / 2.0), high, TextAlign::Left, None, window, cx).ok();
}

fn radius(row: Bounds<Pixels>) -> f32 {
    RADIUS * f32::from(row.size.height) / HIGH
}

pub(crate) fn plate(row: Bounds<Pixels>, hover: f32, seen: f32, window: &mut Window) {
    window.paint_quad(fill(row, fg().opacity(lerp(0.07, 0.11, hover) * seen)).corner_radii(px(radius(row))));
}

/// What the value lies in while it is typed, and a little of it where a click would type.
pub(crate) fn well(row: Bounds<Pixels>, wide: f32, much: f32, window: &mut Window) {
    let place = Bounds::new(point(row.right() - px(WELL + wide), row.top() + px(5.0)), size(px(wide), row.size.height - px(10.0)));
    window.paint_quad(fill(place, ground().opacity(0.5 * much)).corner_radii(px(6.0)));
}

/// How much of what is at `x` lies under words from `from` to `to`.
pub(crate) fn under(x: f32, from: f32, to: f32) -> f32 {
    const SOFT: f32 = 5.0;
    smoothstep(from - SOFT, from, x) * (1.0 - smoothstep(to, to + SOFT, x))
}

fn faint(color: Rgba, much: f32) -> Hsla {
    Hsla::from(color).opacity(much)
}

/// The paint up to `end`. It belongs to the row and stays where it is while the fill passes over it.
fn paint(row: Bounds<Pixels>, end: Pixels, look: &Look, edge: f32, window: &mut Window) {
    let paint = look.paint.lit(look.hover);
    let filled = Bounds::from_corners(row.origin, point(end, row.bottom()));
    let round = radius(row);
    let seam = row.left() + row.size.width * MIDDLE;
    let parts = [
        (Bounds::from_corners(row.origin, point(seam, row.bottom())), [paint.dark, paint.middle], [round, 0.0]),
        (Bounds::from_corners(point(seam, row.top()), row.bottom_right()), [paint.middle, paint.light], [0.0, round]),
    ];
    window.with_content_mask(Some(ContentMask::new(filled)), |window| {
        for (place, [from, to], [left, right]) in parts {
            let ground =
                linear_gradient(90.0, linear_color_stop(faint(from, look.seen), 0.0), linear_color_stop(faint(to, look.seen), 1.0));
            let corners = Corners { top_left: px(left), bottom_left: px(left), top_right: px(right), bottom_right: px(right) };
            window.paint_quad(fill(place, ground).corner_radii(corners));
        }
    });
    let slice =
        Bounds::from_corners(point((end - px(EDGE)).max(row.left()), row.top()), point(end.max(row.left() + px(EDGE)), row.bottom()));
    window.with_content_mask(Some(ContentMask::new(slice)), |window| {
        window.paint_quad(fill(row, faint(look.paint.edge, edge * look.seen)).corner_radii(px(round)));
    });
}

fn bar(x: f32, [wide, high]: [f32; 2], row: Bounds<Pixels>, color: Hsla, window: &mut Window) {
    let place = Bounds::new(point(px(x - wide / 2.0), row.center().y - px(high / 2.0)), size(px(wide), px(high)));
    window.paint_quad(fill(place, color).corner_radii(px(wide / 2.0)));
}

pub(super) fn row(own: Entity<Hand>, words: Words, look: Look) -> impl IntoElement {
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds, hitbox, window, cx| {
            let place = draw(bounds, &words, &look, window, cx);
            own.update(cx, |own, _| own.was_drawn = true);
            if look.seen < 1.0 {
                return;
            }
            let mouse = window.mouse_position();
            let state = own.read(cx);
            let was_over = state.hover.target() > 0.5;
            let (is_pulled, is_down) = (state.is_pulled(), state.is_down());
            // A key takes the mouse off everything until it moves again.
            let stays = was_over && window.last_input_was_keyboard() && bounds.contains(&mouse);
            let is_over = hitbox.is_hovered(window) || stays;
            let types = is_over && !is_down && f32::from(mouse.x) >= place.value;
            if !state.points(is_over || is_down, types) {
                let own = own.clone();
                window.defer(cx, move |window, cx| hand::point_at(&own, is_over || is_down, types, window, cx));
            }
            if is_pulled {
                window.set_window_cursor_style(CursorStyle::ResizeLeftRight);
            } else {
                window.set_cursor_style(if types { CursorStyle::IBeam } else { CursorStyle::ResizeLeftRight }, &hitbox);
            }
            let (presses, pulls, lifts, leaves) = (own.clone(), own.clone(), own.clone(), own);
            let touched = hitbox.clone();
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                let is_over = touched.is_hovered(window);
                if phase == DispatchPhase::Capture {
                    hand::pressed_anywhere(&presses, is_over, window, cx);
                } else if event.button == MouseButton::Left && is_over {
                    cx.stop_propagation();
                    hand::down(&presses, place, event.position, event.click_count, window, cx);
                }
            });
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture {
                    return;
                }
                if pulls.read(cx).is_down() {
                    let is_held = event.pressed_button == Some(MouseButton::Left);
                    return hand::moved(&pulls, place, event.position, is_held, window, cx);
                }
                let is_over = hitbox.is_hovered(window);
                let types = is_over && f32::from(event.position.x) >= place.value;
                hand::point_at(&pulls, is_over, types, window, cx);
            });
            window.on_mouse_event(move |_: &MouseExitEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture && !leaves.read(cx).is_down() {
                    hand::point_at(&leaves, false, false, window, cx);
                }
            });
            window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                    hand::up(&lifts, place, event.position, window, cx);
                }
            });
        },
    )
    .size_full()
}

fn draw(bounds: Bounds<Pixels>, words_: &Words, look: &Look, window: &mut Window, cx: &mut App) -> Place {
    let mut row = bounds;
    row.size.width += px(look.stretch.abs());
    if look.stretch < 0.0 {
        row.origin.x += px(look.stretch);
    }
    let (left, right) = (f32::from(row.left()), f32::from(row.right()));
    let ink = fg().opacity(look.seen);
    let (first, last) = match words_ {
        Words::None => (None, None),
        Words::Value(name) => {
            let value = words(look.value.clone(), ink, None, window);
            let room = right - left - 2.0 * PAD - f32::from(value.width()) - 10.0;
            (Some(words(name.clone(), ink, Some(room), window)), Some(value))
        }
        Words::Ends(first, last) => (Some(words(first.clone(), ink, None, window)), Some(words(last.clone(), ink, None, window))),
    };
    let wide = |line: &Option<ShapedLine>| line.as_ref().map(|line| f32::from(line.width()));
    let name = wide(&first).map(|wide| [left + PAD - 3.0, left + PAD + wide + 3.0]);
    let value = wide(&last).map(|wide| [right - PAD - wide - 3.0, right - PAD + 3.0]);
    let hidden = |x: f32| [name, value].into_iter().flatten().map(|[from, to]| under(x, from, to)).fold(0.0, f32::max);

    plate(row, look.hover, look.seen, window);
    let end = left + (right - left) * look.share;
    paint(row, px(end), look, lerp(0.95, 0.2, hidden(end - EDGE / 2.0)), window);
    if look.hover > 0.0 {
        for i in 1..look.marks {
            let x = left + (right - left) * i as f32 / look.marks as f32;
            // The grip has the place to itself.
            let much = (1.0 - hidden(x)) * smoothstep(4.0, 14.0, (x - end).abs());
            bar(x, MARK, row, fg().opacity(0.26 * look.hover * much), window);
        }
        let x = (end - EDGE - 4.0 - GRIP / 2.0).max(left + 5.0 + GRIP / 2.0);
        let much = lerp(0.65, 1.0, look.grab) * look.hover * lerp(1.0, 0.12, hidden(x));
        bar(x, [GRIP, f32::from(row.size.height) - 2.0 * OVER], row, fg().opacity(much), window);
    }
    if let (Words::Value(_), Some(wide)) = (words_, wide(&last)) {
        well(row, wide + 2.0 * (PAD - WELL), if look.is_typing { 0.0 } else { look.types }, window);
    }
    if let Some(line) = &first {
        write(line, row.left() + px(PAD), row, window, cx);
    }
    if let Some(line) = last.as_ref().filter(|_| !look.is_typing) {
        write(line, row.right() - px(PAD) - line.width(), row, window, cx);
    }
    let (own_left, own_right) = (f32::from(bounds.left()), f32::from(bounds.right()));
    let around = |wide: Option<f32>| wide.map_or(0.0, |wide| (wide + 2.0 * PAD - 3.0).max(VALUE));
    let is_ends = matches!(words_, Words::Ends(..));
    Place {
        row: bounds,
        value: if matches!(words_, Words::Value(_)) { own_right - around(wide(&last)) } else { f32::MAX },
        ends: is_ends.then(|| (own_left + around(wide(&first)), own_right - around(wide(&last)))),
    }
}
