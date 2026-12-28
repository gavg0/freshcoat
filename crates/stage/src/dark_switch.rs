//! "Only dark pictures in dark mode", in the page's bar. Pointing at it shows what dark mode would leave out.

use std::time::Duration;

use freshcoat_kit::{SunLight, WallpaperCollection};
use freshcoat_model::DarkText;
use freshcoat_ui::{FADE, Follow, Icon, Presence, fg, icon, look, panel, sans, text, toggle};
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled,
    Task, Window, div, prelude::FluentBuilder, px,
};

use crate::{
    bar::HEIGHT,
    head::NARROW,
    page::{Scene, StagePage, after},
    parts::swap,
};

const TITLE: &str = "Only dark pictures in dark mode";
const MOMENT: Duration = Duration::from_millis(120);

pub(crate) struct State {
    hover: bool,
    /// You just switched it off: what it would do doesn't come up again before the mouse was elsewhere.
    is_quiet: bool,
    waiting: Option<Task<()>>,
    note: Presence,
    /// What the line said last. It stays, paler, while a new picture is being measured.
    said: SharedString,
    known: Follow,
}

impl Default for State {
    fn default() -> Self {
        Self {
            hover: false,
            is_quiet: false,
            waiting: None,
            note: Presence::new(false, FADE),
            said: SharedString::default(),
            known: Follow::new(1.0, FADE),
        }
    }
}

impl StagePage {
    pub(crate) fn point_at_switch(&mut self, on: bool, cx: &mut Context<Self>) {
        self.dark.hover = on;
        self.dark.note.show(on);
        if !on {
            (self.asks_dark, self.dark.is_quiet, self.dark.waiting) = (false, false, None);
        } else if !self.dark.is_quiet {
            self.dark.waiting = Some(after(MOMENT, cx, |own, _| own.asks_dark = own.dark.hover));
        }
        cx.notify();
    }

    fn switch_dark(&mut self, on: bool, cx: &mut Context<Self>) {
        let id = self.id.clone();
        self.model.update(cx, |model, cx| model.set_dark_only(on, &id, cx));
        (self.dark.is_quiet, self.asks_dark, self.dark.waiting) = (!on, on && self.dark.hover, None);
        cx.notify();
    }

    pub(crate) fn dark_switch(
        &mut self,
        stored: &WallpaperCollection,
        scene: &Scene,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let page = cx.entity();
        let model = self.model.read(cx);
        let (on, total) = (stored.dark_only, scene.all.shows().len());
        let night = || scene.all.sun_slot(SunLight::Night).and_then(|night| model.slot_is_dark(&night)) == Some(true);
        let count = model.dark_count(stored);
        if let Some(dark) = count {
            self.dark.said = DarkText::row(stored.mode, on, dark, total, night()).into();
        }
        self.dark.known.to(if count.is_some() { 1.0 } else { 0.4 });
        let (note, known) = (self.dark.note.now(window).min(1.0), self.dark.known.now(window));
        let is_short = scene.frame.wide < NARROW;
        let line = div().absolute().top(px(HEIGHT + 8.0)).right_0().opacity(note).child(
            panel().strong().radius(look::RADIUS).px(px(14.0)).py(px(9.0)).child(
                sans(text::LABEL)
                    .flex()
                    .flex_col()
                    .gap(px(1.0))
                    .whitespace_nowrap()
                    .when(is_short, |el| el.child(div().font_weight(FontWeight::MEDIUM).child(TITLE)))
                    .child(div().text_color(fg().opacity(0.8)).opacity(known).child(swap("dark-line", self.dark.said.clone()))),
            ),
        );
        div()
            .id("dark-switch")
            .relative()
            .flex_none()
            .occlude()
            .on_hover(cx.listener(|own, on: &bool, _, cx| own.point_at_switch(*on, cx)))
            .child(panel().radius(HEIGHT / 2.0).h(px(HEIGHT)).pl(px(16.0)).pr(px(10.0)).flex().items_center().gap(px(10.0)).children([
                icon(Icon::MoonFill, 15.0).text_color(fg().opacity(0.86)).into_any_element(),
                if is_short {
                    div().into_any_element()
                } else {
                    let words = sans(text::BODY).font_weight(FontWeight::MEDIUM).whitespace_nowrap();
                    words.child(TITLE).into_any_element()
                },
                toggle("dark-only", on).on_change(move |on, _, cx| page.update(cx, |own, cx| own.switch_dark(on, cx))).into_any_element(),
            ]))
            .when(note > 0.0, |el| el.child(line))
            .into_any_element()
    }
}
