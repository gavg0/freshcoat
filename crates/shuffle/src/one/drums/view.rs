use std::time::Duration;

use freshcoat_film::{Grab, grab};
use freshcoat_kit::ShuffleText;
use freshcoat_model::paint_of;
use freshcoat_ui::{Icon, Paint, Phase, SANS, fg, flowing, ground, icon, motion::smoothstep, poster, r, slider};
use gpui::{
    Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, ScrollDelta, ScrollEvent, SharedString,
    StatefulInteractiveElement, Styled, TouchPhase, Window, div, prelude::FluentBuilder, px,
};

use super::{
    Hand,
    drum::{Seen, TILE},
    parts::Item,
    tiles::STREAK,
};
use crate::{
    Held, Picker,
    flow::{first_fit, line, tells},
    one::{
        ShufflePage,
        leaf::Room,
        swipe::{Fingers, PAUSE},
    },
    paint::{bands, sheet, side_shade},
    touch::plate,
};

/// At 1440 × 900 points: how far the panel reaches, where the drums' middles are, and where everything stands.
pub const PANEL: f32 = 716.0;
const DRUMS: [f32; 3] = [162.0, 378.0, 594.0];
const AXIS: f32 = 436.0;
const HEADING: f32 = 88.0;
const HOLD: f32 = 792.0;
const FOOT: f32 = 844.0;
const TITLES: [&str; 3] = ["Shape", "Effect", "Colours"];

/// The panel's own unit: it has to fit into every window, where other things only get so small.
pub fn unit(room: Room) -> f32 {
    (room.width / 1440.0).min(room.height / 900.0).min(1.3)
}

impl ShufflePage {
    pub(in crate::one) fn drum_unit(&self) -> f32 {
        unit(self.room)
    }

    pub(in crate::one) fn drum_panel(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let open = self.drums.open.at();
        if open <= 0.0 {
            return None;
        }
        let unit = self.drum_unit();
        // The panel keeps to the window's middle where that is higher than it needs.
        let top = (self.room.height - 900.0 * unit) / 2.0;
        let seen = |order: usize| smoothstep(0.12 * order as f32, 0.7 + 0.1 * order as f32, open);
        let columns: Vec<Div> = (0..3)
            .map(|order| {
                let seen = seen(order);
                let column = div().absolute().inset_0().left(px(-70.0 * unit * (1.0 - seen))).opacity(seen);
                column.child(self.drum(order, unit, cx)).child(heading(order, unit)).child(self.hold(order, unit, cx))
            })
            .collect();
        let foot = div().opacity(seen(2)).child(self.panel_foot(unit, window, cx));
        let shade = div().absolute().left_0().top_0().bottom_0().w(px((PANEL + 220.0) * unit)).opacity(open.min(1.0));
        let area = div().absolute().left_0().top(px(top)).w(px(PANEL * unit)).h(px(900.0 * unit)).children(columns).child(foot);
        Some(div().absolute().inset_0().child(shade.child(side_shade(0.9))).child(area))
    }

    fn drum(&self, order: usize, unit: f32, cx: &mut Context<Self>) -> Div {
        let drum = &self.drums.drums[order];
        let blur = drum.blur();
        let tiles = self.drums.tiles.read(cx);
        let high = 330.0 * unit;
        let middle = [(TILE[0] / 2.0 + 10.0) * unit, high];
        let faces = drum.seen(unit).into_iter().map(|seen| {
            let item = &self.drums.items[order][seen.index];
            face(item, tiles.get(order, seen.index), seen, blur, self.drums.glow(order, seen.index), middle, unit)
        });
        let faces: Vec<_> = faces.collect();
        let axis = self.axis();
        let turns = {
            let own = cx.entity();
            grab(move |grab, _, cx| {
                own.update(cx, |own, cx| match grab {
                    Grab::Down(at) => {
                        own.pressed = Some(order);
                        own.turn_drum(order, Hand::Press(f32::from(at.y)), cx);
                    }
                    Grab::Move(at) => own.turn_drum_held(order, Hand::Drag(f32::from(at.y)), cx),
                    Grab::Up(at) => own.turn_drum_held(order, Hand::Release(f32::from(at.y) - axis), cx),
                })
            })
        };
        let is_held = drum.is_held();
        div()
            .absolute()
            .left(px(DRUMS[order] * unit - middle[0]))
            .top(px(AXIS * unit - high))
            .w(px(middle[0] * 2.0))
            .h(px(high * 2.0))
            .children(faces)
            .child(
                turns
                    .id(("drum", order))
                    .occlude()
                    .map(|el| if is_held { el.cursor_grabbing() } else { el.cursor_grab() })
                    .on_mouse_move(cx.listener(move |own, event: &gpui::MouseMoveEvent, _, cx| {
                        own.drums.over = Some((order, f32::from(event.position.y) - axis));
                        cx.notify();
                    }))
                    .on_hover(cx.listener(move |own, is_over: &bool, _, cx| {
                        // The next drum may have it already.
                        if !is_over && own.drums.over.take_if(|(whose, _)| *whose == order).is_some() {
                            cx.notify();
                        }
                    }))
                    .on_scroll(cx.listener(move |own, event: &ScrollEvent, _, cx| own.scroll_drum(order, event, cx))),
            )
    }

    /// The drums' middle, from the window's upper edge.
    fn axis(&self) -> f32 {
        let unit = self.drum_unit();
        (self.room.height - 900.0 * unit) / 2.0 + AXIS * unit
    }

    /// A hand that moves or lets go somewhere is heard by every drum, but only one of them was pressed.
    fn turn_drum_held(&mut self, order: usize, hand: Hand, cx: &mut Context<Self>) {
        let is_release = matches!(hand, Hand::Release(_));
        let is_pressed = if is_release { self.pressed.take_if(|whose| *whose == order).is_some() } else { self.pressed == Some(order) };
        if is_pressed {
            self.turn_drum(order, hand, cx);
        }
    }

    fn scroll_drum(&mut self, order: usize, event: &ScrollEvent, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let hand = match event.delta {
            ScrollDelta::Lines(lines) => Hand::Wheel(lines.y * 40.0),
            ScrollDelta::Pixels(points) => {
                let fingers = match event.touch_phase {
                    TouchPhase::Started => Fingers::Down,
                    TouchPhase::Moved => Fingers::Move,
                    TouchPhase::Ended | TouchPhase::Cancelled => Fingers::Up,
                };
                Hand::Scroll(fingers, [points.x.into(), points.y.into()])
            }
        };
        self.turn_drum(order, hand, cx);
        self.pauses[1] = self.drums.is_held().then(|| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_secs_f64(PAUSE)).await;
                this.update(cx, |own, cx| own.turn_drum(order, Hand::Pause, cx)).ok();
            })
        });
    }

    fn hold(&self, order: usize, unit: f32, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let count = self.around.wall.read(cx).held(Held::ALL[order]);
        let label: SharedString = match count {
            0 => "Hold".into(),
            1 => "Held".into(),
            many => format!("{many} held").into(),
        };
        let own = cx.weak_entity();
        let button = plate(("hold", order), move |ink, _| {
            let sign = icon(if count > 0 { Icon::Lock } else { Icon::LockOpen }, 15.0).text_color(ink);
            div().flex().items_center().gap(r(9.0)).child(sign).child(line("held", label.clone()))
        });
        let button = button
            .height((40.0 * unit).max(30.0))
            .pad((17.0 * unit).max(11.0))
            .on(count > 0)
            .tip(if count > 0 { "Let it change again" } else { "Space only turns the others" })
            .on_click(move |_, cx| drop(own.update(cx, |own, cx| own.hold_part(order, cx))));
        centred(DRUMS[order], HOLD, unit).child(div().occlude().child(button))
    }

    /// How wild, and quietly what the drums can't do.
    fn panel_foot(&self, unit: f32, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let paint = self.around.wall.read(cx).one().map_or_else(Paint::quiet, |one| paint_of(&one.recipe, None));
        let paint = flowing("drums-paint", paint, false, window, cx);
        let wall = self.around.wall.read(cx);
        let wild = wall.options.wild;
        let text: SharedString = match &wall.options.text {
            ShuffleText::Off => "None".into(),
            ShuffleText::Some => "Some".into(),
            ShuffleText::Words(words) if words.trim().is_empty() => "Own words".into(),
            ShuffleText::Words(words) => words.replace('\n', " ").into(),
        };
        let effects: SharedString = match wall.options.effects.as_deref() {
            None => "Any".into(),
            Some([]) => "Nothing".into(),
            Some([one]) => one.title().into(),
            Some(many) => format!("{} of them", many.len()).into(),
        };
        let (picker, like) = (wall.picker, wall.like.clone());
        let around = self.around.clone();
        let small = unit < 0.8;
        let chip_high = if small { 30.0 } else { 36.0 };
        let changes = around.clone();
        let row = slider("wild", wild, 0.0..=1.0).ends("Calm", "Wild").paint(paint).standard(0.4).at_once().high(chip_high);
        let row = row.on_change(move |wild, phase, _, cx| {
            if phase == Phase::Done {
                changes.go(cx, |wall, _| wall.change(|options| options.wild = wild));
            }
        });
        // It stands under the first drum.
        let slider_wide = (TILE[0] * unit).max(132.0);
        let slider = div().occlude().flex_none().w(px(slider_wide)).child(row);
        let places = self.places.clone();
        let chip = move |id: Picker, title: &'static str, value: SharedString, has_value: bool| {
            let around = around.clone();
            let chip = plate(title, move |_, _| {
                let value = has_value.then(|| div().max_w(r(96.0)).truncate().child(value.clone()));
                div().flex().gap(r(7.0)).child(div().opacity(0.72).child(title)).children(value)
            });
            let chip = chip.height(chip_high).pad(if small { 9.0 } else { 13.0 }).on(picker == Some(id));
            let chip = chip.on_click(move |_, cx| around.go(cx, |wall, _| wall.turn(id)));
            div().relative().flex_none().child(chip).child(tells(places.chip(id)))
        };
        let own = self.around.clone();
        let takes = move |is_short: bool| {
            let (own, like) = (own.clone(), like.clone());
            let label: SharedString = match &like {
                Some(like) if !is_short => format!("Like {}", like.name).into(),
                Some(_) => "Like this".into(),
                None if is_short => "Like this".into(),
                None => "More like this".into(),
            };
            let is_on = like.is_some();
            let chip = plate("like", move |ink, _| {
                let cross = is_on.then(|| icon(Icon::Xmark, 11.0).text_color(ink.opacity(0.7)));
                div().flex().items_center().gap(r(8.0)).child(div().max_w(r(150.0)).truncate().child(label.clone())).children(cross)
            });
            let tip = if is_on { "Back to anything" } else { "The next ones are takes on this picture" };
            chip.height(chip_high).pad(if small { 9.0 } else { 13.0 }).on(is_on).tip(tip).on_click(move |_, cx| {
                own.go(cx, |wall, _| match wall.one().cloned().filter(|_| wall.like.is_none()) {
                    Some(one) => wall.more_like(&one),
                    None => wall.stop_like(),
                })
            })
        };
        let chips = first_fit((PANEL - 64.0 - 24.0) * unit - slider_wide, 3, move |fit| {
            let row = div().occlude().flex().flex_none().gap(px(if small { 6.0 } else { 8.0 }));
            row.child(chip(Picker::Effects, "Effects", effects.clone(), fit == 0))
                .child(chip(Picker::Text, "Text", text.clone(), fit < 2))
                .child(takes(fit > 0))
                .into_any_element()
        });
        div()
            .absolute()
            .left(px(64.0 * unit))
            .right(px(24.0 * unit))
            .top(px(FOOT * unit - 24.0 + tight(unit) * 80.0))
            .h(px(48.0))
            .flex()
            .items_center()
            .justify_between()
            .text_size(px(if small { 13.0 } else { 15.0 }))
            .font_family(SANS)
            .child(slider)
            .child(chips)
    }
}

/// Buttons only get so small, so in a small window the rows move apart a little.
fn tight(unit: f32) -> f32 {
    (0.8 - unit).max(0.0)
}

fn centred(x: f32, y: f32, unit: f32) -> Div {
    const WIDE: f32 = 220.0;
    let place = div().absolute().left(px((x - WIDE / 2.0) * unit)).w(px(WIDE * unit)).top(px(y * unit - 30.0)).h(px(60.0));
    place.flex().items_center().justify_center()
}

fn heading(order: usize, unit: f32) -> Div {
    centred(DRUMS[order], HEADING, unit).mt(px(tight(unit) * 24.0)).child(poster(TITLES[order], 27.0 * unit, 118.0))
}

fn face(item: &Item, tile: Option<&super::tiles::Tile>, seen: Seen, blur: f32, over: f32, middle: [f32; 2], unit: f32) -> Div {
    let radius = 14.0 * unit;
    let light = (seen.light + 0.16 * over).min(1.0);
    let at = |wide: f32, high: f32| {
        let place = div().absolute().left(px(middle[0] - wide / 2.0)).top(px(middle[1] + seen.down - high / 2.0));
        place.w(px(wide)).h(px(high))
    };
    let picture = match item {
        Item::Colors(colors, _) => Some(bands(vec![*colors], (radius, radius)).into_any_element()),
        _ => tile.and_then(|tile| tile.picture.clone()).map(|picture| sheet(picture, 1.0, radius)),
    };
    let chosen = smoothstep(0.42, 0.04, seen.off.abs()) * (1.0 - blur);
    let sharp = (blur < 1.0).then(|| {
        let ground = div().absolute().inset_0().rounded(px(radius)).bg(ground());
        let edge = div().absolute().inset(px(-3.0 * unit)).rounded(px(radius + 3.0 * unit)).border(px(3.0 * unit)).border_color(fg());
        let tag = div()
            .absolute()
            .left_0()
            .right_0()
            .bottom(px(14.0 * unit))
            .flex()
            .justify_center()
            .opacity(chosen)
            .child(tag(item.title(), unit));
        let face = div().absolute().inset_0().opacity(light).children(picture);
        at(seen.wide, seen.high)
            .opacity(smoothstep(1.0, 0.35, blur))
            .child(ground)
            .child(face)
            .child(edge.opacity(chosen))
            .when(chosen > 0.0, |el| el.child(tag))
    });
    let streak = tile.filter(|_| blur > 0.0).map(|tile| {
        let streak = sheet_stretched(tile.streak.clone());
        at(seen.wide, seen.high * STREAK).opacity(smoothstep(0.0, 0.35, blur) * light).child(streak)
    });
    div().children(streak).children(sharp)
}

fn sheet_stretched(image: std::sync::Arc<gpui::RenderImage>) -> impl IntoElement {
    let paint = gpui::canvas(
        |_, _, _| (),
        move |room, (), window, _| drop(window.paint_image(room, room, Default::default(), image.clone(), 0, false)),
    );
    paint.size_full()
}

fn tag(text: SharedString, unit: f32) -> Div {
    let size = (14.0 * unit).max(11.0);
    div()
        .flex()
        .items_center()
        .h(px(size * 2.1))
        .px(px(size * 0.86))
        .rounded(px(size * 0.6))
        .bg(ground().opacity(0.82))
        .font_family(SANS)
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(size))
        .line_height(px(size * 1.3))
        .whitespace_nowrap()
        .child(text)
}
