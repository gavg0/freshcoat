//! The big buttons of the introduction. They answer in the very next frame.

use std::{rc::Rc, time::Instant};

use freshcoat_ui::{Follow, KeyCap, Motion, SANS, child_id, fg, ground, heard, key_cap, mix, over, squeeze};
use gpui::{
    App, BoxShadow, ElementId, Entity, Font, FontWeight, HoverListenerMode, InteractiveElement, IntoElement, MouseButton, ParentElement,
    RenderOnce, SharedString, Stateful, StatefulInteractiveElement, Styled, TextRun, Window, black, div, font, point,
    prelude::FluentBuilder, px, rems, white,
};

/// All of it is there after this, and a first piece at once.
pub const QUICK: Motion = Motion::EaseOut(0.09);
pub const HIGH: f32 = 40.0;
pub const FIRST: f32 = 0.014;

/// What a hand does to something, each 0 to 1.
#[derive(Clone, Copy, Debug, Default)]
pub struct Under {
    pub hover: f32,
    pub press: f32,
    pub on: f32,
}

impl Under {
    pub fn scale(&self, hovered: f32) -> f32 {
        (1.0 + (hovered - 1.0) * self.hover) * (1.0 - 0.055 * self.press)
    }
}

pub struct Quick {
    hover: Follow,
    press: Follow,
    on: Follow,
    is_over: bool,
    is_down: bool,
    last: Instant,
}

/// What a button says and what it said before, and how wide it is on the way from one to the other.
struct Label {
    now: SharedString,
    before: SharedString,
    turned: Follow,
    wide: Follow,
}

const TURN: Motion = Motion::Ease(0.22);

impl Quick {
    fn step(&mut self, on: bool, window: &Window) -> Under {
        let dt = self.last.elapsed().as_secs_f32();
        self.last = Instant::now();
        let to = [self.is_over || self.is_down, self.is_down, on].map(f32::from);
        let mut is_moving = false;
        let now = [&mut self.hover, &mut self.press, &mut self.on].into_iter().zip(to).map(|(follow, to)| {
            let is_new = follow.target() != to;
            follow.to(to);
            follow.step(if is_new { FIRST } else { dt });
            is_moving |= follow.is_moving();
            follow.at().clamp(0.0, 1.0)
        });
        let now: Vec<f32> = now.collect();
        if is_moving {
            window.request_animation_frame();
        }
        Under { hover: now[0], press: now[1], on: now[2] }
    }
}

pub fn quick(id: &ElementId, on: bool, window: &mut Window, cx: &mut App) -> (Entity<Quick>, Under) {
    let own = window.use_keyed_state(child_id(id, "quick"), cx, |_, _| Quick {
        hover: Follow::new(0.0, QUICK),
        press: Follow::new(0.0, QUICK),
        on: Follow::new(f32::from(on), QUICK),
        is_over: false,
        is_down: false,
        last: Instant::now(),
    });
    let now = own.update(cx, |own, _| own.step(on, window));
    (own, now)
}

pub fn feel(el: Stateful<gpui::Div>, own: &Entity<Quick>) -> Stateful<gpui::Div> {
    let tell = |set: fn(&mut Quick, bool), to: bool| {
        let own = own.clone();
        move |cx: &mut App| {
            own.update(cx, |own, cx| {
                set(own, to);
                cx.notify();
            })
        }
    };
    let down = |own: &mut Quick, to| own.is_down = to;
    let (over, out) = (tell(|own, to| own.is_over = to, true), tell(|own, to| own.is_over = to, false));
    let (press, up, gone) = (tell(down, true), tell(down, false), tell(down, false));
    heard(el)
        .hover_listener_mode(HoverListenerMode::InputModalityIndependent)
        .on_hover(move |is_over, _, cx| if *is_over { over(cx) } else { out(cx) })
        .on_mouse_down(MouseButton::Left, move |_, _, cx| press(cx))
        .on_mouse_up(MouseButton::Left, move |_, _, cx| up(cx))
        .on_mouse_up_out(MouseButton::Left, move |_, _, cx| gone(cx))
}

type OnClick = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Press {
    id: ElementId,
    label: SharedString,
    key: Option<SharedString>,
    is_main: bool,
    is_small: bool,
    is_quiet: bool,
    on_click: Option<OnClick>,
}

/// Dark glass with light words. As large as the buttons of the app in every window: only the words of a scene grow with it.
pub fn press(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Press {
    Press { id: id.into(), label: label.into(), key: None, is_main: false, is_small: false, is_quiet: false, on_click: None }
}

impl Press {
    /// Cream: the one thing to do here.
    pub fn main(mut self) -> Self {
        self.is_main = true;
        self
    }

    /// Half its light, for a main button that isn't the best thing to press yet.
    pub fn quiet(mut self, is_quiet: bool) -> Self {
        self.is_quiet = is_quiet;
        self
    }

    pub fn small(mut self) -> Self {
        self.is_small = true;
        self
    }

    /// The key that does the same, as a cap behind the label: "esc", "return".
    pub fn key(mut self, key: impl Into<SharedString>) -> Self {
        self.key = Some(key.into());
        self
    }

    pub fn on_click(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Press {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (own, now) = quick(&self.id, false, window, cx);
        let glass = over(fg().opacity(0.02 + 0.13 * now.hover), ground().opacity(0.66 + 0.1 * now.hover));
        let quiet = window.use_keyed_state(child_id(&self.id, "quiet"), cx, |_, _| Follow::new(f32::from(self.is_quiet), TURN));
        let quiet = quiet.update(cx, |quiet, _| {
            quiet.to(f32::from(self.is_quiet));
            quiet.now(window)
        });
        let cream = mix(mix(fg(), white(), now.hover), over(fg().opacity(0.56 + 0.2 * now.hover), ground().opacity(0.8)), quiet);
        let lit = f32::from(self.is_main);
        let (fill, ink) = (mix(glass, cream, lit), mix(fg(), ground(), lit));
        let (size, high, pad, radius) = if self.is_small { (13.0, 30.0, 13.0, 9.0) } else { (15.0, HIGH, 20.0, 12.0) };
        let run = |text: &str| {
            let font = Font { weight: FontWeight::SEMIBOLD, ..font(SANS) };
            let run = TextRun { len: text.len(), font, color: ink, background_color: None, underline: None, strikethrough: None };
            f32::from(window.text_system().layout_line(text, px(size), &[run], None).width) / size
        };
        let wide = run(&self.label);
        let says = window.use_keyed_state(child_id(&self.id, "label"), cx, |_, _| Label {
            now: self.label.clone(),
            before: SharedString::default(),
            turned: Follow::new(1.0, TURN),
            wide: Follow::new(wide, TURN),
        });
        let (before, turned, wide) = says.update(cx, |own, _| {
            if own.now != self.label {
                own.before = std::mem::replace(&mut own.now, self.label.clone());
                own.turned.snap(0.0);
                own.turned.to(1.0);
            }
            own.wide.to(wide);
            (own.before.clone(), own.turned.now(window), own.wide.now(window))
        });
        let (label, key, is_light) = (self.label, self.key, lit > 0.5);
        // As far from the edge at the side as above and below.
        let pad_end = if key.is_some() { (high - KeyCap::HIGH) / 2.0 } else { pad };
        // Cream on a cream picture has no edge of its own.
        let (offset, blur) = (point(px(0.0), px(2.0)), px(14.0));
        let shadow = BoxShadow { offset, blur_radius: blur, spread_radius: px(0.0), color: black().opacity(0.2), inset: false };
        let body = squeeze(now.scale(1.035), move || {
            let r = |points: f32| rems(points / 16.0);
            // One is gone before the other comes.
            let word = |label: &SharedString, shown: f32| {
                div().absolute().inset_0().flex().justify_center().opacity(shown).child(div().flex_none().child(label.clone()))
            };
            let words = div().relative().w(r(wide * size + 1.0)).h(r(size * 1.2)).child(word(&label, (2.0 * turned - 1.0).max(0.0)));
            let words = words.children((turned < 0.5).then(|| word(&before, 1.0 - 2.0 * turned)));
            div()
                .flex()
                .items_center()
                .justify_center()
                .h(r(high))
                .gap(r(9.0))
                .pl(r(pad))
                .pr(r(pad_end))
                .rounded(r(radius))
                .bg(fill)
                .when(self.is_main, |el| el.shadow(vec![shadow.clone()]))
                .text_color(ink)
                .font_family(SANS)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(r(size))
                .line_height(r(size * 1.2))
                .whitespace_nowrap()
                .child(words)
                .children(key.clone().map(|key| if is_light { key_cap(key).on_light() } else { key_cap(key) }))
        });
        let el = div().id(self.id).flex_none().rounded(px(radius)).child(body);
        let el = feel(el, &own);
        match self.on_click {
            Some(f) => el.on_click(move |_, window, cx| f(window, cx)),
            None => el,
        }
    }
}
