//! Picks one colour in place: a field for how strong and bright, a strip for the hue, the hex code, and one from the screen.

use freshcoat_kit::{Fill, RGB, TextBlock};
use freshcoat_ui::{Field, FieldDid, Icon, Phase, fg, ground, icon, look::STRIP_RADIUS, sans, text_field, tipped, touch, wire};
use gpui::{
    AnyElement, App, AppContext, Bounds, Context, Div, Entity, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement,
    Styled, Subscription, WeakEntity, Window, black, canvas, div, fill, linear_color_stop, linear_gradient, point, px, size, white,
};

use crate::{
    editor::{Hand, StudioEditor},
    hsb::HSB,
    look::color,
    options::colored,
    page::StudioPage,
    pull::pad,
};

/// Which colour is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// One of the recipe's five.
    Slot(usize),
    /// What the selected words are filled with: their own colour, or the paper they are cut out of.
    Fill,
    /// The band or disc under them.
    Sheet,
}

impl Target {
    pub fn read(self, editor: &StudioEditor) -> Option<RGB> {
        match self {
            Self::Slot(index) => editor.recipe().colors.get(index).copied(),
            Self::Fill | Self::Sheet => editor.text().map(|text| self.of(text).unwrap_or(RGB::LIGHT)),
        }
    }

    fn is_paper(self, text: &TextBlock) -> bool {
        self == Self::Sheet || text.fill == Fill::Window
    }

    /// None: ink that picks itself, or paper as it comes.
    pub fn of(self, text: &TextBlock) -> Option<RGB> {
        if self.is_paper(text) { text.paper } else { text.color }
    }

    pub fn give(self, next: RGB, text: &mut TextBlock) {
        *(if self.is_paper(text) { &mut text.paper } else { &mut text.color }) = Some(next);
    }

    /// Whether both open at the same place.
    pub fn shares_picker(self, other: Self) -> bool {
        self == other || matches!((self, other), (Self::Slot(_), Self::Slot(_)))
    }

    pub fn write(self, next: RGB, editor: &mut StudioEditor) {
        match self {
            Self::Slot(index) => editor.drag(&format!("color.{index}"), |recipe| {
                let mut colors = recipe.colors;
                if let Some(slot) = colors.get_mut(index) {
                    *slot = next;
                }
                *recipe = colored(recipe, colors);
            }),
            Self::Fill => editor.change_text(Some("text.color"), |text| self.give(next, text)),
            Self::Sheet => editor.change_text(Some("text.sheet"), |text| self.give(next, text)),
        }
    }
}

pub struct Picking {
    pub target: Target,
    /// A hand is pulling at it.
    pub is_pulled: bool,
    hsb: HSB,
    code: Entity<Field>,
    _heard: Subscription,
}

impl Picking {
    pub fn new(target: Target, now: RGB, window: &mut Window, cx: &mut Context<StudioPage>) -> Self {
        let code = cx.new(|cx| Field::new(now.hex(), window, cx).small());
        let heard = cx.subscribe(&code, move |own, _, did, cx| {
            if let FieldDid::Done(text) = did
                && let Some(next) = RGB::from_hex(text.trim())
            {
                own.set_color(target, next, Phase::Done, cx);
            }
        });
        Self { target, is_pulled: false, hsb: now.into(), code, _heard: heard }
    }

    /// What it became elsewhere: undo, a palette.
    pub fn follow(&mut self, now: RGB, cx: &mut App) {
        if self.hsb.rgb() != now {
            self.hsb = now.into();
        }
        self.code.update(cx, |code, cx| code.show(now.hex(), cx));
    }
}

impl StudioPage {
    fn set_color(&mut self, target: Target, next: RGB, phase: Phase, cx: &mut Context<Self>) {
        self.editor.act(cx, |editor| {
            if target.read(editor) != Some(next) {
                target.write(next, editor);
            }
            if phase == Phase::Done {
                editor.rest();
            }
        });
    }

    fn set_hsb(&mut self, target: Target, change: impl FnOnce(&mut HSB), phase: Phase, cx: &mut Context<Self>) {
        let Some(picking) = self.settings.pickings.iter_mut().find(|picking| picking.target == target) else { return };
        change(&mut picking.hsb);
        picking.is_pulled = phase == Phase::Changing;
        let next = picking.hsb.rgb();
        self.set_color(target, next, phase, cx);
    }

    /// The eyedropper of macOS.
    fn sample(&mut self, target: Target, cx: &mut Context<Self>) {
        let picked = freshcoat_desktop::pick_color();
        cx.spawn(async move |this, cx| {
            if let Some(color) = picked.await {
                this.update(cx, |own, cx| own.set_color(target, color.as_saved(), Phase::Done, cx)).ok();
            }
        })
        .detach();
    }
}

const DOT: f32 = 18.0;

fn dot(fills: RGB) -> Div {
    let ring = div().absolute().inset(px(-1.0)).rounded_full().border_1().border_color(ground().opacity(0.5));
    div().absolute().size(px(DOT)).child(div().size_full().rounded_full().bg(color(fills)).border(px(2.5)).border_color(fg())).child(ring)
}

pub fn color_field(picking: &Picking, page: &WeakEntity<StudioPage>, window: &mut Window, cx: &mut App) -> AnyElement {
    let (hsb, target, page, dropping) = (picking.hsb, picking.target, page.clone(), page.clone());
    let set = move |change: fn(&mut HSB, (f32, f32))| {
        let page = page.clone();
        move |at: (f32, f32), phase: Phase, _: &mut Window, cx: &mut App| {
            page.update(cx, |page, cx| page.set_hsb(target, |hsb| change(hsb, at), phase, cx)).ok();
        }
    };
    let sheet = || div().absolute().inset_0().rounded(px(STRIP_RADIUS));
    let fades =
        |angle: f32, from: gpui::Hsla, to: gpui::Hsla| linear_gradient(angle, linear_color_stop(from, 0.0), linear_color_stop(to, 1.0));
    let square = pad("square", 0.0, set(|hsb, (x, y)| (hsb.saturation, hsb.brightness) = (f64::from(x), 1.0 - f64::from(y))))
        .w_full()
        .h(px(116.0))
        .cursor_crosshair()
        .child(sheet().bg(color(HSB::pure(hsb.hue).rgb())))
        .child(sheet().bg(fades(90.0, white(), white().opacity(0.0))))
        .child(sheet().bg(fades(180.0, black().opacity(0.0), black())))
        .child(sheet().border_1().border_color(fg().opacity(0.16)))
        .child(place((hsb.saturation as f32, 1.0 - hsb.brightness as f32), 0.0, dot(hsb.rgb())));
    let strip = pad("strip", DOT / 2.0, set(|hsb, (x, _)| hsb.hue = f64::from(x).min(0.9999)))
        .w_full()
        .h(px(16.0))
        .child(canvas(|_, _, _| (), |bounds, (), window, _| rainbow(bounds, window)).absolute().inset_0())
        .child(place((hsb.hue as f32, 0.5), DOT / 2.0, dot(HSB::pure(hsb.hue).rgb())));
    div()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(square)
        .child(strip)
        .child(
            div()
                .h(px(24.0))
                .flex()
                .items_center()
                .child(sans(13.0).flex_1().child("Hex"))
                .child(text_field(&picking.code))
                .child(div().w(px(12.0)))
                .child(dropper(target, dropping, window, cx)),
        )
        .into_any_element()
}

/// Puts a dot at that share of the place, which it may leave by half of itself.
fn place((x, y): (f32, f32), inset: f32, dot: Div) -> Div {
    let half = px(-DOT / 2.0);
    let room = div().absolute().top_0().bottom_0().left(px(inset)).right(px(inset));
    room.child(div().absolute().left(gpui::relative(x)).top(gpui::relative(y)).child(dot.left(half).top(half)))
}

/// Twelve parts, as a gradient has two stops, each on whole points so none shows its edge.
fn rainbow(bounds: Bounds<gpui::Pixels>, window: &mut Window) {
    const PARTS: usize = 12;
    let (left, width) = (f32::from(bounds.left()), f32::from(bounds.size.width));
    let at = |part: usize| (left + width * part as f32 / PARTS as f32).round();
    let hue = |part: usize| color(HSB::pure(part as f64 / PARTS as f64).rgb());
    let round = bounds.size.height / 2.0;
    for part in 0..PARTS {
        let area = Bounds::new(point(px(at(part)), bounds.top()), size(px(at(part + 1) - at(part)), bounds.size.height));
        let mut quad = fill(area, linear_gradient(90.0, linear_color_stop(hue(part), 0.0), linear_color_stop(hue(part + 1), 1.0)));
        if part == 0 {
            (quad.corner_radii.top_left, quad.corner_radii.bottom_left) = (round, round);
        } else if part + 1 == PARTS {
            (quad.corner_radii.top_right, quad.corner_radii.bottom_right) = (round, round);
        }
        window.paint_quad(quad);
    }
}

fn dropper(target: Target, page: WeakEntity<StudioPage>, window: &mut Window, cx: &mut App) -> impl IntoElement {
    let id = ("dropper", usize::from(target == Target::Sheet));
    let (own, now) = touch(id, false, false, window, cx);
    let drawing = icon(Icon::Pipette, 16.0).text_color(fg().opacity(0.8 + 0.2 * now.hover));
    let el = div().id(id).size(px(24.0)).rounded(px(7.0)).bg(fg().opacity(0.1 + 0.07 * now.hover)).flex().items_center().justify_center();
    wire(tipped(el.child(drawing), "Pick a colour from the screen"), &own, false)
        .on_click(move |_, _, cx| _ = page.update(cx, |page, cx| page.sample(target, cx)))
}
