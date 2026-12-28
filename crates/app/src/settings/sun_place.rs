//! Where sunrise and sunset are taken from. The name you type only leaves the Mac when you press return.

use std::ops::Range;

use freshcoat_desktop::{PlaceHit, PlaceSearch, find_place};
use freshcoat_kit::{Date, Place, Schedule};
use freshcoat_model::WallpaperModel;
use freshcoat_ui::{Field, FieldDid, Follow, Icon, SNAPPY, button, fg, key_cap, mono, motion::grow, panel, sans, space, text, text_field};
use gpui::{
    AppContext, Context, Entity, FontWeight, IntoElement, ParentElement, Render, Styled, Subscription, Task, Window, div,
    linear_color_stop, linear_gradient, prelude::FluentBuilder, px, relative,
};
use jiff::tz::TimeZone;

use super::parts::{PAD, swap};

#[derive(Clone, Debug, PartialEq)]
pub enum Search {
    Idle,
    Looking,
    Answer(PlaceSearch),
}

/// How answers come. The lab has its own, so it asks nobody.
pub type Find = std::rc::Rc<dyn Fn(&str) -> std::pin::Pin<Box<dyn Future<Output = PlaceSearch>>>>;

pub fn ask_apple() -> Find {
    std::rc::Rc::new(|name| Box::pin(find_place(name)))
}

pub struct SunPlace {
    model: Entity<WallpaperModel>,
    find: Find,
    field: Entity<Field>,
    search: Search,
    /// What the list shows while it closes.
    last: Option<PlaceSearch>,
    asking: Option<Task<()>>,
    times: [Follow; 2],
    _watch: [Subscription; 2],
}

impl SunPlace {
    pub fn new(model: Entity<WallpaperModel>, find: Find, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| Field::new("", window, cx).icon(Icon::MagnifyingGlass).placeholder("Another city", cx));
        let watch = [
            cx.observe(&model, |own, _, cx| {
                own.aim(cx);
                cx.notify();
            }),
            cx.subscribe_in(&field, window, |own, _, did, window, cx| match did {
                FieldDid::Change(_) => own.forget(cx),
                FieldDid::Done(_) if window.last_input_was_keyboard() => own.look(window, cx),
                // A click elsewhere ends typing too, and asks nobody.
                FieldDid::Done(_) => {}
                FieldDid::Cancel => own.forget(cx),
            }),
        ];
        let times = sun(&model, cx).map(|part| Follow::new(part, SNAPPY));
        Self { model, find, field, search: Search::Idle, last: None, asking: None, times, _watch: watch }
    }

    fn aim(&mut self, cx: &gpui::App) {
        for (time, to) in self.times.iter_mut().zip(sun(&self.model, cx)) {
            time.to(to);
        }
    }

    fn forget(&mut self, cx: &mut Context<Self>) {
        self.asking = None;
        self.search = Search::Idle;
        self.field.update(cx, |field, cx| field.set_wrong(false, cx));
        cx.notify();
    }

    /// You stay in the field with all of it selected, so another name can be typed right away.
    fn look(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let wanted = self.field.read(cx).text(cx).trim().to_owned();
        if wanted.is_empty() {
            return self.forget(cx);
        }
        self.field.update(cx, |field, cx| field.take(window, cx));
        self.search = Search::Looking;
        let answer = (self.find)(&wanted);
        self.asking = Some(cx.spawn(async move |this, cx| {
            let answer = answer.await;
            this.update(cx, |own, cx| {
                let failed = matches!(answer, PlaceSearch::Failed(_));
                own.field.update(cx, |field, cx| field.set_wrong(failed, cx));
                own.last = Some(answer.clone());
                own.search = Search::Answer(answer);
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn choose(&mut self, place: Option<Place>, window: &mut Window, cx: &mut Context<Self>) {
        self.model.update(cx, |model, cx| model.set_place(place, cx));
        window.blur(cx);
        let field = self.field.clone();
        // Emptied once the blur is through, or the field takes it for something typed.
        cx.defer(move |cx| field.update(cx, |field, cx| field.show("", cx)));
        self.forget(cx);
    }

    fn answer(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let shown = matches!(self.search, Search::Answer(_));
        let inside = match &self.last {
            Some(PlaceSearch::Found(hits)) => div()
                .mx(px(-8.0))
                .flex()
                .flex_col()
                .children(hits.iter().enumerate().map(|(i, hit)| self.hit(i, hit, cx)))
                .into_any_element(),
            Some(PlaceSearch::Failed(why)) => sans(text::LABEL).text_color(fg().opacity(0.78)).child(why.clone()).into_any_element(),
            None => div().into_any_element(),
        };
        grow("answer", div().pt(px(space::S)).child(inside)).shown(shown).entering()
    }

    fn hit(&self, i: usize, hit: &PlaceHit, cx: &Context<Self>) -> impl IntoElement + use<> {
        let place = hit.place.clone();
        super::pick::pick(("hit", i), cx.listener(move |own, _, window, cx| own.choose(Some(place.clone()), window, cx)))
            .child(sans(text::BODY).font_weight(FontWeight::MEDIUM).truncate().child(hit.place.name.clone()))
            .when(!hit.region.is_empty(), |el| {
                el.child(sans(text::META).text_color(fg().opacity(0.66)).truncate().child(hit.region.clone()))
            })
    }

    fn status(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let is_typed = !self.field.read(cx).text(cx).trim().is_empty();
        div().absolute().right(px(12.0)).top_0().bottom_0().flex().items_center().map(|el| match self.search {
            Search::Looking => el.child(sans(text::META).text_color(fg().opacity(0.6)).child("Looking…")),
            Search::Idle if is_typed => el.child(key_cap("return")),
            _ => el,
        })
    }
}

/// Sunrise and sunset today as parts of the day.
fn sun(model: &Entity<WallpaperModel>, cx: &gpui::App) -> [f32; 2] {
    let model = model.read(cx);
    let day = Schedule::new(model.place().clone(), model.zone().clone()).sun(model.now());
    let [rise, set] = [day.sunrise, day.sunset].map(|time| part_of_day(time, model.zone()));
    // Far away the sun can still be up at this Mac's midnight.
    [rise, if set < rise { set + 1.0 } else { set }]
}

fn part_of_day(time: Date, zone: &TimeZone) -> f32 {
    let clock = time.to_zoned_datetime(zone.clone()).time();
    (f32::from(clock.hour()) * 60.0 + f32::from(clock.minute())) / 1440.0
}

fn clock(part: f32) -> String {
    let minutes = (part * 1440.0).round() as i32 % 1440;
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

/// The day as a line, light where the sun is up.
fn day_line([rise, set]: [f32; 2], now: f32) -> impl IntoElement {
    let night = gpui::rgb(0x2B3556).into();
    let warm = gpui::rgb(0xF08A4B).into();
    let noon = gpui::rgb(0xF6DDA9).into();
    // The colours of dawn and dusk reach a little into the night.
    let edge = 0.03;
    let part =
        |range: Range<f32>| div().absolute().top_0().bottom_0().left(relative(range.start)).w(relative((range.end - range.start).max(0.0)));
    let blend = |range: Range<f32>, from: gpui::Hsla, to: gpui::Hsla| {
        part(range).bg(linear_gradient(90.0, linear_color_stop(from, 0.0), linear_color_stop(to, 1.0)))
    };
    let middle = (rise + set) / 2.0;
    div()
        .relative()
        .h(px(22.0))
        .child(div().absolute().left_0().right_0().top(px(7.0)).h(px(8.0)).rounded(px(4.0)).overflow_hidden().bg(night).children(
            [0.0, 1.0].into_iter().filter(|back| set + edge > *back).flat_map(|back| {
                let (rise, middle, set) = (rise - back, middle - back, set - back);
                [
                    blend(rise - edge..rise, night, warm),
                    blend(rise..middle, warm, noon),
                    blend(middle..set, noon, warm),
                    blend(set..set + edge, warm, night),
                ]
            }),
        ))
        .child(div().absolute().top_0().bottom_0().left(relative(now)).ml(px(-2.0)).w(px(4.0)).rounded(px(2.0)).bg(fg()))
}

impl Render for SunPlace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let model = self.model.read(cx);
        let (place, zone) = (model.place().clone(), model.zone().clone());
        let own_city = Place::time_zone_city(&zone);
        let is_set = model.state().place.as_ref().is_some_and(|set| *set != own_city);
        let now = part_of_day(model.now(), &zone);
        let shown = self.times.each_mut().map(|time| time.now(window));
        let [rise, set] = self.times.each_ref().map(|time| time.target());
        let time = |name: &'static str, part: f32| {
            div()
                .flex()
                .items_center()
                .gap(px(7.0))
                .child(sans(text::LABEL).text_color(fg().opacity(0.68)).child(name))
                .child(mono(text::LABEL).child(clock(part)))
        };
        panel()
            .flex()
            .flex_col()
            .p(px(PAD))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(space::M))
                    .child(
                        sans(text::BODY)
                            .font_weight(FontWeight::MEDIUM)
                            .min_w_0()
                            .child(swap("sun-place", format!("Sun times for {}", place.name))),
                    )
                    .child(sans(text::LABEL).text_color(fg().opacity(0.68)).child("For collections that go with the sun")),
            )
            .child(div().pt(px(space::M)).child(day_line(shown, now)))
            .child(div().pt(px(space::XS)).flex().justify_between().child(time("Sunrise", rise)).child(time("Sunset", set)))
            .child(div().relative().mt(px(space::M)).child(text_field(&self.field)).child(self.status(cx)))
            .child(self.answer(cx))
            .child(
                grow(
                    "own-city",
                    div().pt(px(space::S)).flex().child(
                        button("own-city-button", format!("Use the time zone's city, {}", own_city.name))
                            .small()
                            .icon(Icon::Location)
                            .on_click(cx.listener(|own, _, window, cx| own.choose(None, window, cx))),
                    ),
                )
                .shown(is_set),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_of_a_day_are_times() {
        assert_eq!(clock(0.5), "12:00");
        assert_eq!(clock(7.0 / 24.0 + 5.0 / 1440.0), "07:05");
        assert_eq!(clock(1.0), "00:00");
    }
}
