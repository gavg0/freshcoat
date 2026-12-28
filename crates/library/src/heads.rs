//! What the page itself puts between what hangs: headings, the filter, and the dashed places that make something new.

use freshcoat_kit::Rect;
use freshcoat_model::{Like, Route, WallpaperDrag};
use freshcoat_ui::{
    Follow, Icon, Item, SNAPPY, button, fg, ground, icon, item, line_item, menu, over, poster,
    poster::{BASELINE, WIDE},
    r, sans, squeeze, swatch,
    theme::hues,
    touch, wire,
};
use freshcoat_wall::{
    Filter, HUES, Only, Sight, Wall, hue_title, near,
    parts::{pt, text_width},
};
use gpui::{
    AnyElement, App, Context, DragMoveEvent, ExternalPaths, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement,
    RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::{
    page::LibraryPage,
    sections::{Mark, Plan, Shelves},
};

const ADD: &str = "Add photos or videos";
/// How wide the filters are at most.
const FILTERS: f64 = 420.0;

/// What is counted once for a library and a filter.
#[derive(Default)]
pub(crate) struct Heads {
    pub collections: usize,
    pub own: usize,
    pub pictures: String,
    pub fresh: String,
    pub no_pictures: Option<String>,
    /// Which colours have something to show.
    hues: [bool; 8],
    /// Pictures are held over the dashed place for a new collection.
    is_over_new: bool,
    new: Option<Follow>,
    add: Option<Follow>,
}

impl Heads {
    pub fn count(&mut self, wall: &Wall, shelves: &Shelves) {
        let (shelf, filter) = (&wall.shelf, &wall.memory.filter);
        self.collections = shelves.covers.len();
        self.own = shelves.count;
        self.pictures = shelves.pictures_note();
        self.fresh = shelves.fresh_note();
        self.no_pictures = shelves.no_pictures(filter);
        self.hues = HUES.map(|hue| filter.hue == Some(hue) || shelf.count(filter, |filter| filter.hue = Some(hue)) > 0);
    }
}

/// What the filter's button says.
fn said(filter: &Filter) -> String {
    let tone = filter.is_dark.map(|dark| if dark { "Dark" } else { "Bright" });
    let kind = filter.kind.map(|kind| kind.title());
    let loose = filter.is_loose.then_some("In no collection");
    let parts: Vec<&str> = [tone, kind, loose].into_iter().flatten().collect();
    if parts.is_empty() { "All of them".into() } else { parts.join(", ") }
}

impl LibraryPage {
    pub(crate) fn filter(&mut self, change: impl FnOnce(&mut Filter), cx: &mut Context<Self>) {
        self.wall.update(cx, |wall, cx| {
            let mut filter = wall.memory.filter.clone();
            change(&mut filter);
            filter.only = Only::Everything;
            wall.set_filter(filter, cx);
        });
        cx.notify();
    }

    /// Those that can be seen, to go into the wall's box. `moves`: the library changed, not only the window.
    pub(crate) fn marks(&mut self, plan: &Plan, moves: bool, sight: Sight, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (from, to) = near(-sight.at.1, sight.window.height - sight.at.1);
        let close = plan.marks.iter().filter(|(_, place)| place.max_y() >= from && place.min_y() <= to);
        let seen = self.marks.follow(close.map(|(mark, place)| (*mark, *place, ())).collect(), moves, window);
        seen.into_iter()
            .map(|one| {
                let inside = self.mark(one.key, one.at, one.index.is_some(), window, cx);
                let place = div().absolute().left(pt(one.at.x)).top(pt(one.at.y)).w(pt(one.at.width)).h(pt(one.at.height));
                place.opacity(one.shown).child(inside).into_any_element()
            })
            .collect()
    }

    fn mark(&mut self, mark: Mark, place: Rect, is_live: bool, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let is_narrow = self.room.0 < 1240.0;
        let size = if is_narrow { 32.0 } else { 38.0 };
        let count = |count: usize| if count == 0 { String::new() } else { count.to_string() };
        // The filter is about the first pictures there are.
        let has_own = self.heads.own > 0;
        match mark {
            Mark::Collections => head("Your collections", size, &count(self.heads.collections), (None, 0.0), place.width, window),
            Mark::Pictures => {
                // Without a picture the dashed place under it is the one to press.
                let right = has_own.then(|| {
                    let gap = px(if is_narrow { 14.0 } else { 24.0 });
                    let row = div().flex().flex_none().items_center().gap(gap).child(self.filters(is_narrow, cx));
                    row.child(self.add_button(is_narrow, is_live, cx)).into_any_element()
                });
                let taken = if is_narrow { FILTERS + 54.0 } else { FILTERS + 230.0 };
                head("Your pictures", size, &self.heads.pictures, (right, taken), place.width, window)
            }
            Mark::Freshcoat => {
                let filter = (!has_own).then(|| self.filters(is_narrow, cx));
                head("From Freshcoat", 26.0, &self.heads.fresh, (filter, FILTERS), place.width, window)
            }
            Mark::New => self.new_place(place, is_live, window, cx),
            Mark::Add => self.add_place(is_live, window, cx),
            Mark::NoCollections => calm("Pictures you put together take turns on your desktop.", None),
            Mark::NoPictures if !has_own => {
                let add = button("add files", ADD).small().on_click(cx.listener(move |own, _, _, cx| {
                    if is_live {
                        own.ask_for_files(cx);
                    }
                }));
                calm(self.heads.no_pictures.clone().unwrap_or_default(), Some(add.into_any_element()))
            }
            Mark::NoPictures => {
                let all = self.wall.read(cx).memory.filter.is_on().then(|| {
                    let all = button("everything", "Show everything").small();
                    all.on_click(cx.listener(|own, _, _, cx| own.filter(|filter| *filter = Filter::default(), cx))).into_any_element()
                });
                calm(self.heads.no_pictures.clone().unwrap_or_default(), all)
            }
        }
    }

    // Making something new --------------------------------------------------------------------------------------------

    /// With pictures chosen it is made of them. Without any there is a small choice first.
    fn new_place(&mut self, place: Rect, is_live: bool, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let is_over = self.heads.is_over_new && cx.has_active_drag();
        let lit = lit(&mut self.heads.new, is_over, window);
        let act = cx.listener(move |own, _: &gpui::ClickEvent, _, cx| {
            if is_live && !own.wall.read(cx).memory.selection.is_empty() {
                own.make_collection(cx);
            }
        });
        let chosen = self.wall.read(cx).memory.selection.len();
        let words = match (is_over, chosen) {
            (true, _) => "Let go for a new collection".to_owned(),
            (false, 0) => "New collection".to_owned(),
            (false, count) => format!("New collection with {count}"),
        };
        let dashed = Dashed { id: "new collection", words: words.into(), lit, act: Box::new(act) };
        let dashed = div().w(pt(place.width)).h(pt(place.height)).child(dashed);
        let page = cx.weak_entity();
        let choice = move |_: &mut Window, cx: &mut App| page.update(cx, |own, cx| own.ways_to_begin(cx)).unwrap_or_default();
        let dashed = menu("new menu", move |_| dashed).items(choice).first().disabled(!is_live || is_over || chosen > 0);
        div()
            .id("new place")
            .size_full()
            .on_drag_move(cx.listener(|own, event: &DragMoveEvent<WallpaperDrag>, _, cx| {
                let is_over = event.bounds.contains(&event.event.position) && matches!(event.drag(cx), WallpaperDrag::Picture(_));
                if own.heads.is_over_new != is_over {
                    own.heads.is_over_new = is_over;
                    cx.notify();
                }
            }))
            .on_drop(cx.listener(|own, drag: &WallpaperDrag, _, cx| {
                own.heads.is_over_new = false;
                let WallpaperDrag::Picture(id) = drag else { return };
                own.wall.update(cx, |wall, cx| {
                    let ids = if wall.memory.selection.has(id) { wall.memory.chosen() } else { vec![id.clone()] };
                    wall.make_collection(ids, cx);
                });
            }))
            .child(dashed)
            .into_any_element()
    }

    fn ways_to_begin(&mut self, cx: &mut Context<Self>) -> Vec<Item> {
        let row = |words: &'static str, begin: fn(&mut Self, &mut Context<Self>)| {
            let page = cx.weak_entity();
            item(words).on_pick(move |_, cx| _ = page.update(cx, begin))
        };
        vec![row("By style…", |own, cx| own.open(Route::Styles(Like::Nothing), cx)), row("Empty", |own, cx| own.make_collection(cx))]
    }

    /// With the chosen pictures in it, when there are some.
    pub fn make_collection(&mut self, cx: &mut Context<Self>) {
        self.wall.update(cx, |wall, cx| {
            let chosen = wall.memory.chosen();
            wall.make_collection(chosen, cx);
        });
    }

    fn add_button(&self, is_narrow: bool, is_live: bool, cx: &mut Context<Self>) -> AnyElement {
        let own = button("add", ADD).icon(Icon::PhotoPlus);
        let own = if is_narrow { own.icon_only() } else { own };
        let own = own.on_click(cx.listener(move |own, _, _, cx| {
            if is_live {
                own.ask_for_files(cx);
            }
        }));
        div().id("add place").on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(own).into_any_element()
    }

    fn add_place(&mut self, is_live: bool, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let is_held = self.keeps_files();
        let lit = lit(&mut self.heads.add, is_held, window);
        let words = match (is_held, self.held.copying > 0) {
            (true, _) => "Let go to keep them",
            (_, true) => "Copying them…",
            _ if self.heads.own == 0 => "Drop photos or videos here",
            _ => ADD,
        };
        let act = cx.listener(move |own, _: &gpui::ClickEvent, _, cx| {
            if is_live {
                own.ask_for_files(cx);
            }
        });
        let dashed = Dashed { id: "add photos", words: words.into(), lit, act: Box::new(act) };
        // Files that are let go here are the page's: it takes them wherever they are.
        div().size_full().on_drag_move(cx.listener(|_, _: &DragMoveEvent<ExternalPaths>, _, _| {})).child(dashed).into_any_element()
    }

    // The filter ------------------------------------------------------------------------------------------------------

    fn filters(&self, is_narrow: bool, cx: &mut Context<Self>) -> AnyElement {
        let filter = self.wall.read(cx).memory.filter.clone();
        let is_on = Filter { hue: None, ..filter.clone() }.is_on();
        let words = said(&filter);
        let page = cx.weak_entity();
        let choice = menu("filter menu", move |_| {
            let own = button("filter", words).icon_after(Icon::ChevronDown);
            if is_on { own } else { own.quiet() }
        });
        let choice = choice.items(move |_, cx| page.update(cx, |own, cx| own.filter_rows(cx)).unwrap_or_default());
        let has = self.heads.hues;
        let dots = HUES.iter().zip(hues()).zip(has).enumerate().map(|(at, ((hue, color), has))| {
            let (hue, is_this) = (*hue, filter.hue == Some(*hue));
            let much = if is_this || (filter.hue.is_none() && has) {
                1.0
            } else if has {
                0.6
            } else {
                0.22
            };
            let dot = swatch(("hue", at), color).dot(18.0).on(is_this).tip(if has {
                hue_title(hue).to_owned()
            } else {
                format!("{}: nothing here", hue_title(hue))
            });
            let own = div().opacity(much);
            if !has {
                return own.child(dot);
            }
            own.child(dot.on_click(cx.listener(move |own, _, _, cx| {
                own.filter(|filter| filter.hue = if filter.hue == Some(hue) { None } else { Some(hue) }, cx);
            })))
        });
        div()
            .id("filters")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(if is_narrow { 12.0 } else { 18.0 }))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(choice)
            .child(div().flex().items_center().gap(px(if is_narrow { 9.0 } else { 12.0 })).children(dots))
            .into_any_element()
    }

    fn filter_rows(&mut self, cx: &mut Context<Self>) -> Vec<Item> {
        let page = cx.weak_entity();
        let wall = self.wall.read(cx);
        let (shelf, filter) = (&wall.shelf, &wall.memory.filter);
        let row = |title: &str, is_on: bool, change: fn(&mut Filter, Option<usize>), at: Option<usize>| {
            let count = shelf.count(filter, |filter| change(filter, at));
            let page = page.clone();
            let own = item(title.to_owned()).checked(is_on).disabled(count == 0 && !is_on);
            // A colour or a count before everything is measured would leave some out.
            let own = if shelf.is_measured || at.is_none() { own.hint(count.to_string()) } else { own };
            own.on_pick(move |_, cx| _ = page.update(cx, |own, cx| own.filter(|filter| change(filter, at), cx)))
        };
        let mut groups: Vec<Vec<Item>> = Vec::new();
        let kinds = shelf.kinds(filter);
        groups.push(
            kinds
                .iter()
                .map(|kind| {
                    let is_on = filter.kind == Some(*kind);
                    let at = freshcoat_kit::PictureKind::ALL.iter().position(|other| other == kind);
                    let set: fn(&mut Filter, Option<usize>) = |filter, at| filter.kind = at.map(|at| freshcoat_kit::PictureKind::ALL[at]);
                    let unset: fn(&mut Filter, Option<usize>) = |filter, _| filter.kind = None;
                    let own = row(kind.title(), is_on, set, at);
                    if is_on { own.on_pick(self.picks(unset, cx)) } else { own }
                })
                .collect(),
        );
        if shelf.has_tones(filter) {
            let tones = [("Dark", true), ("Bright", false)].map(|(title, dark)| {
                let is_on = filter.is_dark == Some(dark);
                let set: fn(&mut Filter, Option<usize>) = |filter, at| filter.is_dark = at.map(|at| at == 1);
                let own = row(title, is_on, set, Some(usize::from(dark)));
                if is_on { own.on_pick(self.picks(|filter, _| filter.is_dark = None, cx)) } else { own }
            });
            groups.push(tones.into());
        }
        if shelf.has_loose(filter) {
            let own = row("In no collection", filter.is_loose, |filter, _| filter.is_loose = true, None);
            groups.push(vec![if filter.is_loose { own.on_pick(self.picks(|filter, _| filter.is_loose = false, cx)) } else { own }]);
        }
        let is_on = filter.is_on();
        groups.push(vec![item("Show everything").disabled(!is_on).on_pick(self.picks(|filter, _| *filter = Filter::default(), cx))]);
        let mut rows = Vec::new();
        for group in groups.into_iter().filter(|group| !group.is_empty()) {
            if !rows.is_empty() {
                rows.push(line_item());
            }
            rows.extend(group);
        }
        rows
    }

    fn picks(&self, change: fn(&mut Filter, Option<usize>), cx: &Context<Self>) -> impl Fn(&mut Window, &mut App) + 'static + use<> {
        let page = cx.weak_entity();
        move |_, cx| _ = page.update(cx, |own, cx| own.filter(|filter| change(filter, None), cx))
    }
}

fn lit(own: &mut Option<Follow>, is_lit: bool, window: &Window) -> f32 {
    let own = own.get_or_insert(Follow::new(0.0, SNAPPY));
    own.to(f32::from(is_lit));
    own.now(window).clamp(0.0, 1.0)
}

/// A heading, what is said beside it on the same line, and what stands at its right with the width that takes.
fn head(title: &'static str, size: f32, note: &str, (right, taken): (Option<AnyElement>, f64), room: f64, window: &Window) -> AnyElement {
    let wide = freshcoat_ui::poster_width(title, size, WIDE);
    let quiet = if size > 30.0 { 17.0 } else { 15.0 };
    // It says less before it reaches what stands at the right.
    let taken = f64::from(wide) + 18.0 + if right.is_some() { taken } else { 0.0 };
    let short = note.split(", ").next().unwrap_or_default();
    let fits = |words: &str| taken + text_width(words, quiet, FontWeight::NORMAL, window) <= room;
    let words = [note, short].into_iter().find(|words| fits(words)).unwrap_or_default().to_owned();
    let middle = size * (BASELINE - freshcoat_ui::poster::CAPITAL / 2.0);
    let line = quiet + 6.0;
    div()
        .relative()
        .size_full()
        .child(poster(title, size, WIDE))
        .child(
            sans(quiet)
                .absolute()
                .left(px(wide + 18.0))
                // On the heading's line.
                .top(px(size * BASELINE - line * 0.5 - quiet * 0.35))
                .line_height(px(line))
                .whitespace_nowrap()
                .text_color(fg().opacity(0.62))
                .child(words),
        )
        .children(right.map(|right| div().absolute().right_0().top(px(middle - 22.0)).h(px(44.0)).flex().items_center().child(right)))
        .into_any_element()
}

/// One calm line, and what helps.
fn calm(words: impl Into<SharedString>, act: Option<AnyElement>) -> AnyElement {
    let words = sans(16.0).max_w(px(420.0)).line_height(px(23.0)).text_color(fg().opacity(0.72)).child(words.into());
    div().size_full().flex().flex_col().items_start().justify_center().gap(px(12.0)).child(words).children(act).into_any_element()
}

type Act = Box<dyn Fn(&gpui::ClickEvent, &mut Window, &mut App)>;

/// A dashed place: something new comes here.
#[derive(IntoElement)]
struct Dashed {
    id: &'static str,
    words: SharedString,
    /// What is held over it can be let go.
    lit: f32,
    act: Act,
}

impl RenderOnce for Dashed {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (own, now) = touch(self.id, false, false, window, cx);
        let (lit, words) = (self.lit, self.words);
        let much = now.hover.max(lit);
        let body = squeeze(1.0 - 0.015 * now.press, move || {
            div()
                .size_full()
                .rounded(r(14.0))
                .border_2()
                .border_dashed()
                .border_color(fg().opacity(0.3 + 0.3 * now.hover + 0.6 * lit))
                .bg(over(fg().opacity(0.05 * now.hover + 0.12 * lit), ground().opacity(0.16)))
                .flex()
                .items_center()
                .justify_center()
                .gap(r(10.0))
                .text_color(fg().opacity(0.78 + 0.22 * much))
                .child(icon(Icon::Plus, 17.0).text_color(fg().opacity(0.78 + 0.22 * much)))
                .child(sans(15.0).font_weight(FontWeight::MEDIUM).child(words.clone()))
        });
        let act = self.act;
        let el = div().id(self.id).size_full().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(body);
        wire(el, &own, false).on_click(move |event, window, cx| act(event, window, cx))
    }
}
