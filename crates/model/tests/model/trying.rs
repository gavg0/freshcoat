//! What a try-on carries, and the view that follows a hand.

use freshcoat_kit::{Mode, PictureSlot, PixelSize, Recipe, SunLight};
use freshcoat_model::{Draft, Images, LiveView, Navigator, OnNow, Route, TryThis};
use gpui::{AppContext, AsyncApp, Entity};

use crate::{desk::*, tests};

tests![
    a_recipe_finds_out_what_it_is,
    a_collection_starts_with_what_it_shows,
    the_lights_of_a_day_can_be_flipped_through,
    the_main_page_is_home,
    a_drag_ends_sharp,
    a_jump_and_back_to_where_the_hand_was,
    a_picture_on_screen_is_in_memory_once,
];

fn desk(cx: AsyncApp) -> Desk {
    Desk::new(vec![laptop(), wide()], false, cx)
}

fn recipe(desk: &Desk, id: &str) -> Recipe {
    desk.read(|model| model.picture(id).expect("a picture").recipe.clone())
}

async fn a_recipe_finds_out_what_it_is(cx: AsyncApp) {
    let desk = desk(cx);
    let known = recipe(&desk, EMBER);
    let this = desk.read(|model| TryThis::recipe(&known, model));
    assert_eq!((this.name.as_str(), this.picture.as_deref()), ("Ember Pour", Some(EMBER)));
    assert!(this.others.iter().any(|(_, recipe)| *recipe == known));
    let new = Recipe { grain: 0.77, ..known };
    let this = desk.read(|model| TryThis::recipe(&new, model));
    assert!(this.picture.is_none() && this.others.is_empty() && !this.name.is_empty());
    desk.go(|model, _| model.draft = Some(Draft::new(new.clone(), "Half done")));
    assert_eq!(desk.read(|model| TryThis::recipe(&new, model)).name, "Half done");
}

async fn a_collection_starts_with_what_it_shows(cx: AsyncApp) {
    let desk = desk(cx);
    let all = desk.collection(POSTERS).pictures;
    let this = desk.read(|model| TryThis::collection(POSTERS, Some(&all[2]), model)).expect("a collection");
    assert_eq!((this.picture.as_ref(), this.others.len(), &this.others[2].1), (Some(&all[2]), all.len(), &this.recipe));
    let alone = desk.read(|model| TryThis::picture(EMBER, [], model)).expect("a picture");
    assert!(alone.others.is_empty());
    assert!(desk.read(|model| TryThis::collection("gone", None, model).is_none() && TryThis::picture("gone", [], model).is_none()));
}

async fn the_lights_of_a_day_can_be_flipped_through(cx: AsyncApp) {
    let desk = desk(cx);
    let mut day = desk.collection(HALO);
    assert_eq!(day.mode, Mode::Sun);
    day.sun.swaps.insert(SunLight::Night, DROPS.into());
    desk.save(&day);
    let lights = desk.read(|model| model.strip(&day));
    let golden = lights.iter().find(|slot| slot.light == Some(SunLight::Golden)).expect("a light").clone();
    let this = desk.read(|model| TryThis::light(&golden, &lights, model)).expect("a light");
    assert_eq!((this.name.as_str(), &this.picture), ("Slow Halo, golden hour", &None));
    assert_eq!(Some(this.recipe.clone()), desk.read(|model| model.recipe(&golden)));
    assert!(this.others.len() > 3 && this.others.iter().any(|(_, recipe)| *recipe == this.recipe));
    let night = desk.read(|model| TryThis::light(&PictureSlot::new(DROPS), &lights, model)).expect("a light");
    assert_eq!((night.name.as_str(), night.picture.as_deref()), ("Night Drops", Some(DROPS)));
}

async fn the_main_page_is_home(cx: AsyncApp) {
    let desk = desk(cx.clone());
    assert_eq!(desk.read(|model| Route::Home.title(model)), "Home");
    let navigator = cx.clone().new(|_| Navigator::default());
    cx.clone().update_entity(&navigator, |navigator, cx| navigator.open(Route::Shuffle, cx));
    assert_eq!(cx.update(|cx| navigator.read(cx).back_title(&desk.model, cx)), Some("Home".into()));
    // Nothing to show has no name either.
    for collection in desk.read(|model| model.collections().to_vec()) {
        desk.save(&freshcoat_kit::WallpaperCollection { deleted_at: Some(now()), ..collection });
    }
    assert_eq!(desk.read(|model| model.on_now()), OnNow::default());
}

async fn until_sharp(desk: &Desk, live: &Entity<LiveView>) {
    for _ in 0..2000 {
        if desk.cx.read_entity(live, |live, _| live.is_sharp()) {
            return;
        }
        desk.wait(5).await;
    }
    panic!("it never got sharp");
}

async fn a_drag_ends_sharp(cx: AsyncApp) {
    let desk = desk(cx.clone());
    let live = cx.clone().new(|cx| LiveView::for_work(&desk.model, cx));
    let base = recipe(&desk, EMBER);
    let size = PixelSize::new(1728, 1117);
    for step in 0..40 {
        let next = Recipe { grain: step as f32 * 0.01, ..base.clone() };
        cx.clone().update_entity(&live, |live, cx| live.show_at(&next, size, false, cx));
        desk.wait(4).await;
        assert!(!cx.read_entity(&live, |live, _| live.is_sharp()));
    }
    until_sharp(&desk, &live).await;
    // Another size and another picture are one wish, and it isn't sharp any more.
    cx.clone().update_entity(&live, |live, cx| live.show_at(&base, PixelSize::new(1000, 700), true, cx));
    assert!(!cx.read_entity(&live, |live, _| live.is_sharp()));
    until_sharp(&desk, &live).await;
    cx.clone().update_entity(&live, |live, cx| live.again(cx));
    assert!(cx.read_entity(&live, |live, _| live.problem().is_none()));
}

async fn a_jump_and_back_to_where_the_hand_was(cx: AsyncApp) {
    let desk = desk(cx.clone());
    let live = cx.clone().new(|cx| LiveView::for_library(&desk.model, cx));
    let (hand, other, size) = (recipe(&desk, EMBER), recipe(&desk, BLUE), PixelSize::new(900, 600));
    for (next, jumps) in [(&hand, false), (&other, true), (&hand, false), (&other, true)] {
        cx.clone().update_entity(&live, |live, cx| live.show_at(next, size, jumps, cx));
        until_sharp(&desk, &live).await;
    }
}

async fn a_picture_on_screen_is_in_memory_once(cx: AsyncApp) {
    let desk = desk(cx.clone());
    let cache = desk.read(|model| model.cache().clone());
    cx.update(Images::let_go);
    let (_, before) = cx.update(|cx| Images::held(cx));
    let live = cx.clone().new(|cx| LiveView::for_library(&desk.model, cx));
    let (ember, blue, size) = (recipe(&desk, EMBER), recipe(&desk, BLUE), PixelSize::new(900, 600));
    for next in [&ember, &blue] {
        cx.clone().update_entity(&live, |live, cx| live.show_at(next, size, true, cx));
        until_sharp(&desk, &live).await;
        assert!(cache.known(next, size).is_none());
    }
    // The one before waits for you to come back, longer than it takes to tidy up.
    desk.wait(900).await;
    let bytes = 900 * 600 * 4;
    assert_eq!(cx.update(|cx| Images::held(cx)).1, before + 2 * bytes);
    // What the model does a while after the last page closes.
    cache.empty_memory();
    desk.wait(50).await;
    let held = cx.update(|cx| Images::held(cx)).1;
    assert!(held >= before + bytes && held <= before + 2 * bytes, "{held}");
    drop(live);
    // gpui lets go of it after an update.
    cx.update(|_| ());
    cx.update(Images::let_go);
    let held = cx.update(|cx| Images::held(cx)).1;
    assert!(held <= before, "{held} instead of {before}");
}
