//! What Freshcoat is made of and under which terms. `licences/make.py` gathers it.

use std::{ops::Range, sync::LazyLock};

use freshcoat_ui::{FADE, Follow, Icon, button, divider, fg, mono, panel, sans, space, text};
use gpui::{
    Context, EventEmitter, FocusHandle, FontWeight, InteractiveElement, IntoElement, ParentElement, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, UniformListScrollHandle, Window, div, prelude::FluentBuilder, px, uniform_list,
};
use serde::Deserialize;

use super::pick::pick;

#[derive(Default, Deserialize)]
struct Gathered {
    texts: Vec<SharedString>,
    rows: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    name: SharedString,
    detail: SharedString,
    licence: SharedString,
    text: usize,
    /// Named before all the crates.
    main: bool,
}

static GATHERED: LazyLock<Gathered> =
    LazyLock::new(|| serde_json::from_str(include_str!("../../assets/licences.json")).unwrap_or_default());

const ROW: f32 = 52.0;

pub struct Close;

pub struct Licences {
    chosen: usize,
    list: UniformListScrollHandle,
    page: ScrollHandle,
    fade: Follow,
    pub focus: FocusHandle,
}

impl EventEmitter<Close> for Licences {}

impl Licences {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            chosen: 0,
            list: UniformListScrollHandle::new(),
            page: ScrollHandle::new(),
            fade: Follow::new(1.0, FADE),
            focus: cx.focus_handle(),
        }
    }

    fn choose(&mut self, i: usize, cx: &mut Context<Self>) {
        let i = i.min(GATHERED.rows.len().saturating_sub(1));
        if i != self.chosen {
            self.chosen = i;
            self.page.set_offset(gpui::Point::default());
            self.fade.snap(0.0);
            self.fade.to(1.0);
            self.list.scroll_to_item(i, gpui::ScrollStrategy::Nearest);
            cx.notify();
        }
    }

    fn press(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        match key {
            "down" => self.choose(self.chosen + 1, cx),
            "up" => self.choose(self.chosen.saturating_sub(1), cx),
            "escape" => cx.emit(Close),
            _ => return false,
        }
        true
    }

    fn rows(&mut self, range: Range<usize>, _: &mut Window, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        range
            .filter_map(|i| {
                let row = GATHERED.rows.get(i)?;
                let choose = cx.listener(move |own, _, window, cx| {
                    window.focus(&own.focus, cx);
                    own.choose(i, cx);
                });
                let name = sans(text::BODY).when(row.main, |el| el.font_weight(FontWeight::MEDIUM)).truncate().child(row.name.clone());
                let about = sans(text::META).text_color(fg().opacity(0.62)).truncate().child(format!("{}, {}", row.detail, row.licence));
                let el = div().h(px(ROW)).pb(px(2.0)).child(pick(("licence", i), choose).on(i == self.chosen).child(name).child(about));
                Some(el.into_any_element())
            })
            .collect()
    }
}

impl Render for Licences {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = self.fade.now(window);
        let row = GATHERED.rows.get(self.chosen);
        let words = row.and_then(|row| GATHERED.texts.get(row.text)).cloned().unwrap_or_default();
        div()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|own, event: &gpui::KeyDownEvent, _, cx| {
                if own.press(&event.keystroke.key, cx) {
                    cx.stop_propagation();
                }
            }))
            .size_full()
            .flex()
            .flex_col()
            .gap(px(space::M))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::M))
                    .child(
                        button("licences-back", "Settings")
                            .small()
                            .icon(Icon::ChevronLeft)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(Close))),
                    )
                    .child(
                        sans(text::BODY).text_color(fg().opacity(0.78)).child("Freshcoat is made with the work of many others. Thank you."),
                    ),
            )
            .child(
                panel()
                    .strong()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(div().w(px(320.0)).flex_none().h_full().p(px(space::M)).child(
                        uniform_list("licence-list", GATHERED.rows.len(), cx.processor(Self::rows)).track_scroll(&self.list).size_full(),
                    ))
                    .child(div().flex_none().w(px(1.0)).h_full().bg(fg().opacity(0.12)))
                    .child(
                        div()
                            .id("licence-text")
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.page)
                            .p(px(super::parts::PAD))
                            .child(
                                div()
                                    .opacity(shown)
                                    .flex()
                                    .flex_col()
                                    .gap(px(space::M))
                                    .children(row.map(|row| {
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(3.0))
                                            .child(sans(17.0).font_weight(FontWeight::SEMIBOLD).child(row.name.clone()))
                                            .child(sans(text::LABEL).text_color(fg().opacity(0.68)).child(row.licence.clone()))
                                    }))
                                    .child(divider())
                                    .child(mono(text::META).text_color(fg().opacity(0.82)).child(words)),
                            ),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_has_a_text() {
        assert!(GATHERED.rows.len() > 100);
        for row in &GATHERED.rows {
            assert!(GATHERED.texts.get(row.text).is_some_and(|text| !text.trim().is_empty()), "{}", row.name);
        }
        for name in ["Freshcoat", "bezel", "Lucide", "Anybody", "IBM Plex", "Hash without Sine", "Inigo Quilez"] {
            assert!(GATHERED.rows.iter().any(|row| row.main && row.name.contains(name)), "{name}");
        }
    }
}
