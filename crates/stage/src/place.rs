//! Where the sun is taken from, in a panel over the button with the city. The name you type only leaves the Mac when you
//! press return.

use std::{pin::Pin, rc::Rc};

use freshcoat_desktop::{PlaceHit, PlaceSearch, find_place};
use freshcoat_kit::Place;
use freshcoat_model::WallpaperModel;
use freshcoat_ui::{
    Field, FieldDid, Icon, Presence, SNAPPY, button, fg, ground, key_cap, motion::grow, muted, panel, sans, space, text, text_field, touch,
    wire,
};
use gpui::{
    AnyElement, AppContext, Context, Entity, EventEmitter, FontWeight, InteractiveElement, IntoElement, MouseDownEvent, ParentElement,
    Render, StatefulInteractiveElement, Styled, Subscription, Task, Window, div, prelude::FluentBuilder, px,
};

use crate::{
    day::{self, DayStarts},
    page::{Scene, StagePage},
};

/// How answers come. The lab has its own, so it asks nobody.
pub type Find = Rc<dyn Fn(&str) -> Pin<Box<dyn Future<Output = PlaceSearch>>>>;

pub(crate) fn ask_apple() -> Find {
    Rc::new(|name| Box::pin(find_place(name)))
}

const WIDE: f32 = 348.0;

enum Search {
    Idle,
    Looking,
    Answer,
}

/// A place was chosen.
pub(crate) struct Chose;

pub(crate) struct PlacePanel {
    model: Entity<WallpaperModel>,
    find: Find,
    field: Entity<Field>,
    search: Search,
    /// What the list shows while it closes.
    last: Option<PlaceSearch>,
    asking: Option<Task<()>>,
    _watch: [Subscription; 2],
}

impl EventEmitter<Chose> for PlacePanel {}

impl PlacePanel {
    fn new(model: Entity<WallpaperModel>, find: Find, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| Field::new("", window, cx).icon(Icon::MagnifyingGlass).placeholder("Another city", cx));
        let watch = [
            cx.observe(&model, |_, _, cx| cx.notify()),
            cx.subscribe_in(&field, window, |own, _, did, window, cx| match did {
                FieldDid::Change(_) => own.forget(cx),
                FieldDid::Done(_) if window.last_input_was_keyboard() => own.look(window, cx),
                // A click elsewhere ends typing too, and asks nobody.
                FieldDid::Done(_) => {}
                FieldDid::Cancel => cx.emit(Chose),
            }),
        ];
        field.update(cx, |field, cx| field.take(window, cx));
        Self { model, find, field, search: Search::Idle, last: None, asking: None, _watch: watch }
    }

    fn forget(&mut self, cx: &mut Context<Self>) {
        (self.asking, self.search) = (None, Search::Idle);
        self.field.update(cx, |field, cx| field.set_wrong(false, cx));
        cx.notify();
    }

    fn look(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Return let go of the keys, but you may want to type another one.
        self.field.update(cx, |field, cx| field.take(window, cx));
        let wanted = self.field.read(cx).text(cx).trim().to_owned();
        if wanted.is_empty() {
            return self.forget(cx);
        }
        self.search = Search::Looking;
        let answer = (self.find)(&wanted);
        self.asking = Some(cx.spawn(async move |this, cx| {
            let answer = answer.await;
            this.update(cx, |own, cx| {
                let failed = matches!(answer, PlaceSearch::Failed(_));
                own.field.update(cx, |field, cx| field.set_wrong(failed, cx));
                own.last = Some(answer);
                own.search = Search::Answer;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn choose(&mut self, place: Option<Place>, cx: &mut Context<Self>) {
        self.model.update(cx, |model, cx| model.set_place(place, cx));
        cx.emit(Chose);
    }

    fn hit(&self, i: usize, hit: &PlaceHit, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let place = hit.place.clone();
        let (own, now) = touch(("hit", i), false, false, window, cx);
        let el = div()
            .id(("hit", i))
            .p(px(space::XS))
            .rounded(px(10.0))
            .bg(fg().opacity(0.08 * now.hover + 0.05 * now.press))
            .cursor_pointer()
            .on_click(cx.listener(move |own, _, _, cx| own.choose(Some(place.clone()), cx)));
        wire(el, &own, false)
            .child(sans(text::BODY).font_weight(FontWeight::MEDIUM).truncate().child(hit.place.name.clone()))
            .when(!hit.region.is_empty(), |el| el.child(sans(text::META).text_color(muted()).truncate().child(hit.region.clone())))
            .into_any_element()
    }

    fn answer(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let shown = matches!(self.search, Search::Answer);
        let inside = match &self.last {
            Some(PlaceSearch::Found(hits)) => {
                let hits: Vec<AnyElement> = hits.iter().enumerate().map(|(i, hit)| self.hit(i, hit, window, cx)).collect();
                div().mx(px(-8.0)).flex().flex_col().children(hits).into_any_element()
            }
            Some(PlaceSearch::Failed(why)) => sans(text::LABEL).text_color(fg().opacity(0.78)).child(why.clone()).into_any_element(),
            None => div().into_any_element(),
        };
        grow("answer", div().pt(px(space::S)).child(inside)).shown(shown).entering()
    }
}

impl Render for PlacePanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let model = self.model.read(cx);
        let (place, own_city) = (model.place().clone(), Place::time_zone_city(model.zone()));
        let is_set = model.state().place.as_ref().is_some_and(|set| *set != own_city);
        let [rise, set] = DayStarts::new(model.schedule(), model.now()).sun();
        let is_typed = !self.field.read(cx).text(cx).trim().is_empty();
        let status = match self.search {
            Search::Looking => Some(sans(text::META).text_color(muted()).child("Looking…").into_any_element()),
            Search::Idle if is_typed => Some(key_cap("return").into_any_element()),
            _ => None,
        };
        let status = status.map(|el| div().absolute().right(px(10.0)).top_0().bottom_0().flex().items_center().child(el));
        let own_name = format!("Use the time zone's city, {}", own_city.name);
        div()
            .p(px(space::M))
            .flex()
            .flex_col()
            .child(sans(text::BODY).font_weight(FontWeight::MEDIUM).truncate().child(format!("Sun times for {}", place.name)))
            .child(sans(text::LABEL).mt(px(2.0)).text_color(muted()).child(format!(
                "Sunrise {}, sunset {}",
                day::text(rise),
                day::text(set)
            )))
            .child(div().relative().mt(px(space::S)).child(text_field(&self.field)).children(status))
            .child(self.answer(window, cx))
            .child(
                grow(
                    "own-city",
                    div().pt(px(space::S)).flex().child(
                        button("own-city-button", own_name)
                            .small()
                            .icon(Icon::Location)
                            .on_click(cx.listener(|own, _, _, cx| own.choose(None, cx))),
                    ),
                )
                .shown(is_set),
            )
    }
}

impl StagePage {
    pub(crate) fn toggle_place(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.close_place(window, cx) {
            let (model, find) = (self.model.clone(), self.find.clone());
            let made = cx.new(|cx| PlacePanel::new(model, find, window, cx));
            cx.subscribe_in(&made, window, |own, _, _: &Chose, window, cx| _ = own.close_place(window, cx)).detach();
            self.place = Some((made, Presence::entering(SNAPPY)));
        }
        cx.notify();
    }

    pub(crate) fn close_place(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((_, shown)) = self.place.as_mut().filter(|(_, shown)| shown.is_shown()) else { return false };
        shown.show(false);
        window.focus(&self.focus, cx);
        cx.notify();
        true
    }

    pub(crate) fn place_layer(&mut self, scene: &Scene, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !scene.is_sun() {
            self.close_place(window, cx);
        }
        let (view, shown) = self.place.as_mut()?;
        let much = shown.now(window);
        if shown.is_gone() {
            self.place = None;
            return None;
        }
        let button = self.place_button.get();
        let left = f32::from(button.left()).clamp(24.0, (scene.frame.wide - WIDE - 24.0).max(24.0));
        let bottom = scene.frame.high - scene.frame.row() + 10.0 - 10.0 * (1.0 - much);
        let el = div()
            .absolute()
            .left(px(left))
            .bottom(px(bottom))
            .w(px(WIDE))
            .occlude()
            .opacity(much.min(1.0))
            .on_mouse_down_out(cx.listener(move |own, event: &MouseDownEvent, window, cx| {
                // The button closes it itself.
                if !own.place_button.get().contains(&event.position) {
                    own.close_place(window, cx);
                }
            }))
            .child(div().absolute().inset_0().rounded(px(16.0)).bg(ground()))
            .child(panel().strong().radius(16.0).child(view.clone()));
        Some(el.into_any_element())
    }
}
