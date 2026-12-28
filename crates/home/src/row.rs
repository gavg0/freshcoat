//! The filters and the colours. Scrolled down the row stays at the top, thin, with the names of the three tools.

use freshcoat_ui::{
    fg, ground, lights, mix,
    motion::{lerp, smoothstep},
    muted, poster,
    poster::WIDE,
    poster_width, segmented, swatch,
    theme::hues,
    touch, wire,
};
use freshcoat_wall::{Filter, HUES, Only, hue_title, parts::fall};
use gpui::{Context, Div, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px};

use crate::{
    HomePage, Tool,
    layout::{BAR, Row, Stage},
};

/// What the row has to know about the wall.
#[derive(Clone, Debug, Default)]
pub struct Fits {
    /// Something has this colour.
    pub hues: [bool; 8],
    pub is_empty: bool,
}

impl HomePage {
    /// `much` is how thin it is, from 0 to 1.
    pub(crate) fn row(&mut self, stage: &Stage, row: &Row, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let scrolled = self.scroll.y() as f32;
        let (top, much) = Row::stand(stage, scrolled);
        // The filters make room first, then the names come.
        let (moved, shown) = (smoothstep(0.0, 0.66, much), smoothstep(0.62, 1.0, much));
        let under = smoothstep(4.0, 34.0, scrolled - (Row::top(stage) - Row::STAYS));
        let names: f32 = Tool::ALL.iter().map(|tool| poster_width(tool.title(), row.name, WIDE) + row.apart).sum();
        let filter = self.wall.read(cx).memory.filter.clone();
        let from = row.side.max(lights::end(window) + Row::AWAY);
        let left = lerp(row.side, from + names + 4.0, moved);
        let right = lerp(row.side, row.gear, moved);

        let ground_of = (under > 0.0).then(|| {
            let edge = fall([(0.0, 0.97), (0.45, 0.5), (1.0, 0.0)], 22.0, true).top(px(BAR));
            let bar = div().absolute().top_0().left_0().w_full().h(px(BAR)).bg(ground().opacity(0.97)).block_mouse_except_scroll();
            div().absolute().inset_0().opacity(under).child(bar).child(edge)
        });
        let is_ready = shown > 0.6;
        let titles: Vec<_> = Tool::ALL
            .into_iter()
            .map(|tool| {
                let (own, now) = touch(("bar", tool.index()), self.tools.open == tool, false, window, cx);
                let name = poster(tool.title(), row.name, WIDE).color(mix(muted(), fg(), now.hover.max(now.on)));
                let el = div()
                    .id(("bar", tool.index()))
                    .h(px(Row::HEIGHT))
                    .pr(px(row.apart))
                    .pt(px(0.1 * row.name))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .child(name);
                wire(el, &own, !is_ready).when(is_ready, |el| el.on_click(cx.listener(move |own, _, _, cx| own.come_back_to(tool, cx))))
            })
            .collect();
        let titles = (shown > 0.0)
            .then(|| div().absolute().left(px(from)).top(px(top + 8.0 * (1.0 - shown))).flex().opacity(shown).children(titles));

        let chosen = Only::ALL.iter().position(|only| *only == filter.only).unwrap_or(0);
        let own = self.own.clone();
        let picks = move |index: usize, _: &mut Window, cx: &mut gpui::App| {
            own.update(cx, |own, cx| own.filter(cx, |filter| filter.only = Only::ALL[index.min(2)])).ok();
        };
        let kinds = segmented("only", Only::ALL.map(Only::title), chosen, picks).bright().disabled(self.fits.is_empty);
        let kinds = if row.is_tight { kinds.tight() } else { kinds.tall() };
        let kinds = div().absolute().left(px(left)).top(px(top)).h(px(Row::HEIGHT)).flex().items_center().child(kinds);

        let dots: Vec<_> = HUES
            .into_iter()
            .zip(hues())
            .enumerate()
            .map(|(index, (hue, color))| {
                let is_on = filter.hue == Some(hue);
                let is_out = !self.fits.hues[index] && !is_on;
                // Next to a chosen one the others step back.
                let (_, back) = touch(("hue-back", index), filter.hue.is_some() && !is_on, false, window, cx);
                let own = self.own.clone();
                let picks = move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut gpui::App| {
                    let pick = |filter: &mut Filter| filter.hue = (!is_on).then_some(hue);
                    own.update(cx, |own, cx| own.filter(cx, pick)).ok();
                };
                let dot = swatch(("hue", index), color).dot(row.dot).on(is_on).disabled(is_out || self.fits.is_empty);
                div().flex_none().opacity(1.0 - 0.56 * back.on).child(dot.tip(hue_title(hue)).on_click(picks))
            })
            .collect();
        let dots = div().absolute().right(px(right)).top(px(top)).h(px(Row::HEIGHT)).flex().items_center().gap(px(row.gap)).children(dots);
        div()
            .absolute()
            .top_0()
            .left_0()
            .w_full()
            .h(px((top + Row::HEIGHT).max(BAR + 22.0)))
            .children(ground_of)
            .children(titles)
            .child(kinds)
            .child(dots)
    }

    fn filter(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Filter)) {
        self.wall.update(cx, |wall, cx| {
            let mut next = wall.memory.filter.clone();
            change(&mut next);
            wall.set_filter(next, cx);
        });
        cx.notify();
    }

    pub(crate) fn show_everything(&mut self, cx: &mut Context<Self>) {
        self.filter(cx, |filter| *filter = Filter::default());
    }

    /// Back up, with this tool open.
    fn come_back_to(&mut self, tool: Tool, cx: &mut Context<Self>) {
        self.tools.aim.sleep();
        self.open_tool(tool, cx);
        self.glide_to(0.0, cx);
    }
}
