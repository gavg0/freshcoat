//! What an open collection does to its pictures and lights.

use freshcoat_kit::{Mode, PictureSlot, Place, SunLight};
use freshcoat_model::{AccentText, RingOrder, has_own_pictures, is_swapped};
use freshcoat_render::MacAccent;
use gpui::AsyncApp;

use crate::{desk::*, tests};

const DAY: &str = "starter-long-day";
const NOON: &str = "starter-high-noon";

tests![
    the_accent_row_says_where_it_comes_from,
    pictures_move_and_join_at_a_position,
    a_picture_lands_where_it_was_dropped,
    taking_one_out_can_be_undone,
    a_light_is_swapped_and_put_back,
    the_main_picture_takes_over_its_own_swap,
    a_picture_for_all_lights_replaces_six_own_ones,
    among_five_own_pictures_the_main_one_stays_as_it_is,
    a_picture_that_is_there_as_it_is_stays_when_another_light_loses_its,
    undo_of_a_dropped_photo_brings_back_what_was_there,
    without_another_picture_all_six_are_lit_again,
    putting_back_can_be_undone,
    the_first_picture_in_an_empty_collection_gets_all_lights,
    the_page_knows_which_light_is_on_after_skip,
];

async fn the_accent_row_says_where_it_comes_from(_: AsyncApp) {
    let says = |chosen, current, comes| AccentText::after(chosen, Some(MacAccent::Red), current, comes);
    assert_eq!(says(MacAccent::Red, Some(MacAccent::Blue), false), " would fit as the accent");
    assert_eq!(says(MacAccent::Red, Some(MacAccent::Blue), true), " comes with this picture");
    assert_eq!(says(MacAccent::Red, Some(MacAccent::Red), true), " is the accent");
    assert_eq!(says(MacAccent::Pink, None, false), " as the accent");
}

async fn pictures_move_and_join_at_a_position(_: AsyncApp) {
    let list = |text: &str| text.split_whitespace().map(str::to_owned).collect::<Vec<_>>();
    let placed = |id: &str, pictures: &str, shown: &str, at| RingOrder::placed(id, &list(pictures), &list(shown), at).join(" ");
    let all = "a b c d";
    assert_eq!(placed("b", all, all, 0), "b a c d");
    assert_eq!(placed("b", all, all, 3), "a c d b");
    assert_eq!(placed("b", all, all, 1), all);
    assert_eq!(placed("x", all, all, 2), "a b x c d");
    assert_eq!(placed("x", "", "", 9), "x");
    assert_eq!(placed("d", "a gone b d", "a b d", 1), "a gone d b");
}

fn desk(cx: AsyncApp) -> Desk {
    Desk::new(Vec::new(), false, cx)
}

fn slot(desk: &Desk, id: &str, light: SunLight) -> PictureSlot {
    desk.collection(id).sun_slot(light).unwrap()
}

fn swap(desk: &Desk, light: SunLight, picture: &str, id: &str) {
    desk.go(|model, cx| model.swap(light, picture, id, cx));
}

fn put_back(desk: &Desk, light: SunLight, id: &str) {
    desk.go(|model, cx| model.put_back(light, id, cx));
}

fn use_in_six(desk: &Desk, picture: &str, id: &str) {
    desk.go(|model, cx| model.use_in_six_lights(picture, id, cx));
}

async fn a_picture_lands_where_it_was_dropped(cx: AsyncApp) {
    let desk = desk(cx);
    let mut list = desk.collection(GLASS).pictures;
    let place = |at| desk.go(|model, cx| model.place_picture(BLUE, GLASS, at, cx));
    place(3);
    list.insert(3, BLUE.into());
    assert_eq!(desk.collection(GLASS).pictures, list);
    place(0);
    list.remove(3);
    list.insert(0, BLUE.into());
    assert_eq!(desk.collection(GLASS).pictures, list);
}

async fn taking_one_out_can_be_undone(cx: AsyncApp) {
    let desk = desk(cx);
    let before = desk.collection(GLASS).pictures;
    desk.go(|model, cx| model.take_out(&before[2], GLASS, cx));
    assert_eq!(desk.collection(GLASS).pictures.len(), before.len() - 1);
    desk.undo();
    assert_eq!(desk.collection(GLASS).pictures, before);
}

async fn a_light_is_swapped_and_put_back(cx: AsyncApp) {
    let desk = desk(cx);
    swap(&desk, SunLight::Noon, BLUE, HALO);
    assert!(slot(&desk, HALO, SunLight::Noon) == PictureSlot::new(BLUE) && desk.collection(HALO).pictures.iter().any(|id| id == BLUE));
    put_back(&desk, SunLight::Noon, HALO);
    assert_eq!(slot(&desk, HALO, SunLight::Noon), PictureSlot::lit(HALO, SunLight::Noon));
    // The main picture itself isn't a swap: it is shown in that light.
    swap(&desk, SunLight::Night, HALO, HALO);
    assert_eq!(slot(&desk, HALO, SunLight::Night), PictureSlot::lit(HALO, SunLight::Night));
}

async fn the_main_picture_takes_over_its_own_swap(cx: AsyncApp) {
    let desk = desk(cx);
    use_in_six(&desk, DROPS, HALO);
    assert!(desk.collection(HALO).sun.swaps.is_empty());
    assert_eq!(slot(&desk, HALO, SunLight::Night), PictureSlot::lit(DROPS, SunLight::Night));
}

async fn a_picture_for_all_lights_replaces_six_own_ones(cx: AsyncApp) {
    let desk = desk(cx);
    let before = desk.collection(DAY);
    assert!(has_own_pictures(&before.sun) && !is_swapped(&before, SunLight::Noon) && is_swapped(&before, SunLight::Dawn));
    use_in_six(&desk, BLUE, DAY);
    assert!(SunLight::ALL.into_iter().all(|light| slot(&desk, DAY, light) == PictureSlot::lit(BLUE, light)));
    let after = desk.collection(DAY).pictures;
    assert!(before.pictures.iter().all(|id| after.contains(id)));
    desk.undo();
    let mut five = desk.collection(DAY);
    assert_eq!((&five.sun, &five.pictures), (&before.sun, &before.pictures));
    five.sun.swaps.remove(&SunLight::Dawn);
    desk.save(&five);
    use_in_six(&desk, BLUE, DAY);
    assert_eq!(slot(&desk, DAY, SunLight::Dawn), PictureSlot::lit(BLUE, SunLight::Dawn));
    assert_eq!(slot(&desk, DAY, SunLight::Noon), PictureSlot::new(NOON));
}

/// Long Day has a picture for every light, and its main one, High Noon, is Noon's.
async fn among_five_own_pictures_the_main_one_stays_as_it_is(cx: AsyncApp) {
    let desk = desk(cx);
    let (before, as_it_is) = (desk.collection(DAY), PictureSlot::new(NOON));
    // What a click on its tile in the library does while Noon is chosen, and a drop.
    put_back(&desk, SunLight::Noon, DAY);
    assert!(desk.collection(DAY) == before && desk.notice().is_none());
    swap(&desk, SunLight::Noon, NOON, DAY);
    assert_eq!(desk.collection(DAY), before);

    swap(&desk, SunLight::Noon, BLUE, DAY);
    put_back(&desk, SunLight::Noon, DAY);
    assert!(slot(&desk, DAY, SunLight::Noon) == as_it_is && desk.collection(DAY).sun == before.sun);
    swap(&desk, SunLight::Noon, BLUE, DAY);
    swap(&desk, SunLight::Noon, NOON, DAY);
    assert_eq!(slot(&desk, DAY, SunLight::Noon), as_it_is);
    put_back(&desk, SunLight::Dawn, DAY);
    assert_eq!(slot(&desk, DAY, SunLight::Dawn), as_it_is);
}

async fn a_picture_that_is_there_as_it_is_stays_when_another_light_loses_its(cx: AsyncApp) {
    let desk = desk(cx);
    desk.go(|model, cx| model.remove("starter-first-light", DAY, cx));
    assert_eq!(slot(&desk, DAY, SunLight::Dawn), PictureSlot::lit(NOON, SunLight::Dawn));
    put_back(&desk, SunLight::Noon, DAY);
    swap(&desk, SunLight::Noon, NOON, DAY);
    assert_eq!(slot(&desk, DAY, SunLight::Noon), PictureSlot::new(NOON));
}

async fn undo_of_a_dropped_photo_brings_back_what_was_there(cx: AsyncApp) {
    let desk = desk(cx);
    let (file, before) = (desk.photo("beach.png"), desk.collection(HALO));
    let night = |model: &mut freshcoat_model::WallpaperModel, ids: &[String], cx: &mut gpui::Context<freshcoat_model::WallpaperModel>| {
        model.swap(SunLight::Night, &ids[0], HALO, cx)
    };
    desk.go(|model, cx| model.bring_photos(vec![file.clone()], HALO, cx, night));
    desk.until(|model| model.notice().is_some()).await;
    let after = desk.collection(HALO);
    let photo = after.sun.swaps[&SunLight::Night].clone();
    assert!(photo != DROPS && after.pictures.contains(&photo));
    desk.undo();
    let undone = desk.collection(HALO);
    assert_eq!((undone.sun, undone.pictures), (before.sun, before.pictures));
    assert!(desk.read(|model| model.picture(&photo).is_none()));

    // A photo a Focus uses already stays with it.
    let known = desk.go(|model, cx| model.bring_in(vec![file.clone()], cx)).await.remove(0);
    let id = desk.go(|model, cx| model.keep_photo(&known, cx)).id;
    let mut focused = desk.collection(GLASS);
    focused.focus = vec![sleep(&id)];
    desk.save(&focused);
    desk.go(|model, cx| {
        model.dismiss_notice(cx);
        model.bring_photos(vec![file], GLASS, cx, |model, ids, cx| model.add(ids, GLASS, None, cx));
    });
    desk.until(|model| model.notice().is_some()).await;
    assert!(desk.collection(GLASS).pictures.contains(&id));
    desk.undo();
    let undone = desk.collection(GLASS);
    assert_eq!((undone.pictures, undone.focus), (focused.pictures, focused.focus));
    assert!(desk.read(|model| model.picture(&id).is_some()));
}

async fn without_another_picture_all_six_are_lit_again(cx: AsyncApp) {
    let desk = desk(cx);
    SunLight::ALL.into_iter().for_each(|light| swap(&desk, light, BLUE, HALO));
    assert!(has_own_pictures(&desk.collection(HALO).sun));
    SunLight::ALL.into_iter().take(5).for_each(|light| put_back(&desk, light, HALO));
    let last = desk.collection(HALO);
    put_back(&desk, SunLight::Night, HALO);
    assert!(desk.collection(HALO).sun.swaps.is_empty());
    assert_eq!(slot(&desk, HALO, SunLight::Golden), PictureSlot::lit(HALO, SunLight::Golden));
    // Undo brings back the ones that were cleared along with it.
    desk.undo();
    assert_eq!(desk.collection(HALO).sun, last.sun);
}

async fn putting_back_can_be_undone(cx: AsyncApp) {
    let desk = desk(cx);
    swap(&desk, SunLight::Golden, BLUE, HALO);
    for (id, light, text) in
        [(DAY, SunLight::Dawn, "Dawn shows High Noon now"), (HALO, SunLight::Golden, "Golden hour shows Slow Halo now")]
    {
        let before = desk.collection(id).sun;
        put_back(&desk, light, id);
        assert!(desk.collection(id).sun != before && desk.notice().as_deref() == Some(text));
        desk.undo();
        assert_eq!(desk.collection(id).sun, before);
    }
}

async fn the_first_picture_in_an_empty_collection_gets_all_lights(cx: AsyncApp) {
    let desk = desk(cx);
    let made = desk.go(|model, cx| model.new_collection("New", Vec::new(), Mode::Sun, cx));
    swap(&desk, SunLight::Golden, BLUE, &made.id);
    assert!(SunLight::ALL.into_iter().all(|light| slot(&desk, &made.id, light) == PictureSlot::lit(BLUE, light)));
}

async fn the_page_knows_which_light_is_on_after_skip(cx: AsyncApp) {
    let desk = Desk::new(vec![laptop()], false, cx);
    desk.go(|model, cx| model.set_place(Some(Place::new("Berlin", 52.5, 13.37)), cx));
    let light = || desk.read(|model| model.slot_now(model.collection(HALO).unwrap())).map(|slot| slot.light.unwrap_or(SunLight::Night));
    let natural = desk.read(|model| model.schedule().light(&model.collection(HALO).unwrap().sun, model.now()).light);
    assert_eq!(light(), Some(natural));
    desk.set(shows(HALO), None);
    desk.go(|model, cx| model.skip(None, cx));
    assert_eq!(light(), Some(natural.next()));
}
