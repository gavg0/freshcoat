//! Keep, then "Put it on", then "On your desktop": one button that goes on from one to the next in its place.

use std::{
    rc::Rc,
    time::{Duration, Instant},
};

use freshcoat_kit::{Picture, PictureID, Showing};
use freshcoat_model::WallpaperModel;
use freshcoat_ui::{Icon, Item, SANS, child_id, dot, icon, item, key_cap, line_item, look, menu, r};
use gpui::{
    App, ElementId, Entity, Font, FontWeight, Hsla, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString,
    StatefulInteractiveElement, Styled, TextRun, Window, div, prelude::FluentBuilder, px,
};

use crate::{
    flow::{hug, line},
    touch::{Plate, plate},
};

/// The second click of a double click on Keep.
const TWICE: Duration = Duration::from_millis(400);

#[derive(Clone, Debug, PartialEq)]
pub enum Kept {
    Not,
    Is(PictureID),
    /// It is on a desktop now.
    Shows(PictureID),
}

impl Kept {
    pub fn of(kept: Option<&Picture>, model: &WallpaperModel) -> Self {
        let Some(kept) = kept.map(|kept| kept.id.clone()) else { return Self::Not };
        if model.is_showing(&Showing::Picture(kept.clone())) { Self::Shows(kept) } else { Self::Is(kept) }
    }

    pub fn says(&self) -> &'static str {
        match self {
            Self::Not => "Keep",
            Self::Is(_) => "Put it on",
            Self::Shows(_) => "On your desktop",
        }
    }
}

/// There is more than one desktop to choose from.
pub fn has_choice(model: &WallpaperModel) -> bool {
    model.state().separate && model.displays().len() > 1
}

pub fn put_on(id: &str, on: Option<&str>, model: &Entity<WallpaperModel>, cx: &mut App) {
    model.update(cx, |model, cx| _ = model.put_on(Showing::Picture(id.to_owned()), on, cx));
}

/// Each display, and all of them.
pub fn displays(id: &str, model: &Entity<WallpaperModel>, cx: &App) -> Vec<Item> {
    let showing = Showing::Picture(id.to_owned());
    let set = |on: Option<String>| {
        let (id, model) = (id.to_owned(), model.clone());
        move |_: &mut Window, cx: &mut App| put_on(&id, on.as_deref(), &model, cx)
    };
    let of = model.read(cx);
    let one = |display: &freshcoat_kit::DisplayInfo| {
        let shows = of.running(Some(&display.id)).is_some_and(|running| running.showing == showing);
        item(display.name.clone()).checked(shows).on_pick(set(Some(display.id.clone())))
    };
    of.displays().iter().map(one).chain([line_item(), item("Every display").on_pick(set(None))]).collect()
}

type OnKeep = Rc<dyn Fn(&mut Window, &mut App)>;
type Dress = Rc<dyn Fn(Plate) -> Plate>;

#[derive(IntoElement)]
pub struct KeepButton {
    id: ElementId,
    kept: Kept,
    name: SharedString,
    model: Entity<WallpaperModel>,
    /// The key that keeps, and whether it lies on a light button.
    cap: Option<(&'static str, bool)>,
    tip: SharedString,
    dress: Dress,
    on_keep: OnKeep,
}

/// `kept` is the library's picture, once there is one.
pub fn keep_button(id: impl Into<ElementId>, kept: Option<&Picture>, model: &Entity<WallpaperModel>, cx: &App) -> KeepButton {
    KeepButton {
        id: id.into(),
        kept: Kept::of(kept, model.read(cx)),
        name: kept.map(|kept| kept.name.clone().into()).unwrap_or_default(),
        model: model.clone(),
        cap: None,
        tip: SharedString::default(),
        dress: Rc::new(|plate| plate),
        on_keep: Rc::new(|_, _| ()),
    }
}

impl KeepButton {
    pub fn cap(mut self, key: &'static str, is_light: bool) -> Self {
        self.cap = Some((key, is_light));
        self
    }
    /// What it says about itself while there is something to keep.
    pub fn tip(mut self, tip: impl Into<SharedString>) -> Self {
        self.tip = tip.into();
        self
    }
    /// The kind of button it is, and its sizes.
    pub fn dress(mut self, dress: impl Fn(Plate) -> Plate + 'static) -> Self {
        self.dress = Rc::new(dress);
        self
    }
    pub fn on_keep(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_keep = Rc::new(f);
        self
    }

    /// How wide it wants to be with these words, without its key.
    pub fn width(kept: &Kept, has_choice: bool, pad: f32, window: &Window) -> f32 {
        let words = kept.says();
        let font = Font { weight: FontWeight::MEDIUM, ..gpui::font(SANS) };
        let run = TextRun { len: words.len(), font, color: gpui::white(), background_color: None, underline: None, strikethrough: None };
        let words = f32::from(window.text_system().layout_line(words, px(14.0), &[run], None).width);
        let dot = if matches!(kept, Kept::Shows(_)) { DOT + 8.0 } else { 0.0 };
        let more = if has_choice && *kept != Kept::Not { 19.0 } else { 0.0 };
        (words + dot + more + 2.0 * pad + 2.0).ceil()
    }
}

const DOT: f32 = 8.0;

impl RenderOnce for KeepButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { id, kept, name, model, cap, tip, dress, on_keep } = self;
        let since = window.use_keyed_state(child_id(&id, "kept"), cx, |_, _| None::<Instant>);
        let has_choice = has_choice(model.read(cx));
        let (is_kept, shows) = (kept != Kept::Not, matches!(kept, Kept::Shows(_)));
        let (words, has_more) = (kept.says(), has_choice && is_kept);
        let parts = child_id(&id, "words");
        let fill = move |ink: Hsla, _: f32| {
            let part = |name: &'static str| child_id(&parts, name);
            let cap = cap.filter(|_| !is_kept).map(|(key, is_light)| {
                let cap = key_cap(key);
                div().pl(r(10.0)).child(if is_light { cap.on_light() } else { cap })
            });
            let more = has_more.then(|| div().pl(r(5.0)).child(icon(Icon::ChevronDown, 14.0).text_color(ink)));
            div()
                .flex()
                .flex_none()
                .items_center()
                .child(hug(part("dot"), div().flex().children(shows.then(|| div().pr(r(8.0)).child(dot(DOT).size(r(DOT)))))))
                .child(line(part("line"), words))
                .child(hug(part("cap"), div().flex().children(cap)))
                .child(hug(part("more"), div().flex().children(more)))
        };
        let is_still = shows && !has_more;
        let tip = match &kept {
            Kept::Not => Some(tip).filter(|tip| !tip.is_empty()),
            Kept::Is(_) => Some(format!("{name} is in the library").into()),
            Kept::Shows(_) => has_more.then(|| "Choose the display".into()),
        };
        let button = dress(plate(child_id(&id, "plate"), fill)).rests().on(shows).still(is_still);
        let button = button.when_some(tip, Plate::tip);
        let button = menu(child_id(&id, "menu"), move |_| button).disabled(is_still).items(move |window, cx| {
            match &kept {
                Kept::Not => {
                    since.update(cx, |since, _| *since = Some(Instant::now()));
                    on_keep(window, cx);
                }
                Kept::Is(_) if since.read(cx).is_some_and(|since| since.elapsed() < TWICE) => {}
                Kept::Is(id) | Kept::Shows(id) if has_more => return displays(id, &model, cx),
                Kept::Is(id) => put_on(id, None, &model, cx),
                Kept::Shows(_) => {}
            }
            Vec::new()
        });
        // It lies on pictures that hear clicks, too.
        div().id(id).flex_none().rounded(px(look::RADIUS)).child(button).on_click(|_, _, cx| cx.stop_propagation())
    }
}

#[cfg(test)]
mod tests;
