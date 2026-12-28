use freshcoat_ui::{
    FADE, Follow, Icon, Many, Presence, SNAPPY, SOFT, SPRING, button, drag_strip, look,
    motion::{Glide, glide, grow},
    picture_edge, sans, scroller, text, theme,
};
use gpui::{Context, InteractiveElement, IntoElement, ParentElement, Render, StatefulInteractiveElement, Styled, Window, div, px};

use crate::{column, part, picture, row};

pub struct Moving {
    dots: Vec<Follow>,
    there: bool,
    busy: bool,
    order: Vec<usize>,
    next: usize,
    seen: Many<usize>,
    more: Presence,
    picked: usize,
}

impl Default for Moving {
    fn default() -> Self {
        let mut seen = Many::new(FADE);
        (0..5).for_each(|i| seen.snap(i, 1.0));
        Self {
            dots: (0..40).map(|i| Follow::new(0.0, [SPRING, SNAPPY, SOFT, FADE][i % 4])).collect(),
            there: false,
            busy: false,
            order: (0..5).collect(),
            next: 5,
            seen,
            more: Presence::new(false, FADE),
            picked: 1,
        }
    }
}

impl Moving {
    /// All of them there and back until it is told to stop.
    pub fn run(&mut self, busy: bool, cx: &mut Context<Self>) {
        self.busy = busy;
        cx.notify();
    }

    fn go(&mut self) {
        self.there = !self.there;
        let to = f32::from(self.there);
        self.dots.iter_mut().for_each(|dot| dot.to(to));
    }
}

impl Render for Moving {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.busy && self.dots.iter().any(|dot| !dot.is_moving()) {
            self.go();
        }
        let lanes = column(5.0).relative().children(self.dots.iter_mut().enumerate().map(|(i, dot)| {
            let at = dot.now(window);
            let color = [theme::warn(), theme::safe(), theme::info(), theme::hot()][i % 4];
            div().h(px(9.0)).rounded(px(4.5)).bg(theme::fg().opacity(0.06)).child(
                div()
                    .relative()
                    .left(px(20.0 + at * 330.0))
                    .w(px(26.0 + 18.0 * at))
                    .h(px(9.0))
                    .rounded(px(4.5))
                    .bg(color.opacity(0.6 + 0.4 * at.clamp(0.0, 1.0))),
            )
        }));

        let gone: Vec<usize> = self.order.iter().copied().filter(|i| self.seen.at(i).is_none()).collect();
        self.order.retain(|i| !gone.contains(i));
        let list = self.order.clone().into_iter().map(|i| {
            let much = self.seen.now(&i, window).unwrap_or(0.0);
            let leaving = self.seen.is_leaving(&i);
            grow(
                ("line", i),
                div().pb(px(6.0)).child(
                    row()
                        .id(i)
                        .h(px(44.0))
                        .px(px(8.0))
                        .rounded(px(look::RADIUS))
                        .bg(theme::fg().opacity(0.07))
                        .opacity(much)
                        .child(picture(i).size(px(30.0)).rounded(px(8.0)))
                        .child(sans(text::BODY).flex_1().child(format!("Picture {}", i + 1)))
                        .child(button(("away", i), "Take out").quiet().small().icon(Icon::Xmark).icon_only().on_click(cx.listener(
                            move |own, _, _, cx| {
                                own.seen.leave(&i, 0.0);
                                cx.notify();
                            },
                        ))),
                ),
            )
            .shown(!leaving)
            .entering()
        });
        let list = column(0.0).children(list.collect::<Vec<_>>());

        let more = self.more.now(window);
        let tiles = Glide::room(
            div()
                .flex()
                .flex_wrap()
                .gap(px(8.0))
                .children(self.order.iter().map(|i| glide(("tile", *i), picture(*i).size(px(52.0)).rounded(px(look::STRIP_RADIUS))))),
        );
        let picked = self.picked;
        let own = cx.entity();
        div()
            .size_full()
            .flex()
            .gap(px(look::GAP))
            .child(
                column(look::GAP).w(px(452.0)).flex_none().child(part("Forty springs", lanes)).child(
                    row()
                        .child(button("go", "There and back").main().on_click(cx.listener(|own, _, _, cx| {
                            own.go();
                            cx.notify();
                        })))
                        .child(button("busy", "Without end").on(self.busy).on_click(cx.listener(|own, _, _, cx| own.run(!own.busy, cx)))),
                ),
            )
            .child(
                column(look::GAP)
                    .flex_1()
                    .min_w_0()
                    .child(part(
                        "A list that changes",
                        column(10.0)
                            .child(list)
                            .child(tiles)
                            .child(
                                row()
                                    .child(button("add", "Add").small().icon(Icon::Plus).on_click(cx.listener(|own, _, _, cx| {
                                        own.order.insert(0, own.next);
                                        own.seen.enter(own.next, 0.0, 1.0);
                                        own.next += 1;
                                        cx.notify();
                                    })))
                                    .child(button("turn", "Turn round").small().icon(Icon::Shuffle).on_click(cx.listener(
                                        |own, _, _, cx| {
                                            own.order.reverse();
                                            cx.notify();
                                        },
                                    )))
                                    .child(button("more", "More").small().on(self.more.is_shown()).on_click(cx.listener(
                                        |own, _, _, cx| {
                                            own.more.toggle();
                                            cx.notify();
                                        },
                                    ))),
                            )
                            .child(
                                grow(
                                    "words",
                                    div().opacity(more).child(
                                        sans(text::LABEL).child("A line that comes and goes, and everything under it makes room for it."),
                                    ),
                                )
                                .shown(self.more.is_shown()),
                            ),
                    ))
                    .child(part(
                        "A strip to pull",
                        drag_strip("strip").pad(4.0).items(24, move |i| {
                            let own = own.clone();
                            picture(i)
                                .id(i)
                                .relative()
                                .w(px(108.0))
                                .h(px(68.0))
                                .rounded(px(look::STRIP_RADIUS))
                                .child(picture_edge(look::STRIP_RADIUS, f32::from(picked == i)))
                                .on_click(move |_, _, cx| {
                                    own.update(cx, |own, cx| {
                                        own.picked = i;
                                        cx.notify();
                                    })
                                })
                        }),
                    )),
            )
            .child(column(look::GAP).w(px(300.0)).flex_none().h_full().child(part(
                "A list to scroll",
                scroller("rows").h(px(590.0)).gap(8.0).items(30, |i| {
                    row()
                        .h(px(52.0))
                        .child(picture(i).w(px(72.0)).h(px(48.0)).rounded(px(8.0)))
                        .child(sans(text::BODY).child(format!("Picture {}", i + 1)))
                }),
            )))
    }
}
