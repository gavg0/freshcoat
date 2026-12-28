//! How the question looks: one thing large with its cover, several as rows.

use freshcoat_ui::{Icon, button, divider, fg, ground, hot, icon, look, mono, panel, poster, sans, scroller, space, text};
use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Render, Styled, Window, div,
    prelude::FluentBuilder, px,
};

use super::{
    ImportSheet,
    covers::{Seen, tile},
    files::{Brought, Inside, LOOKS, Thing},
};
use crate::settings::{library::size, parts::PAD};

const WIDTH: f32 = 460.0;
pub(super) const ROOM: f32 = WIDTH - 2.0 * PAD;
/// Of a row.
const COVER: (f32, f32) = (96.0, 60.0);
/// Half a row looks out at the bottom, so it is clear that there are more.
const ROWS: f32 = 5.0 * (COVER.1 + space::S) + COVER.1 / 2.0;

/// What is wrong with a file, or what stays out of it.
fn remark(inside: &Inside) -> Option<String> {
    if inside.known.is_some() {
        return Some("It is in your library already".to_owned());
    }
    if inside.unreadable > 0 {
        return Some(format!("{} from a newer Freshcoat stay out", inside.unreadable));
    }
    match &inside.shapes[..] {
        [] => None,
        [one] => Some(format!("It brings a shape of its own, {one}. You are asked about it next.")),
        many => Some(format!("It brings {} shapes of its own. You are asked about them next.", many.len())),
    }
}

fn quiet(line: impl Into<gpui::SharedString>) -> Div {
    sans(text::LABEL).line_clamp(2).text_ellipsis().text_color(fg().opacity(0.72)).child(line.into())
}

impl ImportSheet {
    /// The cover, what else it shows, its name and how much it is.
    fn large(&mut self, brought: &Brought, thing: &Thing, window: &Window) -> Div {
        let bytes = brought.inside.as_ref().map(|inside| size(inside.bytes)).unwrap_or_default();
        let place = |index| (brought.file.clone(), 0, index);
        let cover = tile(&self.covers.seen(&place(0), window), look::TILE_RADIUS).w(px(ROOM)).h(px(ROOM * 10.0 / 16.0));
        let more = thing.slots.len().min(LOOKS).saturating_sub(1);
        let wide = (ROOM - look::STRIP_GAP * (LOOKS - 2) as f32) / (LOOKS - 1) as f32;
        let small =
            |own: &mut Self, index| tile(&own.covers.seen(&place(index + 1), window), look::STRIP_RADIUS).w(px(wide)).h(px(wide / 1.6));
        let strip: Vec<_> = (0..more).map(|index| small(self, index)).collect();
        let remark = brought.inside.as_ref().ok().and_then(remark);
        div()
            .flex()
            .flex_col()
            .gap(px(look::STRIP_GAP))
            .child(cover)
            .when(more > 0, |el| el.child(div().flex().gap(px(look::STRIP_GAP)).children(strip)))
            .child(
                div()
                    .pt(px(space::S))
                    .flex()
                    .flex_col()
                    .gap(px(space::XXS))
                    .child(poster(thing.name.clone(), 34.0, 118.0).fit(ROOM))
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .items_baseline()
                            .gap(px(space::M))
                            .child(sans(text::BODY).text_color(fg().opacity(0.8)).child(thing.line.clone()))
                            .child(mono(text::META).flex_none().text_color(fg().opacity(0.6)).child(bytes)),
                    )
                    .children(remark.map(quiet)),
            )
    }

    /// Every collection in every file, and what is wrong with the files that can't be read.
    fn rows(&mut self, window: &Window) -> Vec<Row> {
        let mut rows = Vec::new();
        for brought in self.files.clone().iter() {
            let Ok(inside) = &brought.inside else {
                let line = brought.inside.as_ref().err().cloned().unwrap_or_default();
                rows.push(Row { sign: Some(Icon::Warning), name: brought.name.clone(), line, ..Row::default() });
                continue;
            };
            if inside.things.is_empty() {
                rows.push(Row { sign: Some(Icon::Photos), name: brought.name.clone(), line: inside.count(), ..Row::default() });
            }
            for (at, thing) in inside.things.iter().enumerate() {
                let cover = self.covers.seen(&(brought.file.clone(), at, 0), window);
                rows.push(Row { sign: None, cover, name: thing.name.clone(), line: thing.line.clone(), remark: remark(inside) });
            }
        }
        rows
    }

    fn buttons(&self, cx: &mut Context<Self>) -> Div {
        let is_nothing = self.is_nothing();
        let close = cx.listener(|own, _, _, cx| {
            if !own.adding {
                own.leave(cx)
            }
        });
        let cancel = button("import-cancel", if is_nothing { "Close" } else { "Cancel" }).disabled(self.adding).on_click(close);
        let el = div().flex().justify_end().gap(px(space::XS)).child(cancel);
        if is_nothing {
            let show = button("import-show", "Show it").main().on_click(cx.listener(|own, _, _, cx| own.show_known(cx)));
            return el.when(self.known().is_some(), |el| el.child(show));
        }
        let can_add = self.can_add();
        let (add, set) = match (self.adding, self.sets) {
            (true, false) => ("Adding…", "Add and put it on"),
            (true, true) => ("Add", "Adding…"),
            _ => ("Add", "Add and put it on"),
        };
        el.when(self.can_set() || self.sets, |el| {
            el.child(button("import-set", set).disabled(!can_add).on_click(cx.listener(|own, _, _, cx| own.add_and_set(cx))))
        })
        .child(button("import-add", add).main().disabled(!can_add).on_click(cx.listener(|own, _, _, cx| own.add(cx))))
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            // A yes to a shape takes a click: Enter is what adds the file, and nobody should give both at once.
            "escape" if self.question.is_some() => self.not_now(cx),
            _ if self.question.is_some() => return,
            "escape" if !self.adding => self.leave(cx),
            "enter" if self.can_add() => self.add(cx),
            "enter" if self.is_nothing() && self.known().is_some() => self.show_known(cx),
            "enter" if self.is_nothing() => self.leave(cx),
            _ => return,
        }
        cx.stop_propagation();
    }
}

#[derive(Clone, Default)]
pub(super) struct Row {
    /// Instead of a cover.
    pub sign: Option<Icon>,
    pub cover: Seen,
    pub name: String,
    pub line: String,
    pub remark: Option<String>,
}

impl Row {
    pub fn draw(&self) -> Div {
        let sign = self.sign.map(|sign| {
            let color = if sign == Icon::Warning { hot() } else { fg().opacity(0.6) };
            div().absolute().inset_0().flex().items_center().justify_center().child(icon(sign, 18.0).text_color(color))
        });
        let cover = tile(&self.cover, look::STRIP_RADIUS).flex_none().w(px(COVER.0)).h(px(COVER.1)).children(sign);
        div().flex().items_center().gap(px(space::M)).child(cover).child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(sans(text::BODY).font_weight(FontWeight::MEDIUM).truncate().child(self.name.clone()))
                .child(quiet(self.line.clone()))
                .children(self.remark.clone().map(quiet)),
        )
    }
}

impl Render for ImportSheet {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = self.shown.now(window);
        let only = self.only().map(|(brought, thing)| (brought.clone(), thing.clone()));
        let asked = self.asked(window, cx);
        let is_asked = asked.is_some();
        let what: AnyElement = match only {
            _ if is_asked => div().children(asked).into_any_element(),
            Some((brought, thing)) => self.large(&brought, &thing, window).into_any_element(),
            None => {
                let rows = self.rows(window);
                let count = rows.len();
                let list = scroller("import-files").items(count, move |i| rows[i].draw()).gap(space::S).max_h(px(ROWS));
                let title = poster(self.title(), 26.0, 118.0);
                div().flex().flex_col().gap(px(space::M)).child(title).when(count > 0, |el| el.child(list)).into_any_element()
            }
        };
        div()
            .id("import")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .absolute()
            .inset_0()
            .occlude()
            .opacity(shown)
            .bg(ground().opacity(0.55))
            .flex()
            .items_center()
            .justify_center()
            .child(
                // Solid under the glass: a page's title must not show through.
                div().relative().top(px(8.0 * (1.0 - shown))).rounded(px(look::PANEL_RADIUS)).bg(ground()).child(
                    panel()
                        .strong()
                        .w(px(WIDTH))
                        .flex()
                        .flex_col()
                        .gap(px(space::M))
                        .p(px(PAD))
                        .child(what)
                        .child(divider())
                        .child(if is_asked { self.answers(cx) } else { self.buttons(cx) }),
                ),
            )
    }
}
