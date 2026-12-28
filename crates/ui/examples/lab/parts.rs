//! What pages used to make for themselves: menus over other things, tips that follow, strips that hand tiles over.

use freshcoat_ui::{
    Field, Icon, Phase, PullOut, StripHandle, button, clip, context_menu_with, drag_strip, fg, icon, item, line_item, look, menu, muted,
    over, picture_edge, r, sans, scroller, shadow, slider, squeeze, step, stepper, text, text_field, theme, tipped, toggle, touch, wire,
};
use gpui::{
    AppContext, Bounds, Context, Entity, InteractiveElement, IntoElement, ParentElement, Pixels, Point, Render, RenderOnce,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};

use crate::{column, part, picture, row};

/// A tile in the hand: which one, where it was taken, where it lay and where the hand is.
type Held = (usize, Point<Pixels>, Bounds<Pixels>, Point<Pixels>);

pub struct Parts {
    strip: StripHandle,
    order: Vec<usize>,
    next: usize,
    held: Option<Held>,
    clicks: usize,
    hours: f32,
    size: f32,
    has_little: bool,
    lit: Option<usize>,
    title: Entity<Field>,
    words: Entity<Field>,
}

impl Parts {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            strip: StripHandle::default(),
            order: (0..18).collect(),
            next: 6,
            held: None,
            clicks: 0,
            hours: 2.0,
            size: 30.0,
            has_little: false,
            lit: None,
            title: cx.new(|cx| Field::new("Glass Works", window, cx).poster(30.0, 118.0).fit(260.0)),
            words: cx.new(|cx| Field::new("Low tide,\nthe lamps still on", window, cx).placeholder("Your words", cx).growing(2, 5, cx)),
        }
    }

    pub fn count(&mut self, cx: &mut Context<Self>) {
        self.clicks += 1;
        cx.notify();
    }

    pub fn write(&mut self, text: &str, cx: &mut Context<Self>) {
        self.words.update(cx, |field, cx| field.set(text.replace('|', "\n"), cx));
    }

    fn pulled(&mut self, pull: &PullOut, cx: &mut Context<Self>) -> bool {
        cx.notify();
        // The first one stays where it is, to try a strip that says no.
        if self.held.is_none() && pull.index == 0 {
            return false;
        }
        let Some(tile) = self.held.map(|held| held.0).or_else(|| self.order.get(pull.index).copied()) else { return false };
        self.held = (pull.phase == Phase::Changing).then_some((tile, pull.from, pull.tile, pull.to));
        if self.held.is_none() && f32::from(pull.from.y - pull.to.y) > 90.0 {
            self.order.retain(|other| *other != tile);
        }
        true
    }

    fn pictures(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let own = cx.entity();
        div().flex().gap(px(look::GAP)).children((0..3).map(|i| {
            let own = own.clone();
            let tile = context_menu_with(("tile", i), move |open| {
                let more = menu("more", |_| {
                    div().p(px(8.0)).occlude().child(button("more button", "More").icon(Icon::Ellipsis).icon_only().small())
                });
                picture(i + 3)
                    .relative()
                    .h(px(112.0))
                    .rounded(px(look::TILE_RADIUS))
                    .child(picture_edge(look::TILE_RADIUS, f32::from(open)))
                    .child(div().absolute().right_0().bottom_0().child(more.items(|_, _| rows())))
            });
            div().flex_1().child(tile.items(|_, _| rows()).on_open(move |open, _, cx| {
                own.update(cx, |own, cx| {
                    own.lit = open.then_some(i);
                    cx.notify();
                })
            }))
        }))
    }

    fn row_of_tiles(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let own = cx.entity();
        let (order, held) = (self.order.clone(), self.held.map(|held| held.0));
        drag_strip("strip")
            .track(&self.strip)
            .pad(4.0)
            .items(order.len(), move |at| {
                let i = order[at];
                Tile { i, is_gone: held == Some(i) }
            })
            .on_pull_out(move |pull, _, cx| own.update(cx, |own, cx| own.pulled(pull, cx)))
    }
}

fn rows() -> Vec<freshcoat_ui::Item> {
    vec![
        item("Rename").icon(Icon::Pencil).hint("return"),
        item("Export…").icon(Icon::Export).hint("⇧⌘E"),
        line_item(),
        item("Delete").icon(Icon::Trash).danger().hint("⌘⌫"),
        item("Take out").hint("⌫"),
    ]
}

/// A tile of a page's own, made with `touch` and `wire`.
#[derive(IntoElement)]
struct Tile {
    i: usize,
    is_gone: bool,
}

impl RenderOnce for Tile {
    fn render(self, window: &mut Window, cx: &mut gpui::App) -> impl IntoElement {
        let id = gpui::ElementId::from(("strip tile", self.i));
        let (own, now) = touch(id.clone(), false, false, window, cx);
        let (i, seen) = (self.i, if self.is_gone { 0.2 } else { 1.0 });
        let body = squeeze(now.scale(), move || {
            picture(i)
                .flex()
                .items_end()
                .p(r(8.0))
                .w(r(108.0))
                .h(r(68.0))
                .rounded(r(look::STRIP_RADIUS))
                .border_2()
                .border_color(fg().opacity(0.1 + 0.8 * now.hover))
                .opacity(seen)
                .text_size(r(12.0))
                .child((i + 1).to_string())
        });
        wire(div().id(id).child(body), &own, false)
    }
}

impl Render for Parts {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let words = ["Never pressed", "Pressed once"].get(self.clicks).map_or(format!("Pressed {} times", self.clicks), |it| (*it).into());
        let buttons = column(12.0)
            .child(
                row()
                    .child(button("back", "Back").key("esc"))
                    .child(button("keep", "Keep it").main().key("return"))
                    .child(button("again", "Again").key("space").disabled(true)),
            )
            .child(
                row()
                    .child(button("back small", "Back").small().key("esc"))
                    .child(button("keep small", "Keep").small().main().icon(Icon::Checkmark).key("⌘K"))
                    .child(button("quiet", "Undo").quiet().small().key("⌘Z")),
            )
            .child(
                row()
                    .gap(px(14.0))
                    .children([Icon::Pipette, Icon::Export, Icon::Backspace].map(|name| icon(name, 20.0)))
                    .child(
                        div().flex().gap(px(6.0)).items_center().text_color(theme::hot()).child(icon(Icon::Export, 16.0)).child("Export"),
                    )
                    .child(
                        div()
                            .id("words")
                            .flex()
                            .gap(px(6.0))
                            .items_center()
                            .text_color(muted())
                            .hover(|el| el.text_color(theme::warn()))
                            .child(icon(Icon::Pipette, 16.0))
                            .child("Pick a colour"),
                    ),
            )
            .child(
                row()
                    .child(
                        tipped(
                            div()
                                .id("tipped")
                                .px(px(12.0))
                                .py(px(8.0))
                                .rounded(px(10.0))
                                .bg(over(fg().opacity(0.1), theme::ground()))
                                .on_click(cx.listener(|own, event: &gpui::ClickEvent, _, cx| {
                                    own.clicks += if event.modifiers().shift { 5 } else { 1 };
                                    cx.notify();
                                })),
                            words,
                        )
                        .child("Its tip counts"),
                    )
                    .child(sans(text::LABEL).text_color(muted()).child(match self.lit {
                        Some(i) => format!("Menu of {} is open", i + 1),
                        None => "No menu is open".into(),
                    })),
            );
        let hours = cx.entity();
        let set_hours = move |value: f32, _: &mut Window, cx: &mut gpui::App| {
            hours.update(cx, |own, cx| {
                own.hours = value;
                cx.notify();
            })
        };
        let less = cx.listener(|own, _: &(), _, cx| {
            own.hours = (own.hours - 1.0).max(1.0);
            cx.notify();
        });
        let steps = row()
            .justify_between()
            .child(stepper("hours", self.hours, 1.0..=24.0).format(|value| format!("{value:.0} h")).on_change(set_hours))
            .child(step("own", Icon::Minus, self.hours == 1.0, move |window, cx| less(&(), window, cx)).size(26.0));

        let (size, little) = (cx.entity(), cx.entity());
        let fields = column(12.0)
            .child(div().w(px(270.0)).h(px(60.0)).child(text_field(&self.title)))
            .child(slider("size", self.size, 14.0..=44.0).label("Size").format(|value| format!("{value:.0}")).on_change(
                move |value, _, _, cx| {
                    size.update(cx, |own, cx| {
                        own.size = value;
                        own.title.update(cx, |field, cx| field.resize(value, cx));
                        cx.notify();
                    })
                },
            ))
            .child(text_field(&self.words));

        let jump = |id: &'static str, by: isize, middle: bool, cx: &mut Context<Self>| {
            button(id, id).small().on_click(cx.listener(move |own, _, _, cx| {
                own.next = (own.next as isize + by).clamp(0, own.order.len() as isize - 1) as usize;
                if middle {
                    own.strip.center(own.next)
                } else {
                    own.strip.reveal(own.next)
                }
                cx.notify();
            }))
        };
        let jumps =
            row().child(jump("Back 5", -5, false, cx)).child(jump("On 5", 5, false, cx)).child(jump("Middle 3 on", 3, true, cx)).child(
                sans(text::LABEL).text_color(muted()).child(format!("asked for {}", self.order.get(self.next).map_or(0, |i| i + 1))),
            );

        let rows = scroller("cut rows").h(px(300.0)).gap(10.0).round(18.0).items(12, |i| {
            clip(18.0, div().w_full().h(px(92.0)).child(picture(i).size_full()).child(div().absolute().bottom_0().child("cut")))
        });
        let count = if self.has_little { 5 } else { 4 };
        let short =
            scroller("short").h(px(120.0)).items(count, |i| sans(text::BODY).h(px(31.0)).child(format!("Line {} of a short list", i + 1)));

        let held = self.held.map(|(i, from, tile, to)| {
            let at = tile.origin + (to - from) - self.origin(window);
            div()
                .absolute()
                .left(at.x)
                .top(at.y)
                .w(tile.size.width)
                .h(tile.size.height)
                .child(picture(i).size_full().rounded(px(look::STRIP_RADIUS)).shadow(shadow(18.0, 10.0, 0.6)))
        });
        div()
            .size_full()
            .relative()
            .flex()
            .gap(px(look::GAP))
            .child(
                column(look::GAP)
                    .w(px(452.0))
                    .flex_none()
                    .child(part("Keys, icons, tips", buttons))
                    .child(part("Held down it goes on", steps))
                    .child(part("Menus", self.pictures(cx))),
            )
            .child(
                column(look::GAP)
                    .flex_1()
                    .min_w_0()
                    .child(part("Tiles to pull out", column(14.0).child(self.row_of_tiles(cx)).child(jumps)))
                    .child(part("Fields that change", fields)),
            )
            .child(column(look::GAP).w(px(300.0)).flex_none().child(part("Cut round", rows)).child(part(
                "Two points too long",
                column(10.0).child(short).child(toggle("little", self.has_little).on_change(move |on, _, cx| {
                    little.update(cx, |own, cx| {
                        own.has_little = on;
                        cx.notify();
                    })
                })),
            )))
            .when_some(held, |el, held| el.child(held))
    }
}

impl Parts {
    /// Where this page lies in the window.
    fn origin(&self, _: &Window) -> Point<Pixels> {
        gpui::point(px(theme::space::PAGE), px(76.0 + 88.0))
    }
}
