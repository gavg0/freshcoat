use std::{
    panic::Location,
    time::{Duration, Instant},
};

use freshcoat_ui::{About, Hint, is_occupied};
use gpui::{
    AnyElement, AnyWindowHandle, App, AppContext, AvailableSpace, Bounds, Context, Element, ElementId, Entity, Global, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Style,
    Subscription, Task, WeakEntity, Window, point, px, size,
};

use super::{TIPS, Up, Walk, is_of, number, page_of};
use crate::{Navigator, WallpaperModel};

/// Says that `control` is what the tip is about. It changes nothing else about it.
pub fn tip_on(id: &'static str, page: (&Entity<WallpaperModel>, &Entity<Navigator>), control: impl IntoElement) -> TipOn {
    let (model, navigator) = (page.0.clone(), page.1.clone());
    TipOn { tip: number(id), model, navigator, control: control.into_any_element(), is_there: true, waits: false, aim: None }
}

pub struct TipOn {
    tip: Option<usize>,
    model: Entity<WallpaperModel>,
    navigator: Entity<Navigator>,
    control: AnyElement,
    is_there: bool,
    waits: bool,
    aim: Option<f32>,
}

impl TipOn {
    /// Without it the control counts as gone, though it is still drawn: it fades out, something lies over it, it is empty.
    pub fn shown(mut self, is_there: bool) -> Self {
        self.is_there = is_there;
        self
    }

    /// Holds all tips back while it is so: the page itself says something right there.
    pub fn waits(mut self, waits: bool) -> Self {
        self.waits = waits;
        self
    }

    /// The point of a wide control it is about, from the window's left edge. Otherwise its middle.
    pub fn aim(mut self, x: f32) -> Self {
        self.aim = Some(x);
        self
    }
}

/// How far the mouse goes with its button down until it drags something.
const DRAGS: f32 = 4.0;

/// Longer than a page takes to go.
const FADES: Duration = Duration::from_millis(250);

struct Seen {
    tip: usize,
    about: About,
}

/// The one place that knows about tips on screen: which controls are there, whose turn it is, and its bubble.
pub struct Tips {
    model: WeakEntity<WallpaperModel>,
    navigator: WeakEntity<Navigator>,
    window: Option<AnyWindowHandle>,
    page: u64,
    /// When the page changed first, until the next frame with a tip's control in it.
    turned: Option<Instant>,
    walk: Walk,
    pub(super) up: Option<Up>,
    seen: Vec<Seen>,
    waits: bool,
    /// All controls say where they are before the first of them is painted. The next one after that begins a new frame.
    is_painted: bool,
    has_layer: bool,
    shown: Option<(usize, Hint)>,
    press: Option<Point<Pixels>>,
    drags: bool,
    wakes: Option<(Instant, Task<()>)>,
    _heard: [Subscription; 2],
}

pub(super) struct Here(pub(super) Entity<Tips>);

impl Global for Here {}

/// Also known while no page with tips was open yet.
#[derive(Default)]
struct Held(bool);

impl Global for Held {}

/// Holds the tips back while something lies over the pages that they can't see, like a sheet of the window.
pub fn hold_tips(is_held: bool, cx: &mut App) {
    if std::mem::replace(&mut cx.default_global::<Held>().0, is_held) != is_held
        && let Some(tips) = cx.try_global::<Here>().map(|here| here.0.clone())
    {
        tips.update(cx, |_, cx| cx.notify());
    }
}

impl Tips {
    fn of(model: &Entity<WallpaperModel>, navigator: &Entity<Navigator>, cx: &mut App) -> Entity<Self> {
        let is_it = |own: &Self| own.model == *model && own.navigator == *navigator;
        if let Some(here) = cx.try_global::<Here>().map(|here| here.0.clone()).filter(|here| is_it(here.read(cx))) {
            return here;
        }
        let made = cx.new(|cx| Self {
            model: model.downgrade(),
            navigator: navigator.downgrade(),
            window: None,
            page: top(navigator.read(cx)),
            turned: None,
            walk: Walk::new(cx.background_executor().now()),
            up: None,
            seen: Vec::new(),
            waits: false,
            is_painted: false,
            has_layer: false,
            shown: None,
            press: None,
            drags: false,
            wakes: None,
            _heard: [cx.observe(navigator, Self::turned), Self::hear_escape(cx)],
        });
        cx.set_global(Here(made.clone()));
        made
    }

    /// Another page is on top: a new visit, also when it was open before.
    fn turned(&mut self, navigator: Entity<Navigator>, cx: &mut Context<Self>) {
        let page = top(navigator.read(cx));
        if page != self.page {
            let now = cx.background_executor().now();
            self.page = page;
            (self.walk, self.up) = (Walk::new(now), None);
            self.turned.get_or_insert(now);
            (self.press, self.drags) = (None, false);
            cx.notify();
        }
    }

    /// What nobody on the page wanted is heard here: gpui tells observers last, and not when somebody took the key.
    fn hear_escape(cx: &mut Context<Self>) -> Subscription {
        cx.observe_keystrokes(|own, event, window, cx| {
            let is_free = event.keystroke.key == "escape" && !event.keystroke.modifiers.modified() && event.action.is_none();
            let is_here = own.window == Some(window.window_handle());
            let Some(up) = own.up.filter(|_| is_free && is_here) else { return };
            if let (Some((page, _)), Some(model)) = (TIPS[up.tip].id.split_once('/'), own.model.upgrade()) {
                model.update(cx, |model, cx| model.know_tips_of(page, cx));
            }
        })
    }

    #[cfg(test)]
    pub(super) fn is_drawn(&self) -> bool {
        self.shown.is_some()
    }

    fn begin_frame(&mut self) {
        if std::mem::take(&mut self.is_painted) {
            self.seen.clear();
            (self.has_layer, self.waits) = (false, false);
        }
    }

    /// Near a fading edge a control is drawn more than once: the largest part of it counts.
    fn see(&mut self, tip: usize, about: About) {
        let area = |about: &About| f32::from(about.control.size.width) * f32::from(about.control.size.height);
        match self.seen.iter_mut().find(|seen| seen.tip == tip) {
            Some(seen) if area(&seen.about) < area(&about) => seen.about = about,
            Some(_) => {}
            None => self.seen.push(Seen { tip, about }),
        }
    }

    /// Whose turn it is, once every control of the frame is known.
    fn settle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let here = window.window_handle();
        if self.window.replace(here).is_some_and(|before| before != here) {
            // The window was made anew, so its page has just opened.
            (self.walk, self.up, self.shown) = (Walk::new(now), None, None);
        }
        // A bubble fades out with its page. Where nothing drew it meanwhile it would do that now, over another one.
        if self.turned.take().is_some_and(|turned| now.saturating_duration_since(turned) > FADES) {
            self.shown = None;
        }
        let (Some(model), Some(navigator)) = (self.model.upgrade(), self.navigator.upgrade()) else { return };
        let model = model.read(cx);
        let page = page_of(navigator.read(cx).current());
        let mut on_screen: Vec<usize> = self.seen.iter().map(|seen| seen.tip).collect();
        on_screen.retain(|tip| page.is_some_and(|page| is_of(&TIPS[*tip], page)));
        let is_held = cx.try_global::<Held>().is_some_and(|held| held.0)
            || self.waits
            || self.drags
            || is_occupied(cx)
            || !model.knows_freshcoat()
            || model.state().try_on.is_some();
        let up = self.walk.step(now, &on_screen, |tip| model.knows_tip(TIPS[tip].id), is_held);
        self.up = up;
        match &mut self.shown {
            Some((tip, hint)) if up.is_none_or(|up| up.tip != *tip) => hint.leave(),
            Some(_) => {}
            None => {
                self.shown = up.map(|up| {
                    let tip = &TIPS[up.tip];
                    let hint = Hint::new(tip.words, tip.side);
                    (up.tip, if tip.has_dot { hint } else { hint.without_dot() })
                });
            }
        }
        if let (Some(up), Some((_, hint))) = (up, &mut self.shown) {
            hint.count(up.at, up.of);
        }
        self.wake(now, cx);
    }

    /// Nothing else would draw the window when it is time.
    fn wake(&mut self, now: Instant, cx: &mut Context<Self>) {
        let at = self.walk.wakes();
        if at == self.wakes.as_ref().map(|(at, _)| *at) {
            return;
        }
        self.wakes = at.map(|at| {
            let waits = cx.background_executor().timer(at.saturating_duration_since(now));
            let task = cx.spawn(async move |this, cx| {
                waits.await;
                this.update(cx, |_, cx| cx.notify()).ok();
            });
            (at, task)
        });
    }

    fn mouse(&mut self, at: Option<Point<Pixels>>, cx: &mut Context<Self>) {
        let drags = self.press.zip(at).is_some_and(|(from, at)| self.drags || (at - from).magnitude() > f64::from(DRAGS));
        if at.is_none() {
            self.press = None;
        }
        if drags != self.drags {
            self.drags = drags;
            cx.notify();
        }
    }
}

fn top(navigator: &Navigator) -> u64 {
    navigator.pages().last().map_or(0, |page| page.id)
}

impl Element for TipOn {
    type RequestLayoutState = ();
    type PrepaintState = Entity<Tips>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.control.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Tips> {
        self.control.prepaint(window, cx);
        let tips = Tips::of(&self.model, &self.navigator, cx);
        let control = bounds.intersect(&window.content_mask().bounds);
        let is_seen = self.is_there && control.size.width * 2.0 > bounds.size.width && control.size.height * 2.0 > bounds.size.height;
        let aim = point(self.aim.map_or(control.center().x, |x| px(x).clamp(control.left(), control.right())), control.center().y);
        let is_first = tips.update(cx, |tips, _| {
            tips.begin_frame();
            tips.waits |= self.waits;
            if let Some(tip) = self.tip.filter(|_| is_seen) {
                tips.see(tip, About { control, aim });
            }
            !std::mem::replace(&mut tips.has_layer, true)
        });
        if is_first {
            // What is deferred is prepainted after everything else, so it knows where all controls are.
            let mut layer = Layer { tips: tips.clone() }.into_any_element();
            layer.layout_as_root(size(AvailableSpace::MinContent, AvailableSpace::MinContent), window, cx);
            window.defer_draw(layer, Point::default(), 0, None);
        }
        tips
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        tips: &mut Entity<Tips>,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.control.paint(window, cx);
        tips.update(cx, |tips, _| tips.is_painted = true);
    }
}

/// The bubble, over the whole page. Whichever control comes first in a frame brings it.
struct Layer {
    tips: Entity<Tips>,
}

impl Element for Layer {
    type RequestLayoutState = ();
    type PrepaintState = Vec<AnyElement>;

    fn id(&self) -> Option<ElementId> {
        Some("tips".into())
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (window.request_layout(Style::default(), [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<AnyElement> {
        let shown = self.tips.update(cx, |tips, cx| {
            tips.settle(window, cx);
            tips.shown.take()
        });
        let Some((tip, mut hint)) = shown else { return Vec::new() };
        let about = self.tips.read(cx).seen.iter().find(|seen| seen.tip == tip).map(|seen| seen.about);
        let model = self.tips.read(cx).model.clone();
        let next = move |_: &mut Window, cx: &mut App| {
            model.update(cx, |model, cx| model.know_tip(TIPS[tip].id, cx)).ok();
        };
        let drawn = hint.draw(about, next, window, cx);
        let is_gone = hint.is_gone();
        self.tips.update(cx, |tips, _| tips.shown = (!is_gone).then_some((tip, hint)));
        if is_gone {
            window.request_animation_frame();
        }
        drawn
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        drawn: &mut Vec<AnyElement>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let (down, moved, up) = (self.tips.clone(), self.tips.clone(), self.tips.clone());
        window.on_mouse_event(move |event: &MouseDownEvent, phase, _, cx| {
            if phase.capture() && event.button == MouseButton::Left {
                down.update(cx, |tips, _| tips.press = Some(event.position));
            }
        });
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
            if phase.capture() && moved.read(cx).press.is_some() {
                let at = (event.pressed_button == Some(MouseButton::Left)).then_some(event.position);
                moved.update(cx, |tips, cx| tips.mouse(at, cx));
            }
        });
        window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
            if phase.capture() && event.button == MouseButton::Left {
                up.update(cx, |tips, cx| tips.mouse(None, cx));
            }
        });
        drawn.iter_mut().for_each(|part| part.paint(window, cx));
    }
}
