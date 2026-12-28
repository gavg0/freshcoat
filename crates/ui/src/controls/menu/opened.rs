//! What opens a menu: a button, or a right click.

use std::{cell::Cell, rc::Rc};

use gpui::{
    Anchor, AnyElement, App, AppContext, Bounds, Context, ElementId, Entity, FocusHandle, Global, InteractiveElement, IntoElement,
    MouseButton, ParentElement, Pixels, Point, RenderOnce, StatefulInteractiveElement, Styled, WeakEntity, Window, anchored, canvas,
    deferred, div, point, px,
};

use super::{Item, OnPick, Sheet, height};

type OnOpen = Rc<dyn Fn(bool, &mut Window, &mut App)>;
type Items = Rc<dyn Fn(&mut Window, &mut App) -> Vec<Item>>;

/// Whether a menu is open, and where.
#[derive(Default)]
struct Opened {
    sheet: Option<Entity<Sheet>>,
    at: Point<Pixels>,
    /// It stands on that point instead of hanging from it.
    is_over: bool,
    before: Option<FocusHandle>,
    on_open: Option<OnOpen>,
}

/// The menu that opened last.
struct Last(WeakEntity<Opened>);

impl Global for Last {}

/// Whether a menu is open anywhere. No tip lies over it then.
pub(crate) fn has_menu(cx: &App) -> bool {
    cx.try_global::<Last>().and_then(|last| last.0.upgrade()).is_some_and(|last| last.read(cx).is_open(cx))
}

impl Opened {
    fn open(
        own: &Entity<Self>,
        (at, is_over): (Point<Pixels>, bool),
        items: Vec<Item>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Entity<Sheet>> {
        if items.is_empty() {
            return None;
        }
        let weak = own.downgrade();
        let close: OnPick = Rc::new(move |window, cx| {
            let _ = weak.update(cx, |own, cx| own.close(window, cx));
        });
        let sheet = cx.new(|cx| Sheet::new(items, close, false, cx));
        let focus = sheet.read(cx).focus.clone();
        own.update(cx, |own, cx| {
            if !own.is_open(cx) {
                own.before = window.focused(cx);
            }
            (own.sheet, own.at, own.is_over) = (Some(sheet.clone()), at, is_over);
            cx.notify();
        });
        window.focus(&focus, cx);
        cx.set_global(Last(own.downgrade()));
        Self::tell(own.read(cx).on_open.clone(), true, window, cx);
        Some(sheet)
    }

    /// Later: whoever hears it may be the one that is drawing or closing it.
    fn tell(f: Option<OnOpen>, is_open: bool, window: &Window, cx: &mut App) {
        if let Some(f) = f {
            window.defer(cx, move |window, cx| f(is_open, window, cx));
        }
    }

    fn is_open(&self, cx: &App) -> bool {
        self.sheet.as_ref().is_some_and(|sheet| sheet.read(cx).shown.is_shown())
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_open(cx) {
            return;
        }
        if let Some(sheet) = &self.sheet {
            sheet.update(cx, |sheet, cx| {
                sheet.shown.show(false);
                sheet.more = None;
                cx.notify();
            });
        }
        match self.before.take() {
            Some(before) => window.focus(&before, cx),
            None => window.blur(cx),
        }
        Self::tell(self.on_open.clone(), false, window, cx);
        cx.notify();
    }

    /// The open sheet, and what catches a click beside it.
    fn layer(own: &Entity<Self>, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
        let (sheet, at, anchor) = {
            let own = own.read(cx);
            (own.sheet.clone()?, own.at, if own.is_over { Anchor::BottomLeft } else { Anchor::TopLeft })
        };
        if sheet.read(cx).shown.is_gone() {
            own.update(cx, |own, _| own.sheet = None);
            return None;
        }
        if sheet.read(cx).shown.is_moving() {
            window.request_animation_frame();
        }
        let is_open = sheet.read(cx).shown.is_shown();
        let room = window.viewport_size();
        let catcher = is_open.then(|| {
            let closes = |own: &Entity<Self>| {
                let own = own.clone();
                move |_: &gpui::MouseDownEvent, window: &mut Window, cx: &mut App| {
                    cx.stop_propagation();
                    own.update(cx, |own, cx| own.close(window, cx));
                }
            };
            let layer = div().w(room.width).h(room.height).occlude().on_mouse_down(MouseButton::Left, closes(own));
            deferred(anchored().position(Point::default()).child(layer.on_mouse_down(MouseButton::Right, closes(own)))).with_priority(1)
        });
        let sheet = deferred(anchored().anchor(anchor).position(at).snap_to_window_with_margin(px(8.0)).child(sheet)).with_priority(2);
        Some(div().absolute().children(catcher).child(sheet).into_any_element())
    }
}

/// Under the trigger, or over it when there is no room below.
fn opens_at(trigger: Bounds<Pixels>, height: Pixels, room: Pixels) -> (Point<Pixels>, bool) {
    let (gap, edge) = (px(6.0), px(8.0));
    let is_over = trigger.bottom() + gap + height > room - edge && trigger.top() - gap - height >= edge;
    let top = if is_over { trigger.top() - gap } else { trigger.bottom() + gap };
    (point(trigger.left(), top), is_over)
}

/// Opens a menu under what `trigger` draws, or over it when there is no room below. It is told whether the menu is open.
pub fn menu<E: IntoElement>(id: impl Into<ElementId>, trigger: impl FnOnce(bool) -> E + 'static) -> Menu {
    Menu {
        id: id.into(),
        trigger: Box::new(move |open| trigger(open).into_any_element()),
        items: Rc::new(|_, _| Vec::new()),
        on_open: None,
        disabled: false,
        has_first: false,
    }
}

type Trigger = Box<dyn FnOnce(bool) -> AnyElement>;

#[derive(IntoElement)]
pub struct Menu {
    id: ElementId,
    trigger: Trigger,
    items: Items,
    on_open: Option<OnOpen>,
    disabled: bool,
    has_first: bool,
}

impl Menu {
    /// What is in it, asked for when it opens.
    pub fn items(mut self, items: impl Fn(&mut Window, &mut App) -> Vec<Item> + 'static) -> Self {
        self.items = Rc::new(items);
        self
    }
    /// Hears when it opens and when it closes.
    pub fn on_open(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_open = Some(Rc::new(f));
        self
    }
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
    /// The first row is lit from the start: Return takes it.
    pub fn first(mut self) -> Self {
        self.has_first = true;
        self
    }
}

impl RenderOnce for Menu {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let own = window.use_keyed_state(self.id.clone(), cx, |_, _| Opened::default());
        own.update(cx, |own, _| own.on_open = self.on_open);
        let is_open = own.read(cx).is_open(cx);
        let layer = Opened::layer(&own, window, cx);
        let place: Rc<Cell<Bounds<Pixels>>> = Rc::default();
        let seen = place.clone();
        let (items, has_first) = (self.items, self.has_first);
        // Over the trigger, so it also hears clicks on one that keeps the mouse from what lies under it.
        let ear = (!self.disabled).then(|| {
            div().id("ear").absolute().inset_0().on_click(move |_, window, cx| {
                let rows = items(window, cx);
                let (at, is_over) = opens_at(place.get(), height(&rows), window.viewport_size().height);
                let sheet = Opened::open(&own, (at, is_over), rows, window, cx);
                if let Some(sheet) = sheet.filter(|_| has_first) {
                    sheet.update(cx, |sheet, cx| sheet.walk(1, cx));
                }
            })
        });
        div()
            .id(self.id)
            .relative()
            .flex_none()
            .child((self.trigger)(is_open))
            .child(canvas(move |bounds, _, _| seen.set(bounds), |_, _, _, _| {}).absolute().inset_0())
            .children(ear)
            .children(layer)
    }
}

/// Opens a menu at the mouse on a right click anywhere in `child`.
pub fn context_menu(id: impl Into<ElementId>, child: impl IntoElement) -> ContextMenu {
    let child = child.into_any_element();
    context_menu_with(id, move |_| child)
}

/// `context_menu` whose child is told whether the menu is open.
pub fn context_menu_with<E: IntoElement>(id: impl Into<ElementId>, child: impl FnOnce(bool) -> E + 'static) -> ContextMenu {
    ContextMenu {
        id: id.into(),
        child: Box::new(move |open| child(open).into_any_element()),
        items: Rc::new(|_, _| Vec::new()),
        on_open: None,
    }
}

#[derive(IntoElement)]
pub struct ContextMenu {
    id: ElementId,
    child: Trigger,
    items: Items,
    on_open: Option<OnOpen>,
}

impl ContextMenu {
    pub fn items(mut self, items: impl Fn(&mut Window, &mut App) -> Vec<Item> + 'static) -> Self {
        self.items = Rc::new(items);
        self
    }
    /// Hears when it opens and when it closes: a tile that stays lit meanwhile.
    pub fn on_open(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_open = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for ContextMenu {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let own = window.use_keyed_state(self.id.clone(), cx, |_, _| Opened::default());
        own.update(cx, |own, _| own.on_open = self.on_open);
        let is_open = own.read(cx).is_open(cx);
        let layer = Opened::layer(&own, window, cx);
        let items = self.items;
        div().id(self.id).relative().child((self.child)(is_open)).children(layer).on_mouse_down(
            MouseButton::Right,
            move |event, window, cx| {
                cx.stop_propagation();
                let rows = items(window, cx);
                Opened::open(&own, (event.position + point(px(1.0), px(1.0)), false), rows, window, cx);
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use gpui::{bounds, size};

    use super::*;

    #[test]
    fn a_menu_at_the_bottom_opens_upwards() {
        let trigger = |top: f32| bounds(point(px(40.0), px(top)), size(px(120.0), px(36.0)));
        assert_eq!(opens_at(trigger(100.0), px(200.0), px(900.0)), (point(px(40.0), px(142.0)), false));
        assert_eq!(opens_at(trigger(840.0), px(200.0), px(900.0)), (point(px(40.0), px(834.0)), true));
        // Neither side has room: the window's edge pushes it back.
        assert!(!opens_at(trigger(300.0), px(880.0), px(900.0)).1);
    }
}
