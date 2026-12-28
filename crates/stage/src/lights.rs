//! The first row of a sun collection: where the sun is watched, whether one picture is lit six times or every light has its
//! own, and what can be changed about a chosen light.

use freshcoat_kit::SunLight;
use freshcoat_model::{has_own_pictures, is_swapped};
use freshcoat_ui::{Icon, button, muted, sans, segmented};
use gpui::{
    AnyElement, App, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, canvas, div, prelude::FluentBuilder, px,
};

use crate::{
    day,
    look::name_of,
    page::{Scene, StagePage},
    parts::swap,
    rhythm::{NARROW, quiet, row, text_width},
};

const CHOICE: [&str; 2] = ["A picture for every light", "One picture in six lights"];
const GAP: f32 = 16.0;

impl StagePage {
    pub(crate) fn sun_part(&mut self, scene: &Scene, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let place = self.model.read(cx).place().name.clone();
        let is_open = self.place.as_ref().is_some_and(|(_, shown)| shown.is_shown());
        let at = self.place_button.clone();
        let has_choice = !scene.is_empty() && scene.all.pictures.len() > 1;
        let mut free = self.rhythm.room(scene);
        let choice_wide = CHOICE.iter().map(|words| text_width(words, window) + 26.0).sum::<f32>() + 8.0;
        let place_wide = text_width(&place, window) + 50.0;
        // The city gives way before the choice does.
        let is_short = has_choice && free < choice_wide + GAP + place_wide;
        free -= if is_short { 32.0 } else { place_wide };
        if has_choice {
            free -= GAP + choice_wide;
        }
        let hint = if scene.is_empty() { "The six lights of the day" } else { "Drag the pointer to see the day" };
        let note = if has_choice { self.others(scene, cx) } else { None };
        let words: SharedString = note.unwrap_or_else(|| hint.into());
        let has_words = free - self.rhythm.accent_room(window) >= GAP + text_width(&words, window) || !has_choice;
        row()
            .gap(px(GAP))
            .child(
                div()
                    .relative()
                    .child(
                        button("place", place.clone())
                            .small()
                            .icon(Icon::Location)
                            .on(is_open)
                            .map(|el| if is_short { el.icon_only() } else { el })
                            .map(|el| if is_open { el } else { el.tip(format!("Sun times for {place}")) })
                            .on_click(cx.listener(|own, _, window, cx| own.toggle_place(window, cx))),
                    )
                    .child(canvas(move |bounds, _, _| at.set(bounds), |_, _, _, _| {}).absolute().inset_0()),
            )
            .when(has_choice, |el| el.child(self.choice(scene, cx)))
            .when(has_words, |el| el.child(quiet(swap("sun-words", words)).when(has_choice, |el| el.text_color(muted()))))
            .into_any_element()
    }

    fn choice(&self, scene: &Scene, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let page = cx.entity();
        let is_one = !has_own_pictures(&scene.all.sun);
        segmented("lights", CHOICE, usize::from(is_one), move |at: usize, _: &mut Window, cx: &mut App| {
            page.update(cx, |own, cx| own.choose_lights(at == 1, cx));
        })
    }

    /// A click on what it is already changes nothing, unless some lights still use others.
    pub(crate) fn choose_lights(&mut self, one: bool, cx: &mut Context<Self>) {
        let Some(scene) = self.scene() else { return };
        let (sun, id) = (&scene.all.sun, self.id.clone());
        let is_every = has_own_pictures(sun);
        if one && !sun.swaps.is_empty() {
            // With one for every light the main one may be seen nowhere: then it is the one the window shows.
            let shown = self.on_stage(&scene, cx).map(|slot| slot.picture).filter(|_| is_every);
            let Some(main) = shown.or(scene.all.sun_picture().cloned()) else { return };
            self.model.update(cx, |model, cx| model.use_in_every_light(&main, &id, cx));
        } else if !one && !is_every {
            self.model.update(cx, |model, cx| model.use_for_every_light(&id, cx));
        }
        cx.notify();
    }

    /// "Night uses Ember Pour", while one picture is in the other lights.
    fn others(&self, scene: &Scene, cx: &App) -> Option<SharedString> {
        let model = self.model.read(cx);
        if has_own_pictures(&scene.all.sun) {
            return None;
        }
        let own: Vec<SunLight> = SunLight::ALL.into_iter().filter(|light| is_swapped(&scene.all, *light)).collect();
        let name = |light: SunLight| scene.all.sun.swaps.get(&light).map(|id| name_of(model, id)).unwrap_or_default();
        match own.as_slice() {
            [] => None,
            [one] => Some(format!("{} uses {}", one.title(), name(*one)).into()),
            [a, b] => Some(format!("{} and {} use others", a.title(), b.title()).into()),
            many => Some(format!("{} lights use others", many.len()).into()),
        }
    }

    pub(crate) fn light_part(&mut self, light: SunLight, scene: &Scene, cx: &mut Context<Self>) -> AnyElement {
        let start = scene.all.sun.start(light);
        let shown = self.track.shown[light as usize];
        let is_moved = scene.all.sun.starts.contains_key(&light);
        let picture = scene.all.sun_slot(light).map(|slot| name_of(self.model.read(cx), &slot.picture)).unwrap_or_default();
        let own = is_swapped(&scene.all, light);
        let words = format!("starts {}, {}", day::text(shown), start.text());
        row()
            .gap(px(12.0))
            .child(sans(15.0).font_weight(FontWeight::SEMIBOLD).whitespace_nowrap().child(light.title()))
            .child(quiet(words))
            .when(own && scene.frame.wide >= NARROW, |el| el.child(quiet(format!("with {picture}")).text_color(muted())))
            .when(own, |el| {
                el.child(button("put-back", "Put back").small().icon(Icon::Undo).on_click(cx.listener(move |own, _, _, cx| {
                    let id = own.id.clone();
                    own.model.update(cx, |model, cx| model.put_back(light, &id, cx));
                })))
            })
            .when(is_moved, |el| {
                el.child(
                    button("standard", "Standard time").small().on_click(cx.listener(move |own, _, _, cx| own.set_start(light, None, cx))),
                )
            })
            .into_any_element()
    }
}
