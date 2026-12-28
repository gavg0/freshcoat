//! The strips, first as large as the page and then as a band on top of it, with the names on them.

use std::time::Instant;

use freshcoat_model::{Detail, picture};
use freshcoat_ui::{
    Icon, button, ground, poster,
    poster::{BASELINE, poster_fit},
    sans, text,
};
use freshcoat_wall::parts::fall;
use gpui::{
    AnyElement, ClickEvent, Context, FontWeight, HoverListenerMode, InteractiveElement, IntoElement, MouseButton, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::page::StylesPage;

/// Between two strips.
const GAP: f32 = 3.0;

/// They come up one after the other.
#[derive(Default)]
pub(crate) struct Entrance(Option<Instant>);

impl Entrance {
    const LONG: f32 = 0.56;
    const APART: f32 = 0.028;

    /// How much of the strip at this place is there. The first frame shows the first ones already.
    fn at(&mut self, place: usize, count: usize, now: Instant, window: &Window) -> f32 {
        let gone = now.saturating_duration_since(*self.0.get_or_insert(now)).as_secs_f32();
        if gone < Self::LONG + Self::APART * count as f32 {
            window.request_animation_frame();
        }
        let t = ((gone + 0.06 - Self::APART * place as f32) / Self::LONG).clamp(0.0, 1.0);
        1.0 - (1.0 - t).powi(4)
    }
}

impl StylesPage {
    /// How far the strips stand above the window's top, or below it.
    fn strips_top(&self) -> f32 {
        let (sizes, rise) = (self.sizes, -(self.sizes.strips - self.sizes.band) / 2.0);
        sizes.strips_y + (rise - sizes.strips_y) * self.stage.at()
    }

    /// Where a hand can reach them: from here, this high.
    pub(crate) fn strips_seen(&self) -> (f32, f32) {
        let (sizes, t) = (self.sizes, self.stage.at());
        (sizes.strips_y * (1.0 - t), sizes.strips + (sizes.band - sizes.strips) * t)
    }

    /// Where the names of the picked ones belong. Those that weren't there are there at once, or all are.
    pub(crate) fn place_names(&mut self, all: bool) {
        let (sizes, edges, wide) = (self.sizes, self.strips.edges(&self.sizes), self.strips.wide(&self.sizes));
        let most = (sizes.band * 0.29).clamp(24.0, 60.0);
        for at in 0..self.strips.all.len() {
            if !self.strips.is_picked(at) {
                continue;
            }
            let strip = &mut self.strips.all[at];
            let (inset, end) = if sizes.is_small { (16.0, 54.0) } else { (24.0, 64.0) };
            let inset = if at == 0 { sizes.side - 2.0 } else { inset };
            let (size, stretch) = poster_fit(&strip.style.name, most, sizes.stretch(), wide - inset - end);
            let under = if sizes.is_small { 18.0 } else { 24.0 };
            let to = [edges[at] + inset, sizes.band - under - size * BASELINE, size, stretch];
            let is_new = strip.name.at() == 0.0;
            for (value, to) in [&mut strip.at.0, &mut strip.at.1, &mut strip.size, &mut strip.stretch].into_iter().zip(to) {
                if all || is_new { value.snap(to) } else { value.to(to) }
            }
        }
    }

    /// The title is the name already: it goes to the band from where it stands.
    pub(crate) fn name_leaves_title(&mut self, key: u64) {
        let (sizes, Some(at)) = (self.sizes, self.strips.place(key)) else { return };
        let strip = &mut self.strips.all[at];
        let (size, stretch) = poster_fit(&strip.style.name, sizes.title, sizes.stretch(), sizes.width - 2.0 * sizes.side);
        for (value, at) in [
            (&mut strip.at.0, sizes.side - 3.0),
            (&mut strip.at.1, sizes.title_y),
            (&mut strip.size, size),
            (&mut strip.stretch, stretch),
            (&mut strip.name, 1.0),
        ] {
            value.snap(at);
        }
        self.opening.titled.snap(0.0);
    }

    pub(crate) fn band(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let (sizes, is_open) = (self.sizes, self.is_open());
        let (top, seen) = (self.strips_top(), self.strips_seen());
        let count = self.strips.all.len();
        let now = Instant::now();
        let strips: Vec<_> = (0..count)
            .map(|at| {
                let strip = &self.strips.all[at];
                let (x, width) = self.strips.now(at, sizes.width);
                let gap = if at == 0 { 0.0 } else { GAP.min(width) };
                let there = self.entrance.at(at, count, now, window);
                let shade = strip.shade.at() * self.stage.at();
                let aspect = f64::from(sizes.picture / sizes.strips);
                let own = picture(("strip", strip.key as usize), &self.model, strip.cover.clone(), Detail::Large).aspect(aspect);
                let own = div().absolute().top_0().left(px((width - sizes.picture) / 2.0 - gap)).w(px(sizes.picture)).h_full().child(own);
                let dark = [(0.0, 0.9), (0.2, 0.76), (0.45, 0.46), (0.8, 0.0)];
                let shade = (shade > 0.0).then(|| {
                    let above = (sizes.strips - sizes.band) / 2.0;
                    let fades = fall(dark, sizes.band.into(), false).top(px(above));
                    // On as far as the strip goes, for as long as that can be seen.
                    let under = div().absolute().left_0().right_0().top(px(above + sizes.band)).bottom_0().bg(ground().opacity(dark[0].1));
                    div().absolute().inset_0().opacity(shade).child(fades).child(under)
                });
                div()
                    .absolute()
                    .left(px(x + gap))
                    .top(px(top + 46.0 * (1.0 - there)))
                    .w(px(width - gap))
                    .h(px(sizes.strips))
                    .overflow_hidden()
                    .opacity(there)
                    .child(own)
                    .children(shade)
            })
            .collect();
        let ear = div()
            .id("strips")
            .absolute()
            .left_0()
            .top(px(seen.0))
            .w_full()
            .h(px(seen.1))
            .hover_listener_mode(HoverListenerMode::InputModalityIndependent)
            .on_hover(cx.listener(|own, on: &bool, _, cx| {
                own.over.strips = *on;
                cx.notify();
            }))
            .on_mouse_move(cx.listener(|_, _, _, cx| cx.notify()))
            .on_click(cx.listener(|own, event: &ClickEvent, _, cx| {
                if let Some(at) = own.strips.hit(event.position().x.into(), &own.sizes) {
                    own.pick(own.strips.all[at].key, event.modifiers().platform, cx);
                }
            }));
        let ear = if self.strips.over.is_some_and(|at| is_open || !self.strips.is_picked(at)) { ear.cursor_pointer() } else { ear };
        let names: Vec<_> = (0..count).flat_map(|at| self.names(at, cx)).collect();
        let whole = div().absolute().inset_0().children(strips).child(ear).children(names).children(self.parts_button(cx));
        whole.into_any_element()
    }

    /// The large name of a picked one, and what a slim one says under the pointer.
    fn names(&self, at: usize, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (sizes, strip) = (self.sizes, &self.strips.all[at]);
        let mut all = Vec::new();
        if strip.name.at() > 0.0 {
            let name = poster(strip.style.name.clone(), strip.size.at(), strip.stretch.at());
            let own = div().absolute().left(px(strip.at.0.at())).top(px(strip.at.1.at())).opacity(strip.name.at()).child(name);
            all.push(own.into_any_element());
        }
        let near = strip.near.at();
        if near > 0.0 {
            let (x, width) = self.strips.now(at, sizes.width);
            let name = sans(text::LABEL).font_weight(FontWeight::SEMIBOLD).max_w_full().truncate().child(strip.style.name.clone());
            let row = div().absolute().left(px(x)).w(px(width)).top(px(sizes.band - 66.0)).px(px(8.0)).flex().justify_center();
            all.push(row.opacity(near).child(name).into_any_element());
            // It stays where it is as long as the pointer is in there, so it can be hit.
            let rest = self.strips.rest(&sizes);
            let is_edge = at == 0 || at + 1 == self.strips.all.len();
            let middle = if is_edge { x + width / 2.0 } else { (rest[at] + rest[at + 1]) / 2.0 };
            let key = strip.key;
            let with = button(("with", key as usize), "Take both together (⌘-click)").small().icon(Icon::Plus).icon_only();
            let with = with.on_click(cx.listener(move |own, _, _, cx| {
                cx.stop_propagation();
                own.pick(key, true, cx);
            }));
            all.push(div().absolute().left(px(middle - 16.0)).top(px(sizes.band - 42.0)).opacity(near).child(with).into_any_element());
        }
        all
    }

    /// "Change what it is made of", at the end of the strip that is picked.
    fn parts_button(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let seen = self.parts_seen.at();
        let at = self.strips.place(*self.strips.picked.last()?).filter(|_| seen > 0.0)?;
        let (x, width) = self.strips.now(at, self.sizes.width);
        let own = button("parts", "Change what it is made of").icon(Icon::Sliders).icon_only().on_click(cx.listener(|own, _, _, cx| {
            cx.stop_propagation();
            own.open_desk(cx);
        }));
        let right = if self.sizes.is_small { 10.0 } else { 16.0 };
        let own = div().absolute().left(px(x + width - 38.0 - right)).top(px(self.sizes.band - 51.0)).opacity(seen).child(own);
        Some(own.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).into_any_element())
    }
}
