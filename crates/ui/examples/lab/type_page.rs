use freshcoat_ui::{Icon, icon, look, mono, poster, poster_width, sans, slider, space, text, theme};
use gpui::{Context, IntoElement, ParentElement, Render, Styled, Window, div, px};

use crate::{column, part, row};

pub struct Kinds {
    width: f32,
    room: f32,
}

impl Default for Kinds {
    fn default() -> Self {
        Self { width: 118.0, room: 420.0 }
    }
}

impl Render for Kinds {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (width, room) = (cx.entity(), cx.entity());
        let line = |width: f32| {
            row()
                .gap(px(space::M))
                .child(mono(text::META).w(px(28.0)).text_color(theme::fg().opacity(0.62)).child(format!("{width:.0}")))
                .child(poster("Quiet Sun", 44.0, width))
                .child(
                    mono(text::META).text_color(theme::fg().opacity(0.62)).child(format!("{:.1}", poster_width("Quiet Sun", 44.0, width))),
                )
        };
        let fitted = |words: &'static str| {
            div()
                .w(px(self.room))
                .rounded(px(6.0))
                .bg(theme::fg().opacity(0.08))
                .child(poster(words, theme::text::TITLE, 118.0).fit(self.room))
        };
        div()
            .size_full()
            .flex()
            .gap(px(look::GAP))
            .child(
                column(look::GAP)
                    .w(px(560.0))
                    .flex_none()
                    .child(part("Widths", column(14.0).children([50.0, 62.0, 76.0, 90.0, 104.0, 118.0, 131.0, 150.0].map(line)))),
            )
            .child(
                column(look::GAP)
                    .flex_1()
                    .min_w_0()
                    .child(part(
                        "Any width",
                        column(18.0).child(div().child(poster("Sunset", 104.0, self.width).color(theme::warn()))).child(
                            slider("width", self.width, 50.0..=150.0).label("Width").format(|value| format!("{value:.1}")).on_change(
                                move |value, _, _, cx| {
                                    width.update(cx, |own, cx| {
                                        own.width = value;
                                        cx.notify();
                                    })
                                },
                            ),
                        ),
                    ))
                    .child(part(
                        "Fits its room",
                        column(12.0).child(fitted("Night")).child(fitted("Glass Works")).child(fitted("Été à Ærøskøbing")).child(
                            slider("room", self.room, 60.0..=760.0).label("Room").format(|value| format!("{value:.0}")).on_change(
                                move |value, _, _, cx| {
                                    room.update(cx, |own, cx| {
                                        own.room = value;
                                        cx.notify();
                                    })
                                },
                            ),
                        ),
                    ))
                    .child(part(
                        "",
                        column(14.0)
                            .child(
                                row().gap(px(space::L)).children(
                                    [text::META, text::LABEL, text::BODY, text::UNIT]
                                        .map(|size| sans(size).child(format!("Plex Sans {size:.0}"))),
                                ),
                            )
                            .child(
                                row()
                                    .flex_wrap()
                                    .gap(px(12.0))
                                    .children(Icon::ALL.iter().map(|name| icon(*name, 18.0).text_color(theme::fg()))),
                            ),
                    )),
            )
    }
}
