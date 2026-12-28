use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext, Bounds, Context, Div, Entity, FocusHandle, FontWeight, InteractiveElement, IntoElement, KeyBinding,
    ParentElement, Pixels, Render, SharedString, StatefulInteractiveElement, Styled, Window, actions, anchored, deferred, div, point,
    prelude::FluentBuilder, px,
};

use super::panel::{divider, shadow};
use crate::{
    icons::{Icon, icon},
    motion::{Many, Motion, Presence},
    theme::{fg, ground, hot, mix, mono, muted, sans, text},
};

mod opened;

pub(crate) use opened::has_menu;
pub use opened::{ContextMenu, Menu, context_menu, context_menu_with, menu};

actions!(freshcoat_menu, [Up, Down, In, Out, Pick, Close]);

const CONTEXT: &str = "FreshcoatMenu";
const ROW: f32 = 32.0;
const PAD: f32 = 6.0;
/// Quicker than a fade: the light has to keep up with a hand going down the list.
const LIGHT: Motion = Motion::EaseOut(0.09);
const SHOW: Motion = Motion::EaseOut(0.14);

pub(crate) fn bind(cx: &mut App) {
    let context = Some(CONTEXT);
    cx.bind_keys([
        KeyBinding::new("up", Up, context),
        KeyBinding::new("down", Down, context),
        KeyBinding::new("right", In, context),
        KeyBinding::new("left", Out, context),
        KeyBinding::new("enter", Pick, context),
        KeyBinding::new("space", Pick, context),
        KeyBinding::new("escape", Close, context),
    ]);
}

type OnPick = Rc<dyn Fn(&mut Window, &mut App)>;

/// A row of a menu.
#[derive(Clone)]
pub struct Item {
    label: SharedString,
    icon: Option<Icon>,
    hint: Option<SharedString>,
    checked: bool,
    danger: bool,
    disabled: bool,
    is_line: bool,
    more: Vec<Item>,
    on_pick: Option<OnPick>,
}

pub fn item(label: impl Into<SharedString>) -> Item {
    Item {
        label: label.into(),
        icon: None,
        hint: None,
        checked: false,
        danger: false,
        disabled: false,
        is_line: false,
        more: Vec::new(),
        on_pick: None,
    }
}

/// A hairline between two groups of rows.
pub fn line_item() -> Item {
    Item { is_line: true, disabled: true, ..item("") }
}

impl Item {
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }
    /// At the right: a key, a count.
    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }
    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }
    /// It takes something away.
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
    /// Opens another menu beside it.
    pub fn more(mut self, items: impl IntoIterator<Item = Item>) -> Self {
        self.more = items.into_iter().collect();
        self
    }
    pub fn on_pick(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_pick = Some(Rc::new(f));
        self
    }
}

/// One open sheet of rows.
struct Sheet {
    items: Vec<Item>,
    active: Option<usize>,
    light: Many<usize>,
    shown: Presence,
    more: Option<(usize, Entity<Sheet>)>,
    rows: Rc<std::cell::RefCell<Vec<Bounds<Pixels>>>>,
    focus: FocusHandle,
    close: OnPick,
    /// It hangs off another one.
    is_inner: bool,
}

impl Sheet {
    fn new(items: Vec<Item>, close: OnPick, is_inner: bool, cx: &mut Context<Self>) -> Self {
        Self {
            items,
            active: None,
            light: Many::new(LIGHT),
            shown: Presence::entering(SHOW),
            more: None,
            rows: Rc::default(),
            focus: cx.focus_handle(),
            close,
            is_inner,
        }
    }

    fn light_up(&mut self, row: Option<usize>, cx: &mut Context<Self>) {
        let row = row.filter(|i| self.items.get(*i).is_some_and(|item| !item.disabled));
        if row == self.active {
            return;
        }
        if let Some(old) = self.active {
            self.light.leave(&old, 0.0);
        }
        if let Some(new) = row {
            self.light.enter(new, 0.0, 1.0);
        }
        self.active = row;
        let items = row.map(|i| self.items[i].more.clone()).unwrap_or_default();
        self.more = row.filter(|_| !items.is_empty()).map(|i| {
            let close = self.close.clone();
            (i, cx.new(|cx| Sheet::new(items, close, true, cx)))
        });
        cx.notify();
    }

    fn walk(&mut self, way: isize, cx: &mut Context<Self>) {
        let count = self.items.len() as isize;
        let from = self.active.map_or(if way > 0 { -1 } else { count }, |i| i as isize);
        let next = (1..=count).map(|n| (from + way * n).rem_euclid(count.max(1))).find(|i| !self.items[*i as usize].disabled);
        self.light_up(next.map(|i| i as usize), cx);
    }

    fn pick(&mut self, row: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = self.items.get(row).filter(|item| !item.disabled) else { return };
        if !item.more.is_empty() {
            return self.go_in(window, cx);
        }
        let (close, on_pick) = (self.close.clone(), item.on_pick.clone());
        window.defer(cx, move |window, cx| {
            close(window, cx);
            if let Some(f) = on_pick {
                f(window, cx);
            }
        });
    }

    fn go_in(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((_, more)) = &self.more {
            more.update(cx, |more, cx| {
                window.focus(&more.focus, cx);
                more.walk(1, cx);
            });
        }
    }
}

impl Render for Sheet {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = self.shown.now(window).min(1.0);
        let rows: Vec<AnyElement> = (0..self.items.len())
            .map(|i| {
                let item = self.items[i].clone();
                if item.is_line {
                    return div().px(px(10.0)).py(px(5.0)).child(divider()).into_any_element();
                }
                let lit = self.light.now(&i, window).unwrap_or(0.0);
                let (ink, fill) = if item.danger { (mix(hot(), fg(), lit), hot()) } else { (mix(fg(), ground(), lit), fg().opacity(0.94)) };
                let has_more = !item.more.is_empty();
                sans(text::BODY)
                    .id(i)
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .h(px(ROW))
                    .px(px(10.0))
                    .rounded(px(8.0))
                    .bg(fill.opacity(lit))
                    .text_color(ink)
                    .font_weight(FontWeight::MEDIUM)
                    .whitespace_nowrap()
                    .opacity(if item.disabled { 0.4 } else { 1.0 })
                    .children(item.icon.map(|name| icon(name, 16.0).text_color(ink)))
                    .child(div().flex_1().child(item.label))
                    .children(item.hint.map(|words| hint(&words).text_color(mix(muted(), ink, lit))))
                    .when(item.checked, |el| el.child(icon(Icon::Checkmark, 15.0).text_color(ink)))
                    .when(has_more, |el| el.child(icon(Icon::ChevronRight, 14.0).text_color(ink.opacity(0.7)).mr(px(-3.0))))
                    .on_hover(cx.listener(move |own, on: &bool, _, cx| {
                        // A row with more in it stays lit while the hand is in there.
                        if *on || (own.active == Some(i) && own.more.is_none()) {
                            own.light_up(on.then_some(i), cx);
                        }
                    }))
                    .on_click(cx.listener(move |own, _, window, cx| own.pick(i, window, cx)))
                    .into_any_element()
            })
            .collect();
        let seen = self.rows.clone();
        let more = self.more.as_ref().and_then(|(i, more)| {
            let at = self.rows.borrow().get(*i)?.top_right() + point(px(PAD + 2.0), px(-PAD - 1.0));
            Some(deferred(anchored().position(at).snap_to_window_with_margin(px(8.0)).child(more.clone())).with_priority(3))
        });
        div()
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|own, _: &Up, _, cx| own.walk(-1, cx)))
            .on_action(cx.listener(|own, _: &Down, _, cx| own.walk(1, cx)))
            .on_action(cx.listener(|own, _: &In, window, cx| own.go_in(window, cx)))
            .on_action(cx.listener(|own, _: &Out, _, cx| {
                if own.is_inner {
                    own.light_up(None, cx);
                }
                cx.propagate();
            }))
            .on_action(cx.listener(|own, _: &Pick, window, cx| {
                if let Some(i) = own.active {
                    own.pick(i, window, cx);
                }
            }))
            .on_action(cx.listener(|own, _: &Close, window, cx| {
                let close = own.close.clone();
                window.defer(cx, move |window, cx| close(window, cx));
            }))
            .occlude()
            .min_w(px(200.0))
            .p(px(PAD))
            .mt(px(-4.0 * (1.0 - shown)))
            .opacity(shown)
            .rounded(px(14.0))
            .bg(ground().opacity(0.965))
            .border_1()
            .border_color(fg().opacity(0.14))
            .shadow(shadow(18.0, 10.0, 0.45))
            .child(
                div()
                    .on_children_prepainted(move |bounds, _, _| *seen.borrow_mut() = bounds)
                    .id("rows")
                    .flex()
                    .flex_col()
                    .max_h(window.viewport_size().height - px(40.0))
                    .overflow_y_scroll()
                    .children(rows),
            )
            .children(more)
    }
}

/// Plex has no sign for the backspace key, and the one macOS lends is tiny beside its letters.
const BACKSPACE: char = '\u{232b}';

fn hint(words: &str) -> Div {
    let line = mono(text::META).flex().flex_none().items_center().gap(px(1.0)).font_weight(FontWeight::NORMAL);
    line.children(words.split_inclusive(BACKSPACE).flat_map(|part| {
        let letters = part.trim_end_matches(BACKSPACE);
        let word = (!letters.is_empty()).then(|| SharedString::from(letters.to_owned()).into_any_element());
        let key = part.ends_with(BACKSPACE).then(|| icon(Icon::Backspace, 14.0).into_any_element());
        [word, key].into_iter().flatten()
    }))
}

/// How high a sheet with these rows is.
fn height(items: &[Item]) -> Pixels {
    let rows: f32 = items.iter().map(|item| if item.is_line { 11.0 } else { ROW }).sum();
    px(rows + 2.0 * PAD + 2.0)
}
