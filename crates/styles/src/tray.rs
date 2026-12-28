//! The collection at the bottom: its name, how often it changes, and its pictures in a row.

use std::collections::HashSet;

use freshcoat_kit::{Mode, PictureID, Recipe, Showing};
use freshcoat_model::{Detail, Route, ScreenText, every, picture};
use freshcoat_ui::{
    FADE, Field, FieldDid, Follow, HOVER, Icon, Item, Many, button, dot, fg, ground, icon, item, line_item, menu, mix, muted, picture_edge,
    poster, sans, text, theme::panel, tipped, touch, wire,
};
use freshcoat_wall::{PUT_ON, Words};
use gpui::{
    AnyElement, App, AppContext, Bounds, Context, Entity, HoverListenerMode, InteractiveElement, IntoElement, MouseButton, ParentElement,
    Pixels, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div, linear_color_stop, linear_gradient, point, px,
    size,
};

use crate::{
    fly::{Flight, To},
    page::StylesPage,
    sizes::{EDGE, Sizes},
    strips::even,
};

const GAP: f32 = 8.0;
/// Between what was in it and what is new.
const APART: f32 = 16.0;
/// More than these lie so close that nobody could tell them apart.
const MOST: usize = 80;
const RADIUS: f32 = 10.0;

/// The name while somebody types it.
pub(crate) struct Naming {
    field: Entity<Field>,
    _heard: Subscription,
}

pub(crate) struct Tray {
    x: Many<PictureID>,
    seen: Many<PictureID>,
    hover: Many<PictureID>,
    /// How much of the row's placeholders is seen, one by one.
    places: Vec<Follow>,
    apart: Follow,
    /// What was in it in the last frame. One that isn't any more fades where it was.
    last: Vec<(PictureID, Recipe)>,
    leaving: Vec<(PictureID, Recipe)>,
    over: Option<PictureID>,
    flying: HashSet<PictureID>,
}

impl Default for Tray {
    fn default() -> Self {
        Self {
            x: Many::new(even(0.3)),
            seen: Many::new(FADE),
            hover: Many::new(HOVER),
            places: (0..5).map(|_| Follow::new(1.0, FADE)).collect(),
            apart: Follow::new(0.0, even(0.3)),
            last: Vec::new(),
            leaving: Vec::new(),
            over: None,
            flying: HashSet::new(),
        }
    }
}

fn apart(count: usize, old: usize) -> f32 {
    if old > 0 && old < count { APART } else { 0.0 }
}

/// Where each picture of the row begins. Too many of them lie over each other like the strips, and the one under the pointer
/// opens. `old`: so many were in it before, and the new ones stand apart from them.
fn places(count: usize, old: usize, room: f32, wide: f32, over: Option<usize>) -> Vec<f32> {
    let apart = apart(count, old);
    let shift = |at: usize| if at >= old { apart } else { 0.0 };
    let all = count as f32 * wide + count.saturating_sub(1) as f32 * GAP + apart;
    if all <= room || count < 3 {
        return (0..count).map(|at| at as f32 * (wide + GAP) + shift(at)).collect();
    }
    let steps = (count - 1) as f32;
    let step = (room - wide) / steps;
    // The last one is open anyway.
    let open = over.filter(|over| over + 1 < count).map(|over| (over, wide + 4.0)).filter(|(_, open)| *open > step);
    let others = open.map_or(step, |(_, open)| (room - wide - open) / (steps - 1.0).max(1.0));
    let mut x = 0.0;
    (0..count)
        .map(|at| {
            let own = x;
            x += if open.is_some_and(|(over, _)| over == at) { wide + 4.0 } else { others };
            own
        })
        .collect()
}

/// Which one is at `x`, by where they rest: what the pointer is on doesn't slip away from under it.
fn at(x: f32, rest: &[f32], wide: f32) -> Option<usize> {
    let own = rest.iter().rposition(|from| *from <= x)?;
    (x < rest[own] + wide).then_some(own)
}

impl StylesPage {
    fn tray_top(&self) -> f32 {
        self.sizes.height - EDGE - self.sizes.tray + (self.sizes.tray + 40.0) * (1.0 - self.stage.at())
    }

    /// The row's left edge and its width.
    fn row(&self) -> (f32, f32) {
        let Sizes { side, pad, width, .. } = self.sizes;
        let left = side - 8.0 + pad + 6.0 + self.sizes.name_room() + 18.0;
        let button = 96.0;
        (left, width - side + 8.0 - pad - 4.0 - button - 18.0 - left)
    }

    pub(crate) fn thumb_place(&self, id: &str) -> Bounds<Pixels> {
        let x = self.row().0 + self.tray.x.at(&id.to_owned()).unwrap_or_default();
        Bounds::new(point(px(x), px(self.tray_top() + self.sizes.pad)), size(px(self.sizes.thumb.0), px(self.sizes.thumb.1)))
    }

    pub(crate) fn tray(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t = self.stage.at();
        if t == 0.0 {
            return Vec::new();
        }
        let sizes = self.sizes;
        // The wall runs out under it.
        let (all, fade) = (sizes.tray + EDGE, sizes.gap + 14.0);
        let edge = linear_gradient(0.0, linear_color_stop(ground(), 0.0), linear_color_stop(ground().opacity(0.0), 1.0));
        let foot = div().absolute().left_0().right_0().bottom_0().h(px(all + fade)).opacity(t);
        let foot = foot
            .child(div().absolute().left_0().right_0().bottom_0().h(px(all)).bg(ground()))
            .child(div().absolute().left_0().right_0().bottom(px(all)).h(px(fade)).bg(edge));

        let row = self.thumbs(window, cx);
        let who = div()
            .w(px(sizes.name_room() + 6.0))
            .pl(px(6.0))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(if sizes.is_small { 5.0 } else { 8.0 }))
            .child(self.name(window, cx))
            .child(self.say(window, cx));
        let own = div()
            .id("tray")
            .absolute()
            .left(px(sizes.side - 8.0))
            .right(px(sizes.side - 8.0))
            .top(px(self.tray_top()))
            .h(px(sizes.tray))
            .p(px(sizes.pad))
            .rounded(px(20.0))
            .bg(panel().opacity(0.97))
            .border_1()
            .border_color(fg().opacity(0.12))
            .occlude()
            .flex()
            .items_center()
            .gap(px(18.0))
            .child(who)
            .child(row)
            .child(div().flex_1().ml(px(-18.0)))
            .child(div().flex_none().pr(px(4.0)).child(self.act(cx)));
        vec![foot.into_any_element(), own.into_any_element()]
    }

    // Its name --------------------------------------------------------------------------------------------------------

    fn name(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (sizes, room) = (self.sizes, self.sizes.name_room() - 6.0);
        let size = if sizes.is_small { 17.0 } else { 23.0 };
        if let Some(naming) = &self.naming {
            let plate = div().absolute().top(px(-6.0)).bottom(px(-5.0)).left(px(-8.0)).right_0().rounded(px(9.0)).bg(fg().opacity(0.1));
            return div().relative().w_full().child(plate).child(naming.field.clone()).into_any_element();
        }
        let named = self.keeping.collection.as_ref().and_then(|id| self.model.read(cx).collection(id)).map(|own| own.name.clone());
        let Some(name) = named else {
            return poster("New collection", size, 125.0).fit(room).color(fg().opacity(0.5)).into_any_element();
        };
        let (own, now) = touch("tray-name", false, false, window, cx);
        let plate = div().absolute().top(px(-6.0)).bottom(px(-5.0)).left(px(-8.0)).right_0().rounded(px(9.0));
        let el = div()
            .id("tray-name")
            .relative()
            .w_full()
            .child(plate.bg(fg().opacity(0.07 * now.hover + 0.04 * now.press)))
            .child(poster(name.clone(), size, 125.0).fit(room));
        let el = wire(el, &own, false).on_click(cx.listener(move |own, _, window, cx| own.rename(&name, window, cx)));
        tipped(el, "Click to rename").into_any_element()
    }

    fn rename(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let size = if self.sizes.is_small { 17.0 } else { 23.0 };
        let field = cx.new(|cx| Field::new(name.to_owned(), window, cx).poster(size, 125.0).fit(self.sizes.name_room() - 6.0));
        field.update(cx, |field, cx| field.take(window, cx));
        let heard = cx.subscribe_in(&field, window, |own, _, event: &FieldDid, window, cx| {
            let FieldDid::Change(_) = event else {
                if let FieldDid::Done(name) = event {
                    let model = own.model.clone();
                    own.keeping.rename(name, &model, cx);
                }
                own.naming = None;
                window.focus(&own.focus, cx);
                return cx.notify();
            };
        });
        self.naming = Some(Naming { field, _heard: heard });
        cx.notify();
    }

    // What it does ----------------------------------------------------------------------------------------------------

    fn is_on(&self, cx: &App) -> bool {
        let id = self.keeping.collection.clone();
        id.is_some_and(|id| self.model.read(cx).is_showing(&Showing::Collection(id)))
    }

    /// "On your desktop, next at 17:27"
    fn on_desktop(&self, cx: &App) -> String {
        let model = self.model.read(cx);
        let Some(showing) = self.keeping.collection.clone().map(Showing::Collection) else { return String::new() };
        let place = match Words::on_now(&showing, model.state(), model.displays()) {
            Some(place) if place != "On now" => place,
            _ => "On your desktop".to_owned(),
        };
        let all = model.displays().iter().map(|display| display.id.as_str());
        let running = all.filter_map(|display| model.running(Some(display))).find(|running| running.showing == showing);
        let next = running.and_then(|running| model.now_of(running)?.until).filter(|_| !self.sizes.is_small);
        match next {
            Some(next) => format!("{place}, next {}", ScreenText::time(next, model.now(), model.zone())),
            None => place,
        }
    }

    fn say(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let count = self.keeping.count();
        let line = || sans(text::LABEL).h(px(20.0)).flex().items_center().gap(px(7.0)).whitespace_nowrap().text_color(muted());
        if count == 0 {
            let words = if self.sizes.is_small { "Click a picture to add it" } else { "Click the pictures you like, they land here" };
            return line().child(words).into_any_element();
        }
        if self.is_on(cx) {
            return line().child(dot(8.0)).child(div().min_w_0().truncate().child(self.on_desktop(cx))).into_any_element();
        }
        let fresh = self.keeping.pictures(self.model.read(cx)).iter().filter(|own| self.keeping.is_new_here(&own.id)).count();
        let words =
            if self.keeping.has_old() && fresh > 0 { format!("{}, {fresh} new", Words::pictures(count)) } else { Words::pictures(count) };
        if self.sizes.is_small && fresh > 0 {
            return line().child(words).into_any_element();
        }
        line().gap_0().child(format!("{words},")).child(self.rhythm(window, cx)).into_any_element()
    }

    /// How often it changes, with the usual ones to choose from.
    fn rhythm(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let model = self.model.read(cx);
        let Some(own) = self.keeping.collection.as_ref().and_then(|id| model.collection(id)) else { return div().into_any_element() };
        let (id, mode, minutes) = (own.id.clone(), own.mode, own.interval.minutes);
        let said = match own.mode {
            Mode::Interval => every(&own.interval),
            Mode::Sun => "with the sun".to_owned(),
            Mode::Single => "one stays up".to_owned(),
        };
        let (own, now) = touch("every", false, false, window, cx);
        let model = self.model.clone();
        let items = move |_: &mut Window, _: &mut App| -> Vec<Item> {
            let step = |words: &'static str, to: i64| {
                let (model, id) = (model.clone(), id.clone());
                item(words)
                    .checked(mode == Mode::Interval && minutes == to)
                    .on_pick(move |_, cx| model.update(cx, |model, cx| model.adjust_rhythm(&id, to, cx)))
            };
            let (sun, own) = (model.clone(), id.clone());
            let sun = item("With the sun").checked(mode == Mode::Sun).on_pick(move |_, cx| {
                sun.update(cx, |model, cx| _ = model.adjust_mode(&Showing::Collection(own.clone()), Mode::Sun, cx));
            });
            let steps = [("Every 30 minutes", 30), ("Every hour", 60), ("Every 2 hours", 120), ("Every day", 1440)];
            steps.into_iter().map(|(words, to)| step(words, to)).chain([line_item(), sun]).collect()
        };
        let trigger = move |is_open: bool| {
            let much = if is_open { 1.0 } else { now.hover };
            let el = div()
                .id("every")
                .h(px(24.0))
                .px(px(5.0))
                .flex()
                .items_center()
                .gap(px(3.0))
                .rounded(px(7.0))
                .bg(fg().opacity(0.13 * much))
                .text_color(fg())
                .child(said)
                .child(icon(Icon::ChevronDown, 13.0).text_color(fg().opacity(0.7)));
            wire(el, &own, false)
        };
        menu("every-menu", trigger).items(items).into_any_element()
    }

    /// On the desktop with it, or to its page once it is there.
    fn act(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(id) = self.keeping.collection.clone().filter(|_| !self.keeping.is_empty()) else {
            return button("put-on", PUT_ON).main().disabled(true).into_any_element();
        };
        if self.is_on(cx) {
            return button("open-it", "Open it").main().on_click(cx.listener(move |own, _, _, cx| own.open_it(&id, cx))).into_any_element();
        }
        let model = self.model.read(cx);
        let showing = Showing::Collection(id);
        if !(model.state().separate && model.displays().len() > 1) {
            let put = cx.listener(move |own, _, _, cx| own.model.update(cx, |model, cx| _ = model.put_on(showing.clone(), None, cx)));
            return button("put-on", PUT_ON).main().on_click(put).into_any_element();
        }
        let model = self.model.clone();
        let rows = move |_: &mut Window, cx: &mut App| {
            let row = |words: SharedString, on: Option<String>| {
                let (model, showing) = (model.clone(), showing.clone());
                item(words).on_pick(move |_, cx| model.update(cx, |model, cx| _ = model.put_on(showing.clone(), on.as_deref(), cx)))
            };
            let displays = model.read(cx).displays().iter();
            let each: Vec<Item> = displays.map(|display| row(display.name.clone().into(), Some(display.id.clone()))).collect();
            each.into_iter().chain([line_item(), row("Every display".into(), None)]).collect()
        };
        menu("put-on-menu", |_| button("put-on", PUT_ON).main()).items(rows).into_any_element()
    }

    fn open_it(&mut self, id: &str, cx: &mut Context<Self>) {
        let route = Route::Collection(id.to_owned());
        self.navigator.update(cx, |navigator, cx| {
            // It came from there.
            let before = navigator.pages().iter().rev().nth(1).is_some_and(|page| page.route == route);
            if before { navigator.back(cx) } else { navigator.open(route, cx) }
        });
    }

    // Its pictures ----------------------------------------------------------------------------------------------------

    fn thumbs(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let (sizes, (left, room)) = (self.sizes, self.row());
        let (wide, high) = sizes.thumb;
        let all: Vec<(PictureID, Recipe)> = {
            let all = self.keeping.pictures(self.model.read(cx));
            let skipped = all.len().saturating_sub(MOST);
            all.into_iter().skip(skipped).map(|own| (own.id.clone(), own.recipe.clone())).collect()
        };
        let old = all.iter().filter(|(id, _)| !self.keeping.is_new_here(id)).count();
        let old = if self.keeping.has_old() { old } else { 0 };
        let flying: HashSet<PictureID> = self.flights.iter().filter_map(|flight| flight.thumb()).cloned().collect();
        let (tray, count) = (&mut self.tray, all.len());

        let gone: Vec<_> = tray.last.iter().filter(|(id, _)| all.iter().all(|(own, _)| own != id)).cloned().collect();
        for (id, recipe) in gone {
            tray.seen.leave(&id, 0.0);
            tray.leaving.push((id, recipe));
        }
        tray.last.clone_from(&all);
        let rest = places(count, old, room, wide, None);
        let over = self.over.row.then(|| at(f32::from(window.mouse_position().x) - left, &rest, wide)).flatten();
        let to = places(count, old, room, wide, over);
        for ((id, _), x) in all.iter().zip(&to) {
            tray.x.to(id.clone(), *x);
            match flying.contains(id) {
                true => tray.seen.snap(id.clone(), 0.0),
                // It has landed: the one that flew is gone in the same frame.
                false if tray.flying.contains(id) => tray.seen.snap(id.clone(), 1.0),
                false => tray.seen.enter(id.clone(), 0.0, 1.0),
            }
        }
        tray.flying = flying;
        tray.over = over.map(|at| all[at].0.clone());
        tray.hover.leave_others(tray.over.as_slice(), 0.0);
        if let Some(over) = tray.over.clone() {
            tray.hover.enter(over, 0.0, 1.0);
        }

        tray.apart.to(apart(count, old));
        let apart = tray.apart.now(window);
        let fits = (((room + GAP - apart) / (wide + GAP)) as usize).min(5);
        let mut drawn: Vec<AnyElement> = Vec::new();
        for (at, seen) in tray.places.iter_mut().enumerate() {
            seen.to(f32::from(at < fits && at >= count));
            let seen = seen.now(window);
            if seen > 0.0 {
                let own = div().absolute().left(px(at as f32 * (wide + GAP) + apart)).top_0().w(px(wide)).h(px(high)).rounded(px(RADIUS));
                drawn.push(own.border_2().border_dashed().border_color(fg().opacity(0.2)).opacity(seen).into_any_element());
            }
        }
        tray.leaving.retain(|(id, _)| tray.seen.is_leaving(id));
        let leaving: Vec<_> = tray.leaving.clone();
        for (id, recipe) in leaving.into_iter().chain(all) {
            drawn.push(self.thumb(&id, recipe, window, cx));
        }
        div()
            .id("row")
            .relative()
            .flex_none()
            .w(px(room))
            .h(px(high))
            .hover_listener_mode(HoverListenerMode::InputModalityIndependent)
            .on_hover(cx.listener(|own, on: &bool, _, cx| {
                own.over.row = *on;
                cx.notify();
            }))
            .on_mouse_move(cx.listener(|_, _, _, cx| cx.notify()))
            .children(drawn)
            .into_any_element()
    }

    fn thumb(&mut self, id: &PictureID, recipe: Recipe, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let (wide, high) = self.sizes.thumb;
        let tray = &mut self.tray;
        let x = tray.x.now(id, window).unwrap_or_default();
        let seen = tray.seen.now(id, window).unwrap_or_default();
        let hover = tray.hover.now(id, window).unwrap_or_default();
        // One that lies over another has an edge of the tray's colour.
        let edge =
            div().absolute().left(px(-3.0)).top(px(-3.0)).bottom(px(-3.0)).w(px(RADIUS + 13.0)).rounded_l(px(RADIUS + 3.0)).bg(panel());
        let own = picture(SharedString::from(format!("thumb/{id}")), &self.model, recipe, Detail::Small).once().radius(RADIUS);
        let sign = self.keeping.is_new_here(id).then(|| {
            div().absolute().left(px(7.0)).bottom(px(7.0)).size(px(8.0)).rounded_full().bg(fg()).shadow(freshcoat_ui::shadow(3.0, 0.0, 0.8))
        });
        let out = (hover > 0.0).then(|| {
            let gone = id.clone();
            let (light, mark) = (mix(ground().opacity(0.78), fg(), 0.0), icon(Icon::Xmark, 13.0));
            let el = div()
                .id(SharedString::from(format!("out/{id}")))
                .absolute()
                .right(px(5.0))
                .top(px(5.0))
                .size(px(24.0))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(light)
                .hover(|style| style.bg(ground()))
                .opacity(hover)
                .child(mark.text_color(fg()))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |own, _, _, cx| own.take_out(std::slice::from_ref(&gone), cx)));
            tipped(el, "Take it out")
        });
        div()
            .absolute()
            .left(px(x))
            .top_0()
            .w(px(wide))
            .h(px(high))
            .opacity(seen)
            .child(edge)
            .child(div().absolute().inset_0().rounded(px(RADIUS)).bg(panel()))
            .child(own)
            .child(picture_edge(RADIUS, 0.0))
            .children(sign)
            .children(out)
            .into_any_element()
    }
}

impl Flight {
    fn thumb(&self) -> Option<&PictureID> {
        match &self.to {
            To::Thumb(id) => Some(id),
            To::Strip(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_row_never_runs_out_of_its_room() {
        for (count, old) in [(1, 0), (4, 0), (9, 4), (60, 60), (80, 40), (80, 0)] {
            for over in [None, Some(0), Some(count / 2), Some(count - 1)] {
                let all = places(count, old, 900.0, 160.0, over);
                assert_eq!(all.len(), count);
                assert!(all[count - 1] + 160.0 <= 900.5 || count < 3, "{count}: {all:?}");
                assert!(all.windows(2).all(|pair| pair[1] > pair[0] + 1.0), "every one can be reached: {all:?}");
            }
        }
    }

    #[test]
    fn what_the_pointer_is_on_opens_in_a_full_row() {
        let rest = places(60, 0, 900.0, 160.0, None);
        for x in 0..900 {
            let Some(over) = at(x as f32, &rest, 160.0) else { continue };
            let open = places(60, 0, 900.0, 160.0, Some(over));
            let next = open.get(over + 1).copied().unwrap_or(900.0);
            assert!(over == 59 || next - open[over] > 160.0);
        }
    }

    #[test]
    fn new_ones_stand_apart_from_what_was_there() {
        let all = places(4, 2, 900.0, 100.0, None);
        assert_eq!(all, [0.0, 108.0, 232.0, 340.0]);
        assert_eq!(at(210.0, &all, 100.0), None);
    }
}
