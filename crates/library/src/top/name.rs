//! The name in poster type, what is said under it, and naming it anew right where it stands.

use freshcoat_kit::Showing;
use freshcoat_ui::{
    Field, FieldDid, Follow, HOVER, fg, poster,
    poster::{WIDE, poster_fit},
    sans, text_field, tip,
};
use freshcoat_wall::{
    Swap,
    parts::{dot, pt, text_width},
};
use gpui::{
    AnyElement, AppContext, Context, CursorStyle, Entity, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div, prelude::FluentBuilder, px,
};

use super::fade;
use crate::{
    layout::Layout,
    page::LibraryPage,
    shown::{Shown, State, What},
};

/// A name and its state, each fading over into the next.
pub(crate) struct Title {
    pub name: Swap<(String, bool)>,
    pub state: Swap<State>,
    /// How far down the state stands.
    down: Option<Follow>,
    over: Follow,
    over_from: Follow,
    naming: Option<Naming>,
}

struct Naming {
    whose: Showing,
    field: Entity<Field>,
    start: SharedString,
    shown: Follow,
    is_done: bool,
    _heard: Subscription,
}

impl Title {
    pub fn new(shown: &Shown) -> Self {
        Self {
            name: Swap::new((shown.title.clone(), shown.is_sentence)),
            state: Swap::new(shown.state.clone()),
            down: None,
            over: Follow::new(0.0, HOVER),
            over_from: Follow::new(0.0, HOVER),
            naming: None,
        }
    }
}

/// A name as it is set: its lines and how large.
#[derive(Clone, Debug, PartialEq)]
pub struct Lines {
    pub lines: Vec<String>,
    pub size: f32,
}

impl Lines {
    /// From one line to the next, in parts of the size.
    const PITCH: f32 = 0.98;
    /// Narrower than this it reads worse than on two lines, or smaller.
    const GOOD: f32 = 104.0;

    /// As large as it can be without getting narrow or being cut: on one line, or on up to `most` that break between words.
    pub fn of(text: &str, largest: f32, room: f32, most: usize) -> Self {
        let words: Vec<&str> = text.split_whitespace().collect();
        let width_of = |lines: &[String], size: f32| {
            let all = lines.iter().map(|line| poster_fit(line, size, WIDE, room));
            all.map(|(fitted, width)| if fitted < size { 0.0 } else { width }).fold(WIDE, f32::min)
        };
        let ways: Vec<Vec<String>> = (1..=most.min(words.len().max(1))).map(|count| broken(&words, count)).collect();
        let sizes = [1.0, 0.86, 0.72, 0.6].map(|part| (largest * part).round());
        for size in sizes {
            for good in [WIDE - 1.0, Self::GOOD] {
                if let Some(lines) = ways.iter().find(|lines| width_of(lines, size) >= good) {
                    return Self { lines: lines.clone(), size };
                }
            }
        }
        Self { lines: ways.into_iter().next_back().unwrap_or_default(), size: sizes[3] }
    }

    pub fn height(&self) -> f32 {
        self.size * (poster::HEIGHT + Self::PITCH * self.lines.len().saturating_sub(1) as f32)
    }
}

/// `count` lines of about the same length.
fn broken(words: &[&str], count: usize) -> Vec<String> {
    if count <= 1 || words.len() <= 1 {
        return vec![words.join(" ")];
    }
    let longest = |lines: &[String]| lines.iter().map(|line| line.chars().count()).max().unwrap_or(0);
    let ways = (1..=words.len() + 1 - count).map(|at| {
        let mut lines = vec![words[..at].join(" ")];
        lines.extend(broken(&words[at..], count - 1));
        lines
    });
    ways.min_by_key(|lines| longest(lines)).unwrap_or_default()
}

/// Between the two lines when the button stands beside one of them.
const BELOW: f32 = 6.0;

impl LibraryPage {
    /// The name and the lines under it.
    pub(super) fn words(&mut self, layout: &Layout, moves: bool, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.follow_name(layout, window, cx);
        let (room, largest) = (layout.words.width as f32, layout.name);
        // Without settings a sentence has their room as well.
        let whole = (layout.side + layout.width - layout.words.x) as f32;
        let whole = if self.top.known.rows(self.shown.what).is_empty() { whole } else { room };
        let set = |name: &str, is_sentence: bool| {
            let (size, most, room) = match (is_sentence, whole > room) {
                (true, true) => (largest * 0.86, 3, whole),
                (true, false) => (layout.sentence, 4, room),
                (false, _) => (largest, 2, room),
            };
            Lines::of(name, size, room, most)
        };
        let now = (self.shown.title.clone(), self.shown.is_sentence);
        let high = set(&now.0, now.1).height();
        let down = super::follow(&mut self.top.title.down, high.into(), moves, window) as f32;
        let title = &mut self.top.title;
        let naming = title.naming.as_ref().map_or(0.0, |naming| naming.shown.at());
        let over = title.over.now(window);
        let names = title.name.follow(&now, window);
        let states = title.state.follow(&self.shown.state, window);
        let can_name = self.renamed().is_some();

        let last = names.len().saturating_sub(1);
        let names: Vec<_> = names
            .into_iter()
            .enumerate()
            .map(|(at, ((name, is_sentence), shown))| {
                let set = set(&name, is_sentence);
                let lines = set.lines.iter().enumerate().map(|(at, line)| {
                    let place = div().absolute().left_0().top(px(at as f32 * set.size * Lines::PITCH));
                    place.child(poster(line.clone(), set.size, WIDE).fit(if is_sentence { whole } else { room }))
                });
                let much = shown * (1.0 - naming) * (1.0 - 0.18 * over);
                let own = div().absolute().left_0().top_0().w(px(room)).h(px(set.height())).opacity(much).children(lines);
                if at != last || !can_name || naming > 0.0 {
                    return own.into_any_element();
                }
                own.id("name")
                    .cursor(CursorStyle::IBeam)
                    .on_hover(cx.listener(|own, on: &bool, _, cx| {
                        own.top.title.over.to(f32::from(*on));
                        cx.notify();
                    }))
                    .tooltip(|_, cx| tip("Rename").view(cx))
                    .on_click(cx.listener(|own, _, _, cx| {
                        if let Some(whose) = own.renamed() {
                            own.wall.update(cx, |wall, cx| wall.rename(whose, cx));
                        }
                    }))
                    .into_any_element()
            })
            .collect();
        let field = self.top.title.naming.as_ref().map(|naming| {
            let line = div().absolute().left_0().right_0().bottom(px(-8.0)).h(px(2.0)).bg(fg().opacity(0.6));
            div()
                .absolute()
                .left_0()
                .top_0()
                .w(px(room))
                .opacity(naming.shown.at())
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(text_field(&naming.field))
                .child(line)
        });
        let size = if layout.is_wide { 20.0 } else { 17.0 };
        let over_from = self.top.title.over_from.now(window);
        let last = states.len().saturating_sub(1);
        let wide = if now.1 { whole } else { room };
        let states: Vec<_> = states
            .into_iter()
            .enumerate()
            .map(|(at, (state, shown))| self.state_lines(&state, (size, wide), (shown, at == last), over_from, window, cx))
            .collect();
        let state = &self.shown.state;
        let sign = if state.is_on || state.is_problem { 20.0 } else { 0.0 };
        let lines = |words: &str| ((text_width(words, size, FontWeight::MEDIUM, window) + sign) / f64::from(wide)).ceil().max(1.0);
        let count = lines(&state.line) + state.second.as_deref().map_or(0.0, lines);
        self.top.words_end = f64::from(high + size) + f64::from((size * 1.4).round()) * count + f64::from(BELOW);
        div()
            .absolute()
            .left(pt(layout.words.x))
            // Capitals begin where the display does.
            .top(pt(layout.display.y))
            .w(px(room))
            .h_0()
            .children(names)
            .children(field)
            .child(div().absolute().left_0().top(px(down + size)).w(px(wide)).children(states))
            .into_any_element()
    }

    /// The button stands beside the first line, or where there is no room for that beside the second one, which gives way.
    fn state_lines(
        &self,
        state: &State,
        (size, room): (f32, f32),
        (shown, is_live): (f32, bool),
        over: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let has_dot = state.is_on || state.is_problem;
        let high = (size * 1.4).round();
        let mut hold = self.hold_button(state.hold, is_live, cx);
        let taken =
            hold.as_ref().and(state.hold.title()).map_or(0.0, |title| text_width(title, 13.0, FontWeight::MEDIUM, window) + 26.0 + 14.0);
        let sign = if has_dot { 20.0 } else { 0.0 };
        let is_beside =
            text_width(&state.line, size, FontWeight::MEDIUM, window) + sign + taken <= f64::from(room) || state.second.is_none();
        let row = |what: gpui::Div, button: Option<freshcoat_ui::Button>| {
            // Higher than a line, it reaches over both edges and moves nothing.
            let button = button.map(|button| div().flex_none().h(px(high)).flex().items_center().child(button));
            div().flex().items_start().gap(px(14.0)).child(what).children(button)
        };
        // Broken over several lines, they are about as long as each other.
        let long = text_width(&state.line, size, FontWeight::MEDIUM, window) as f32;
        let even = if long > room { (long / (long / room).ceil() * 1.16).min(room) } else { room };
        let sign = has_dot.then(|| div().flex_none().h(px(high)).flex().items_center().child(dot(10.0)));
        let line = div()
            .min_w_0()
            .flex()
            .items_start()
            .gap(px(10.0))
            .children(sign)
            .child(div().min_w_0().max_w(px(even)).child(state.line.clone()));
        let line = row(line, if is_beside { hold.take() } else { None });
        let second = state.second.clone().map(|second| {
            let whole = state.light.as_ref().map(|light| format!("{second}, {light}"));
            let beside = if hold.is_some() { taken } else { 0.0 };
            let has_room = |words: &String| text_width(words, size, FontWeight::MEDIUM, window) + beside <= f64::from(room);
            let second = whole.filter(has_room).unwrap_or(second);
            let words = div().id("from").text_color(fg().opacity(if state.from.is_some() { 0.72 + 0.28 * over } else { 0.72 }));
            let words = if hold.is_some() { words.truncate() } else { words };
            let words = words.child(second).when_some(state.from.clone().filter(|_| is_live), |el, from| {
                el.cursor_pointer()
                    .on_hover(cx.listener(|own, on: &bool, _, cx| {
                        own.top.title.over_from.to(f32::from(*on));
                        cx.notify();
                    }))
                    .tooltip(|_, cx| tip("Open the collection").view(cx))
                    .on_click(cx.listener(move |own, _, _, cx| {
                        let from = from.clone();
                        own.wall.update(cx, |wall, cx| wall.open_collection(&from, cx));
                    }))
            });
            row(div().min_w_0().child(words), hold.take()).when(state.hold.title().is_some(), |el| el.mt(px(BELOW)))
        });
        sans(size)
            .absolute()
            .left_0()
            .top_0()
            .w_full()
            .line_height(px(high))
            .font_weight(FontWeight::MEDIUM)
            .text_color(fg().opacity(0.94))
            .opacity(shown)
            .child(line)
            .children(second)
            .into_any_element()
    }

    // Naming ----------------------------------------------------------------------------------------------------------

    /// What a click on the name renames: the picture that is up, or what is picked.
    pub(crate) fn renamed(&self) -> Option<Showing> {
        match self.shown.what {
            What::On => self.shown.picture().cloned().map(Showing::Picture).or_else(|| self.shown.showing.clone()),
            What::Picked => self.shown.showing.clone(),
            What::Nothing | What::Left => None,
        }
    }

    /// Somebody wants a name typed: here, when it is the one on top and its own tile can't be seen or doesn't exist.
    fn follow_name(&mut self, layout: &Layout, window: &mut Window, cx: &mut Context<Self>) {
        let wall = self.wall.read(cx);
        let wanted = wall.memory.renaming.clone().filter(|whose| Some(whose) == self.renamed().as_ref());
        let is_typing = self.top.title.naming.as_ref().is_some_and(|naming| !naming.is_done);
        if let Some(whose) = wanted.filter(|_| !is_typing) {
            let (size, room) = (layout.name * 0.86, layout.words.width as f32);
            cx.defer_in(window, move |own, window, cx| own.begin_name(whose, size, room, window, cx));
        }
        if let Some(naming) = &mut self.top.title.naming {
            naming.shown.now(window);
            if naming.is_done && !naming.shown.is_moving() {
                self.top.title.naming = None;
            }
        }
    }

    fn begin_name(&mut self, whose: Showing, size: f32, room: f32, window: &mut Window, cx: &mut Context<Self>) {
        // The wall would open a field of its own on the tile.
        self.wall.update(cx, |wall, _| wall.memory.renaming = None);
        let Some(name) = self.model.read(cx).title_of(&whose).map(|name| SharedString::from(name.to_owned())) else { return };
        let field = cx.new(|cx| Field::new(name.clone(), window, cx).poster(size, WIDE).fit(room));
        let heard = cx.subscribe_in(&field, window, |own, _, did: &FieldDid, window, cx| match did {
            FieldDid::Change(_) => cx.notify(),
            FieldDid::Done(text) => own.end_name(Some(text.clone()), window, cx),
            FieldDid::Cancel => own.end_name(None, window, cx),
        });
        field.update(cx, |field, cx| field.take(window, cx));
        let mut shown = fade(false);
        shown.to(1.0);
        self.top.title.naming = Some(Naming { whose, field, start: name, shown, is_done: false, _heard: heard });
        cx.notify();
    }

    fn end_name(&mut self, name: Option<SharedString>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(naming) = self.top.title.naming.as_mut().filter(|naming| !naming.is_done) else { return };
        naming.is_done = true;
        naming.shown.to(0.0);
        let (whose, start) = (naming.whose.clone(), naming.start.clone());
        if let Some(name) = name.filter(|name| *name != start) {
            self.change(cx, |model, cx| match &whose {
                Showing::Collection(id) => model.rename_collection(id, &name, cx),
                Showing::Picture(id) => model.rename_picture(id, &name, cx),
            });
        }
        self.wall.update(cx, |wall, cx| wall.take_keys(window, cx));
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_breaks_between_words_before_it_gets_small() {
        let one = Lines::of("Flow", 72.0, 440.0, 2);
        assert_eq!((one.lines.len(), one.size), (1, 72.0));
        let two = Lines::of("Sunset Coat", 72.0, 440.0, 2);
        assert_eq!((two.lines.clone(), two.size), (vec!["Sunset".to_owned(), "Coat".to_owned()], 72.0));
        assert!(two.height() > one.height() + 60.0);
        let long = Lines::of("Evenings with a name that is far too long for it", 72.0, 440.0, 2);
        assert_eq!(long.lines.len(), 2);
        assert!(long.size < 72.0 && long.size >= 43.0);
        assert_eq!(long.lines.join(" "), "Evenings with a name that is far too long for it");
    }

    #[test]
    fn every_name_fits_the_room() {
        let names =
            ["A", "Donaudampfschifffahrtsgesellschaftskapitän", "x y z", "", "The arch over the bay on the last warm evening of the year"];
        for name in names {
            for room in [290.0, 440.0, 1100.0] {
                let set = Lines::of(name, 72.0, room, 2);
                for line in &set.lines {
                    let (size, width) = poster_fit(line, set.size, WIDE, room);
                    assert!(freshcoat_ui::poster_width(line, size, width) <= room + 0.5, "{name} in {room}");
                }
            }
        }
    }

    #[test]
    fn lines_are_about_the_same_length() {
        assert_eq!(broken(&["a", "bbbb", "cc", "dd"], 2), ["a bbbb", "cc dd"]);
        assert_eq!(broken(&["one", "two", "three"], 3), ["one", "two", "three"]);
    }
}
