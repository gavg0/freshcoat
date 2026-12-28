//! Before a style is picked: the title says what the pointer is on, and under the strips stands what is there already.

use freshcoat_kit::RGB;
use freshcoat_model::{Detail, picture};
use freshcoat_ui::{Follow, HOVER, Icon, Many, button, clip, dot, fg, mix, motion::Motion, muted, picture_edge, poster, sans, text};
use freshcoat_wall::parts::text_width;
use gpui::{
    AnyElement, App, Context, FontWeight, HoverListenerMode, Hsla, InteractiveElement, IntoElement, ParentElement, Rgba, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::{page::StylesPage, words::Fading, yours::Own};

const TITLE: &str = "Pick a style";
const LEAD: &str = "New pictures are made in it, and the good ones become your collection.";

pub(crate) fn color(own: RGB) -> Hsla {
    Rgba { r: own.r, g: own.g, b: own.b, a: 1.0 }.into()
}

pub(crate) struct Opening {
    title: Fading,
    lead: Fading,
    /// Everything but the title, which the name of the picked strip takes over at once.
    pub seen: Follow,
    pub titled: Follow,
    own: Many<usize>,
}

impl Default for Opening {
    fn default() -> Self {
        let seen = Follow::new(1.0, Motion::EaseOut(0.24));
        Self { title: Fading::default(), lead: Fading::default(), seen, titled: seen, own: Many::new(HOVER) }
    }
}

impl Opening {
    /// The page began on the wall.
    pub fn gone(&mut self) {
        self.seen.snap(0.0);
        self.titled.snap(0.0);
    }
}

impl StylesPage {
    pub(crate) fn opening(&mut self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let is_open = self.is_open();
        self.opening.seen.to(f32::from(is_open));
        self.opening.titled.to(f32::from(is_open));
        let (seen, titled) = (self.opening.seen.now(window), self.opening.titled.now(window));
        if seen == 0.0 && titled == 0.0 && !is_open {
            return None;
        }
        if is_open {
            let own = self.over.own.and_then(|at| self.yours.get(at)).map(|own| (own.name.clone(), own.line.clone()));
            let strip = self.strips.over.map(|at| &self.strips.all[at].style);
            let strip = strip.map(|style| (SharedString::from(style.name.clone()), SharedString::from(style.line)));
            let (title, lead) = own.or(strip).unwrap_or((TITLE.into(), LEAD.into()));
            self.opening.title.say(title);
            self.opening.lead.say(lead);
        }
        let sizes = self.sizes;
        let leads = self.opening.lead.now(window).into_iter().map(|(words, much)| {
            let line = sans(sizes.lead).absolute().top_0().left_0().w(px(sizes.width - 2.0 * sizes.side)).truncate();
            line.text_color(muted()).opacity(much * seen).child(words)
        });
        let lead = div().absolute().left(px(sizes.side)).top(px(sizes.lead_y)).children(leads);
        let labels = div().opacity(seen).children(self.labels(window));
        let yours = self.yours_row(window, cx);
        let whole = div().absolute().inset_0().child(lead).child(labels).child(div().absolute().inset_0().opacity(seen).child(yours));
        Some(whole.into_any_element())
    }

    /// Drawn above the frame: the shadow of the way back would lie on its tall letters.
    pub(crate) fn opening_title(&mut self, window: &Window) -> Option<AnyElement> {
        let (sizes, titled) = (self.sizes, self.opening.titled.at());
        if titled == 0.0 {
            return None;
        }
        let titles = self.opening.title.now(window).into_iter().map(|(words, much)| {
            let words = poster(words, sizes.title, sizes.stretch()).fit(sizes.width - 2.0 * sizes.side);
            div().absolute().top_0().left_0().opacity(much * titled).child(words)
        });
        let title = div().absolute().left(px(sizes.side - 3.0)).top(px(sizes.title_y)).children(titles);
        Some(title.into_any_element())
    }

    /// The names under the strips, as long as they fit.
    fn labels(&self, window: &Window) -> Vec<AnyElement> {
        let sizes = self.sizes;
        if sizes.is_small {
            return Vec::new();
        }
        let label = |at: usize| {
            let strip = &self.strips.all[at];
            let (x, width) = self.strips.now(at, sizes.width);
            let room = width - 4.0 - text_width(&strip.style.name, text::LABEL, FontWeight::MEDIUM, window) as f32;
            let line = sans(text::LABEL).absolute().left(px(x + 4.0)).top(px(sizes.strips_y + sizes.strips + 9.0)).whitespace_nowrap();
            let line = line.font_weight(FontWeight::MEDIUM).text_color(mix(muted(), fg(), strip.label.at()));
            line.opacity(((room - 2.0) / 10.0).clamp(0.0, 1.0)).child(strip.style.name.clone()).into_any_element()
        };
        (0..self.strips.all.len()).map(label).collect()
    }

    fn yours_row(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let sizes = self.sizes;
        let all: Vec<Own> = self.yours.iter().take(if sizes.is_small { 4 } else { 5 }).cloned().collect();
        let title = match &all[..] {
            [] => None,
            all if all.iter().any(Own::is_theirs) => Some("Or like one of yours"),
            _ => Some("Or like one of these"),
        };
        let all: Vec<_> = all.into_iter().enumerate().map(|(at, own)| self.own(at, own, window, cx)).collect();
        let is_alone = all.is_empty();
        let mix = button("mix-own", "Mix your own").icon(Icon::Sliders).on_click(cx.listener(|own, _, _, cx| own.open_desk(cx)));
        let mix = div().h(px(sizes.own)).flex().items_center().child(mix);
        div()
            .absolute()
            .left(px(sizes.side))
            .right(px(sizes.side))
            .bottom(px(sizes.own_end))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .children(title.map(|title| sans(text::LABEL).font_weight(FontWeight::SEMIBOLD).child(title)))
            .child(
                div().flex().gap(px(14.0)).h(px(sizes.own + 26.0)).children(all).children((!is_alone).then(|| div().flex_1())).child(mix),
            )
            .into_any_element()
    }

    fn own(&mut self, at: usize, own: Own, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let sizes = self.sizes;
        let hover = self.opening.own.now(&at, window).unwrap_or_default();
        let width = (sizes.own * if own.is_one() { 1.6 } else { 1.86 }).round();
        let last = own.faces.len() - 1;
        let faces = own.faces.iter().enumerate().map(|(face, recipe)| {
            let own = picture(("face", at * 10 + face), &self.model, recipe.clone(), Detail::Small);
            div().flex_1().h_full().min_w_0().mr(px(if face == last { 0.0 } else { 2.0 })).child(own)
        });
        let faces =
            div().relative().h(px(sizes.own)).child(clip(12.0, div().size_full().flex().children(faces))).child(picture_edge(12.0, hover));
        let name = div()
            .flex()
            .items_center()
            .gap(px(7.0))
            .children(own.is_on.then(|| dot(8.0)))
            .child(sans(text::LABEL).flex_1().min_w_0().truncate().text_color(mix(muted(), fg(), hover)).child(own.name.clone()));
        div()
            .id(("own", at))
            .flex_none()
            .w(px(width))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .cursor_pointer()
            .child(faces)
            .child(name)
            .hover_listener_mode(HoverListenerMode::InputModalityIndependent)
            .on_hover(cx.listener(move |own, on: &bool, _, cx| own.point_at_own(at, *on, cx)))
            .on_click(cx.listener(move |own, _, _, cx| own.pick_own(at, cx)))
            .into_any_element()
    }

    fn point_at_own(&mut self, at: usize, is_over: bool, cx: &mut Context<Self>) {
        if is_over {
            self.over.own = Some(at);
            self.opening.own.enter(at, 0.0, 1.0);
        } else {
            self.over.own = self.over.own.filter(|own| *own != at);
            self.opening.own.leave(&at, 0.0);
        }
        cx.notify();
    }
}

/// A value of its own that follows `to`, for what has nowhere to keep one.
pub(crate) fn eased(id: &'static str, to: f32, motion: Motion, window: &mut Window, cx: &mut App) -> f32 {
    let own = window.use_keyed_state(id, cx, |_, _| Follow::new(to, motion));
    own.update(cx, |own, _| {
        own.to(to);
        own.now(window)
    })
}
