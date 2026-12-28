//! One frame of the page: everything that moves goes on, then all of it is drawn, the lowest first.

use std::time::Instant;

use freshcoat_model::page_frame;
use freshcoat_ui::{ground, lab, page};
use gpui::{
    AnyElement, Bounds, Context, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, ParentElement, Pixels, Render, Styled, Window,
    div, point, px, size,
};

use crate::{
    fly::{To, goes_on},
    page::StylesPage,
    sizes::Sizes,
};

impl StylesPage {
    fn step(&mut self, window: &Window, cx: &mut Context<Self>) {
        let sizes = Sizes::of(window);
        if sizes != self.sizes {
            self.fit(sizes, cx);
        }
        self.stage.now(window);
        self.lower.to(if self.desk.is_open { sizes.desk } else { 0.0 });
        self.lower.now(window);
        self.parts_seen.to(f32::from(!self.is_open() && self.strips.picked.len() == 1 && !self.desk.is_open));
        self.parts_seen.now(window);

        let x = f32::from(window.mouse_position().x);
        let over = if self.over.strips && self.look.is_none() { self.strips.hit(x, &sizes) } else { None };
        self.strips.x = x;
        if over != self.strips.over {
            self.strips.over = over;
            self.warm_up(cx);
        }
        self.place_names(self.is_resized);
        self.strips.step(&sizes, self.stage.at() == 1.0, self.is_resized, window);
        self.is_resized = false;
        self.roll.scroll.step(window);
        self.roll.scroll.hold(f64::from(self.roll.height(&sizes) - sizes.sight()));
    }

    /// The wall and what belongs to it, on a sheet that comes up over the strips. While a style is only pointed at it lies
    /// under the window already, with its first pictures on it.
    fn sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.stage.at() == 0.0 && self.roll.ahead.is_none() {
            return None;
        }
        let sizes = self.sizes;
        let below = div()
            .absolute()
            .left_0()
            .right_0()
            .top(px(self.lower.at()))
            .h(px(sizes.height - sizes.band))
            .bg(ground())
            .child(self.wall(window, cx))
            .child(self.tools(window, cx));
        let desk = self.desk(window, cx);
        let sheet = div()
            .id("sheet")
            .absolute()
            .left_0()
            .top(px(self.sheet_top()))
            .w_full()
            .h(px(sizes.height - sizes.band))
            .overflow_hidden()
            .bg(ground())
            .occlude()
            .children(desk)
            .child(below);
        Some(sheet.into_any_element())
    }

    fn in_flight(&mut self, window: &Window) -> Vec<AnyElement> {
        let now = Instant::now();
        let at: Vec<f32> = self.flights.iter_mut().map(|flight| flight.at(now)).collect();
        let drawn = self.flights.iter().zip(&at).filter(|(_, t)| **t < 1.0);
        let drawn = drawn.map(|(flight, t)| flight.draw(*t, self.lands_at(&flight.to), &self.model)).collect();
        let mut at = at.into_iter();
        self.flights.retain(|_| at.next().is_some_and(|t| t < 1.0));
        goes_on(&self.flights, window);
        drawn
    }

    fn lands_at(&self, to: &To) -> Bounds<Pixels> {
        match to {
            To::Thumb(id) => self.thumb_place(id),
            To::Strip(key) => {
                let (x, width) = self.strips.place(*key).map_or((0.0, 0.0), |at| self.strips.now(at, self.sizes.width));
                Bounds::new(point(px(x), px(0.0)), size(px(width), px(self.sizes.band)))
            }
        }
    }

    fn press(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // Not while a name is typed.
        if !self.focus.is_focused(window) || event.keystroke.modifiers.modified() {
            return;
        }
        let key = event.keystroke.key.as_str();
        if self.is_looking() {
            match key {
                "escape" | "space" if !event.is_held => self.close_look(cx),
                "enter" if !event.is_held => self.turn_look(cx),
                "left" => self.step_look(-1, cx),
                "right" => self.step_look(1, cx),
                _ => return,
            }
            return cx.stop_propagation();
        }
        match key {
            "space" if !self.is_open() => {
                if !event.is_held {
                    self.more(cx);
                }
            }
            "escape" if self.desk.is_open => self.close_desk(cx),
            _ => return,
        }
        cx.stop_propagation();
    }
}

impl Render for StylesPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if window.focused(cx).is_none() && (window.is_window_active() || lab::is_driven()) {
            window.focus(&self.focus, cx);
        }
        self.step(window, cx);
        let mut all = vec![self.band(window, cx)];
        all.extend(self.opening(window, cx));
        all.extend(self.sheet(window, cx));
        all.extend(self.tray(window, cx));
        all.extend(self.in_flight(window));
        let title = self.opening_title(window);
        let large = self.large(window, cx);
        let sizes = self.sizes;
        let inset = if self.is_open() { sizes.own_end + sizes.own + 102.0 } else { sizes.tray + 26.0 };
        let frame = page_frame(&self.model, &self.navigator, cx).wash(None).notice_inset(inset);
        let frame = if self.is_looking() { frame.no_back() } else { frame };
        page()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::press))
            .on_mouse_up(MouseButton::Left, cx.listener(|own, _, _, cx| own.end_pull(cx)))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|own, _, _, cx| own.end_pull(cx)))
            .child(frame.children(all).children(large))
            .children(title)
    }
}
