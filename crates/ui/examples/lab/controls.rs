use freshcoat_ui::{
    Field, FieldDid, Icon, Phase, ROW_GAP, button, chip, context_menu, divider, icon, item, key_cap, line_item, look, menu, picture_edge,
    sans, segment, segmented, slider, stepper, swatch, text, text_field, theme, toggle,
};
use gpui::{AppContext, Context, Entity, IntoElement, ParentElement, Render, Styled, Subscription, Window, div, px, rgb};

use crate::{column, part, picture, row};

pub struct Controls {
    mode: usize,
    side: usize,
    grain: f32,
    angle: f32,
    line: f32,
    hours: f32,
    dark: bool,
    dim: bool,
    ground: usize,
    color: usize,
    tab: usize,
    picked: usize,
    said: String,
    name: Entity<Field>,
    words: Entity<Field>,
    city: Entity<Field>,
    signs: Entity<Field>,
    story: Entity<Field>,
    _heard: [Subscription; 2],
}

const COLORS: [u32; 6] = [0xE0461A, 0xFFD23F, 0xB9D48A, 0x2F5BFF, 0xB24A7A, 0xECE6DC];
const HOURS: [f32; 8] = [0.25, 0.5, 1.0, 2.0, 3.0, 6.0, 12.0, 24.0];

impl Controls {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let name = cx.new(|cx| Field::new("Glass Works", window, cx).poster(44.0, 118.0).fit(300.0));
        let words = cx.new(|cx| Field::new("", window, cx).placeholder("Slow Halo", cx));
        let city = cx.new(|cx| Field::new("", window, cx).placeholder("Another city", cx).icon(Icon::MagnifyingGlass));
        let signs = cx.new(|cx| Field::new("@", window, cx).mono(13.0));
        let story = cx.new(|cx| Field::new("Low tide, the lamps still on", window, cx).placeholder("What it shows", cx).lines(3, cx));
        signs.update(cx, |field, cx| field.set_wrong(true, cx));
        let heard = [
            cx.subscribe(&name, |own: &mut Self, _, did: &FieldDid, cx| {
                own.said = format!("{did:?}");
                cx.notify();
            }),
            cx.subscribe(&signs, |_, field, did: &FieldDid, cx| {
                if let FieldDid::Change(text) = did {
                    let wrong = text.chars().count() < 2;
                    field.update(cx, |field, cx| field.set_wrong(wrong, cx));
                }
            }),
        ];
        Self {
            mode: 0,
            side: 1,
            grain: 0.54,
            angle: -12.0,
            line: 0.4,
            hours: 2.0,
            dark: true,
            dim: false,
            ground: 1,
            color: 3,
            tab: 1,
            picked: 0,
            said: String::new(),
            name,
            words,
            city,
            signs,
            story,
            _heard: heard,
        }
    }

    fn buttons(&self) -> impl IntoElement {
        let line = |name: &'static str, main: bool, quiet: bool, small: bool| {
            let make = |i: usize, label: &'static str| {
                let mut el = button((name, i), label);
                if main {
                    el = el.main();
                }
                if quiet {
                    el = el.quiet();
                }
                if small {
                    el = el.small();
                }
                el
            };
            row()
                .child(make(0, "Put it on"))
                .child(make(1, "Add").icon(Icon::Plus))
                .child(make(2, "Next picture").icon(Icon::ForwardEnd).icon_only())
                .child(make(3, "Off").disabled(true))
        };
        column(12.0)
            .child(line("main", true, false, false))
            .child(line("glass", false, false, false))
            .child(line("quiet", false, true, false))
            .child(divider())
            .child(line("main small", true, false, true))
            .child(line("glass small", false, false, true))
            .child(
                row()
                    .child(button("on", "Lit").icon(Icon::Moon).small().on(self.dark))
                    .child(button("back", "Wallpapers").quiet().small().icon(Icon::ChevronLeft))
                    .child(button("after", "Studio").small().icon_after(Icon::ArrowRight))
                    .child(key_cap("⌘N"))
                    .child(key_cap("esc")),
            )
    }

    fn segments(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let own = cx.entity();
        let mode = cx.entity();
        column(12.0)
            .child(row().child(segmented(
                "mode",
                [segment("Interval").icon(Icon::Timer), segment("Sun").icon(Icon::Sun), segment("Made here").count(31)],
                self.mode,
                move |i, _, cx| {
                    mode.update(cx, |own, cx| {
                        own.mode = i;
                        cx.notify();
                    })
                },
            )))
            .child(
                segmented(
                    "side",
                    [
                        segment("Left").icon(Icon::AlignLeft).icon_only(),
                        segment("Center").icon(Icon::AlignCenter).icon_only(),
                        segment("Right").icon(Icon::AlignRight).icon_only(),
                    ],
                    self.side,
                    move |i, _, cx| {
                        own.update(cx, |own, cx| {
                            own.side = i;
                            cx.notify();
                        })
                    },
                )
                .fills(),
            )
            .child(row().child(segmented("off", ["Fill", "Fit", "Center"], 1, |_, _, _| {}).disabled(true)))
    }

    fn sliders(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let set = |pick: fn(&mut Self) -> &mut f32| {
            let own = cx.entity();
            move |value: f32, phase: Phase, _: &mut Window, cx: &mut gpui::App| {
                own.update(cx, |own, cx| {
                    *pick(own) = value;
                    if phase == Phase::Done {
                        own.said = format!("done {value:.2}");
                    }
                    cx.notify();
                })
            }
        };
        column(ROW_GAP)
            .child(
                slider("grain", self.grain, 0.0..=1.0)
                    .label("Grain")
                    .standard(0.3)
                    .format(|value| format!("{:.0} %", value * 100.0))
                    .on_change(set(|own| &mut own.grain)),
            )
            .child(
                slider("angle", self.angle, -90.0..=90.0)
                    .label("Angle")
                    .standard(0.0)
                    .step(15.0)
                    .format(|value| format!("{value:.0}°"))
                    .on_change(set(|own| &mut own.angle)),
            )
            .child(slider("off", 0.7, 0.0..=1.0).label("Blur").disabled(true))
            .child(slider("line", self.line, 0.0..=1.0).ends("Calm", "Wild").standard(0.5).on_change(set(|own| &mut own.line)))
    }

    fn switches(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (dark, dim, hours) = (cx.entity(), cx.entity(), cx.entity());
        column(14.0)
            .child(
                row()
                    .child(icon(Icon::Moon, 17.0).text_color(theme::fg()))
                    .child(
                        column(1.0)
                            .flex_1()
                            .child(sans(text::BODY).font_weight(gpui::FontWeight::SEMIBOLD).child("Only dark pictures in dark mode"))
                            .child(sans(text::LABEL).text_color(theme::fg().opacity(0.62)).child("6 of 10 are dark")),
                    )
                    .child(toggle("dark", self.dark).on_change(move |on, _, cx| {
                        dark.update(cx, |own, cx| {
                            own.dark = on;
                            cx.notify();
                        })
                    })),
            )
            .child(divider())
            .child(
                row()
                    .justify_between()
                    .child(toggle("dim", self.dim).on_change(move |on, _, cx| {
                        dim.update(cx, |own, cx| {
                            own.dim = on;
                            cx.notify();
                        })
                    }))
                    .child(toggle("off on", true).disabled(true))
                    .child(toggle("off off", false).disabled(true)),
            )
            .child(divider())
            .child(
                row().justify_center().child(
                    stepper("hours", self.hours, 0.25..=24.0)
                        .size(54.0)
                        .next(|value, way| {
                            let at = HOURS.iter().position(|hours| *hours == value).unwrap_or(3) as i32 + way as i32;
                            HOURS[at.clamp(0, HOURS.len() as i32 - 1) as usize]
                        })
                        .format(|value| if value < 1.0 { format!("{:.0} min", value * 60.0) } else { format!("{value:.0} h") })
                        .on_change(move |value, _, cx| {
                            hours.update(cx, |own, cx| {
                                own.hours = value;
                                cx.notify();
                            })
                        }),
                ),
            )
    }

    fn chips(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let own = cx.entity();
        let grounds = ["Glass", "Rings", "Poster", "Any ground"];
        let ground = grounds[self.ground];
        let choose = own.clone();
        column(14.0)
            .child(
                row()
                    .child(menu("ground", move |open| chip("ground chip", "Ground").value(ground).open(open).tall()).items(move |_, _| {
                        let mut items: Vec<_> = grounds
                            .iter()
                            .enumerate()
                            .map(|(i, name)| {
                                let own = choose.clone();
                                item(*name).checked(name == &ground).on_pick(move |_, cx| {
                                    own.update(cx, |own, cx| {
                                        own.ground = i;
                                        cx.notify();
                                    })
                                })
                            })
                            .collect();
                        items.extend([
                            line_item(),
                            item("Add to a collection").icon(Icon::FolderPlus).more([
                                item("Glass Works").hint("14"),
                                item("Posters").hint("7"),
                                line_item(),
                                item("New collection").icon(Icon::Plus),
                            ]),
                            item("Not now").disabled(true),
                            item("Take out").icon(Icon::Trash).danger(),
                        ]);
                        items
                    }))
                    .child(chip("words", "Words").value("Yours").tall().on(true))
                    .child(chip("none", "Again").icon(Icon::Shuffle).tall().disabled(true)),
            )
            .child(row().gap(px(4.0)).children(["Shape", "Colours", "Effects", "Text"].into_iter().enumerate().map(|(i, name)| {
                let own = own.clone();
                let mut el = chip(("tab", i), name).bright().on(self.tab == i);
                if i == 2 {
                    el = el.count(5);
                }
                el.on_click(move |_, _, cx| {
                    own.update(cx, |own, cx| {
                        own.tab = i;
                        cx.notify();
                    })
                })
            })))
            .child(div().flex().gap(px(10.0)).children(COLORS.into_iter().enumerate().map(|(i, color)| {
                let own = own.clone();
                swatch(("color", i), rgb(color)).wide().on(self.color == i).on_click(move |_, _, cx| {
                    own.update(cx, |own, cx| {
                        own.color = i;
                        cx.notify();
                    })
                })
            })))
            .child(row().gap(px(14.0)).children(COLORS.into_iter().enumerate().map(|(i, color)| {
                let own = own.clone();
                swatch(("dot", i), rgb(color)).dot(14.0).on(self.color == i).disabled(i == 5).on_click(move |_, _, cx| {
                    own.update(cx, |own, cx| {
                        own.color = i;
                        cx.notify();
                    })
                })
            })))
    }

    fn fields(&self) -> impl IntoElement {
        column(12.0)
            .child(div().w(px(300.0)).child(text_field(&self.name)))
            .child(text_field(&self.words))
            .child(row().child(text_field(&self.city)).child(div().w(px(90.0)).flex_none().child(text_field(&self.signs))))
            .child(sans(text::META).h(px(16.0)).text_color(theme::fg().opacity(0.62)).child(self.said.clone()))
    }

    fn pictures(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let own = cx.entity();
        div().flex().gap(px(look::GAP)).children((0..4).map(|i| {
            let (own, picked) = (own.clone(), self.picked == i);
            div().flex_1().child(
                context_menu(("picture", i), {
                    picture(i)
                        .relative()
                        .h(px(92.0))
                        .rounded(px(look::TILE_RADIUS))
                        .child(picture_edge(look::TILE_RADIUS, f32::from(picked)))
                })
                .items(move |_, _| {
                    let own = own.clone();
                    vec![
                        item("Try it on"),
                        item("Open in Studio").hint("⌘E"),
                        line_item(),
                        item("Counts as dark").checked(picked).on_pick(move |_, cx| {
                            own.update(cx, |own, cx| {
                                own.picked = i;
                                cx.notify();
                            })
                        }),
                        line_item(),
                        item("Take out of Glass Works").danger(),
                    ]
                }),
            )
        }))
    }
}

impl Render for Controls {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .gap(px(look::GAP))
            .child(
                column(look::GAP)
                    .w(px(452.0))
                    .flex_none()
                    .child(part("Buttons", self.buttons()))
                    .child(part("Segments", self.segments(cx))),
            )
            .child(
                column(look::GAP)
                    .flex_1()
                    .min_w_0()
                    .child(part("Sliders", self.sliders(cx)))
                    .child(part("Switches", self.switches(cx)))
                    .child(part("Lines", text_field(&self.story))),
            )
            .child(
                column(look::GAP)
                    .w(px(452.0))
                    .flex_none()
                    .child(part("Choices", self.chips(cx)))
                    .child(part("Fields", self.fields()))
                    .child(part("Pictures", self.pictures(cx))),
            )
    }
}
