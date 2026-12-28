//! Every control in every state, on a ground as loud as a picture: `scripts/lab.sh ui start`.

mod controls;
mod motion;
mod parts;
mod sliders;
mod type_page;

use freshcoat_ui::{Follow, Icon, SNAPPY, button, lab, look, page, poster, segment, segmented, space, theme};
use gpui::{
    AnyElement, AppContext, BoxShadow, Context, Div, Entity, FontWeight, IntoElement, ParentElement, Render, Styled, Window, div, hsla,
    linear_color_stop, linear_gradient, point, prelude::FluentBuilder, px, rgb,
};

fn main() {
    lab::run("Freshcoat UI", (1440.0, 900.0), |window, cx| {
        let gallery = cx.new(|cx| Gallery::new(window, cx));
        let own = gallery.clone();
        lab::command("page", cx, move |rest, _, cx| own.update(cx, |own, cx| own.turn(rest.parse().unwrap_or(0), cx)));
        let own = gallery.clone();
        lab::command("dress", cx, move |rest, _, cx| {
            own.update(cx, |own, cx| own.sliders.update(cx, |own, cx| own.dress(rest.parse().unwrap_or(0), cx)))
        });
        let own = gallery.clone();
        lab::command("busy", cx, move |rest, _, cx| own.update(cx, |own, cx| own.motion.update(cx, |own, cx| own.run(rest == "on", cx))));
        let own = gallery.clone();
        lab::command("write", cx, move |rest, _, cx| own.update(cx, |own, cx| own.parts.update(cx, |own, cx| own.write(rest, cx))));
        let own = gallery.clone();
        lab::command("count", cx, move |_, _, cx| own.update(cx, |own, cx| own.parts.update(cx, |own, cx| own.count(cx))));
        gallery
    });
}

struct Gallery {
    page: usize,
    title: Follow,
    controls: Entity<controls::Controls>,
    sliders: Entity<sliders::Sliders>,
    kinds: Entity<type_page::Kinds>,
    motion: Entity<motion::Moving>,
    parts: Entity<parts::Parts>,
}

const PAGES: [&str; 5] = ["Controls", "Type", "Motion", "Parts", "Sliders"];
const WIDTHS: [f32; 5] = [118.0, 150.0, 76.0, 132.0, 104.0];

impl Gallery {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            page: 0,
            title: Follow::new(WIDTHS[0], SNAPPY),
            controls: cx.new(|cx| controls::Controls::new(window, cx)),
            sliders: cx.new(sliders::Sliders::new),
            kinds: cx.new(|_| type_page::Kinds::default()),
            motion: cx.new(|_| motion::Moving::default()),
            parts: cx.new(|cx| parts::Parts::new(window, cx)),
        }
    }

    fn turn(&mut self, page: usize, cx: &mut Context<Self>) {
        self.page = page.min(PAGES.len() - 1);
        self.title.to(WIDTHS[self.page]);
        cx.notify();
    }
}

impl Render for Gallery {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let own = cx.entity();
        let width = self.title.now(window);
        let body: AnyElement = match self.page {
            0 => self.controls.clone().into_any_element(),
            1 => self.kinds.clone().into_any_element(),
            2 => self.motion.clone().into_any_element(),
            3 => self.parts.clone().into_any_element(),
            _ => self.sliders.clone().into_any_element(),
        };
        page().child(ground()).child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .px(px(space::PAGE))
                .pt(px(76.0))
                .pb(px(space::XL))
                .gap(px(space::XL))
                .child(
                    div().flex().items_center().justify_between().child(poster(PAGES[self.page], theme::text::TITLE, width)).child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(look::GAP))
                            .child(
                                segmented(
                                    "pages",
                                    [
                                        segment("Controls").icon(Icon::Gear),
                                        segment("Type").icon(Icon::Type),
                                        segment("Motion").icon(Icon::Sparkles),
                                        segment("Parts").icon(Icon::Layers),
                                        segment("Sliders").icon(Icon::Sliders),
                                    ],
                                    self.page,
                                    move |i, _, cx| own.update(cx, |own, cx| own.turn(i, cx)),
                                )
                                .bright(),
                            )
                            .child(button("gear", "Settings").icon(Icon::Gear).icon_only()),
                    ),
                )
                .child(div().flex_1().min_h_0().child(body)),
        )
    }
}

/// Soft light in a few places, as the blur of a picture has it.
fn ground() -> Div {
    let glow = |x: f32, y: f32, size: f32, color: u32, much: f32| {
        div().absolute().left(px(x)).top(px(y)).size(px(1.0)).rounded_full().shadow(vec![BoxShadow {
            offset: point(px(0.0), px(0.0)),
            blur_radius: px(size),
            spread_radius: px(size * 0.5),
            color: gpui::Hsla::from(rgb(color)).opacity(much),
            inset: false,
        }])
    };
    div()
        .absolute()
        .inset_0()
        .overflow_hidden()
        .bg(rgb(0x0E2A30))
        .child(glow(120.0, 120.0, 420.0, 0xE0461A, 0.75))
        .child(glow(1250.0, 180.0, 460.0, 0x2F5BFF, 0.7))
        .child(glow(760.0, 860.0, 480.0, 0xB24A7A, 0.75))
        .child(glow(1500.0, 900.0, 380.0, 0xFF9A5C, 0.7))
        .child(glow(560.0, 380.0, 300.0, 0x4F7A3A, 0.8))
        .child(div().absolute().inset_0().bg(theme::ground().opacity(0.12)))
}

/// A picture of its own for every number.
pub fn picture(i: usize) -> Div {
    let hue = |n: usize| ((n * 47 + 13) % 100) as f32 / 100.0;
    div().bg(linear_gradient(
        (i * 53 % 180) as f32,
        linear_color_stop(hsla(hue(i), 0.75, 0.55, 1.0), 0.1),
        linear_color_stop(hsla(hue(i + 3), 0.6, 0.18, 1.0), 0.9),
    ))
}

/// A panel with a title, as wide as its share of the row.
pub fn part(title: &'static str, content: impl IntoElement) -> Div {
    div().child(
        freshcoat_ui::panel()
            .p(px(space::L))
            .flex()
            .flex_col()
            .gap(px(space::M))
            .when(!title.is_empty(), |el| el.child(freshcoat_ui::panel_title(title).font_weight(FontWeight::SEMIBOLD)))
            .child(content),
    )
}

pub fn row() -> Div {
    div().flex().items_center().gap(px(10.0))
}

pub fn column(gap: f32) -> Div {
    div().flex().flex_col().gap(px(gap))
}
