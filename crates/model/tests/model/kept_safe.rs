//! Going back takes nothing along that somebody still wants: newer work, and the video of a picture that can come back.

use std::fs;

use freshcoat_kit::{Picture, Recipe, SunLight, WallpaperCollection};
use freshcoat_model::{Gone, WallpaperModel};
use gpui::AsyncApp;

use crate::{
    desk::*,
    tests,
    videos::{Bag, photo_of},
};

tests![
    the_video_of_a_deleted_picture_outlasts_an_undo,
    the_video_of_a_picture_that_was_changed_outlasts_an_undo,
    what_was_made_of_a_new_picture_goes_back_first,
    the_last_thing_done_goes_back_first,
    half_an_undo_leaves_the_videos,
    a_light_that_was_changed_again_is_left_alone,
    a_photo_on_its_way_in_isnt_deleted_for_good,
    a_picture_that_is_gone_for_good_is_nobodys_look,
    a_light_of_a_picture_that_is_gone_for_good_counts_no_more,
];

fn named(bag: &Bag, name: &str) -> Picture {
    bag.desk.read(|model| model.pictures().values().find(|own| own.name == name).cloned()).unwrap_or_else(|| panic!("no {name}"))
}

async fn moving(bag: &Bag, name: &str, words: &str) -> Picture {
    let picture = bag.keep(&bag.video(&format!("{name}.mov"), words)).await;
    // The page it came through is closed.
    bag.desk.go(|model, _| model.photo_in_hand = None);
    bag.desk.until(|model| model.video_seconds(&picture.recipe).is_some()).await;
    picture
}

fn for_good(desk: &Desk, id: &str) {
    assert!(desk.go(|model, cx| model.delete_for_good(&[id.to_owned()], cx)));
}

async fn the_video_of_a_deleted_picture_outlasts_an_undo(cx: AsyncApp) {
    let bag = Bag::new(cx);
    let rain = moving(&bag, "Rain", "drops").await;
    bag.desk.delete(&rain.id);
    bag.keep_all(&[bag.video("Again.mov", "drops")]).await;
    assert_eq!(photo_of(&named(&bag, "Again")), photo_of(&rain));
    bag.desk.undo();
    bag.desk.go(|model, cx| model.put_back_deleted(std::slice::from_ref(&rain.id), cx));
    assert!(bag.moves(&rain.recipe));
}

async fn the_video_of_a_picture_that_was_changed_outlasts_an_undo(cx: AsyncApp) {
    let bag = Bag::new(cx);
    let rain = moving(&bag, "Rain", "drops").await;
    let other = bag.desk.read(|model| model.picture(BLUE).unwrap().recipe.clone());
    bag.desk.go(|model, cx| model.save_picture(&Picture { recipe: other, ..rain.clone() }, cx));
    bag.keep_all(&[bag.video("Again.mov", "drops")]).await;
    bag.desk.undo();
    bag.desk.go(|model, cx| model.dismiss_notice(cx));
    assert!(bag.desk.go(|model, cx| model.undo(cx)));
    assert_eq!(bag.desk.read(|model| model.picture(&rain.id).unwrap().recipe.clone()), rain.recipe);
    assert!(bag.moves(&rain.recipe));
}

async fn what_was_made_of_a_new_picture_goes_back_first(cx: AsyncApp) {
    let desk = Desk::new(vec![laptop()], false, cx);
    let file = desk.photo("beach.png");
    desk.go(|model, cx| model.take_in(vec![file], Some(GLASS), cx)).await;
    let new = desk.read(|model| model.newest()[0].clone());
    assert!(desk.has_way_back());
    let drawn: Recipe = new.recipe.clone().with_seed(7.0);
    desk.go(|model, cx| model.save_picture(&Picture { recipe: drawn.clone(), name: "Mine".into(), ..new.clone() }, cx));
    desk.go(|_, _| {});
    assert!(!desk.has_way_back(), "the button would throw that away");
    assert!(desk.go(|model, cx| model.undo(cx)));
    assert_eq!(desk.read(|model| model.picture(&new.id).unwrap().name.clone()), new.name);
    assert!(desk.go(|model, cx| model.undo(cx)) && desk.read(|model| model.picture(&new.id).is_none()));
    for _ in 0..2 {
        assert!(desk.go(|model, cx| model.redo(cx)));
    }
    let back = desk.read(|model| model.picture(&new.id).cloned()).unwrap();
    assert!(back.name == "Mine" && back.recipe == drawn && desk.collection(GLASS).pictures.contains(&new.id));
}

async fn the_last_thing_done_goes_back_first(cx: AsyncApp) {
    let desk = Desk::new(vec![laptop()], false, cx);
    let before = desk.read(|model| model.picture(EMBER).unwrap().name.clone());
    desk.delete(BLUE);
    desk.go(|model, cx| model.rename_picture(EMBER, "Coals", cx));
    assert!(desk.has_way_back(), "one has nothing to do with the other");
    assert_eq!(desk.read(WallpaperModel::undo_title).as_deref(), Some("Rename Coals"));
    assert!(desk.go(|model, cx| model.undo(cx)));
    assert!(desk.read(|model| model.picture(EMBER).unwrap().name == before && model.picture(BLUE).is_none()));
    assert!(desk.go(|model, cx| model.undo(cx)) && desk.read(|model| model.picture(BLUE).is_some()));
}

async fn half_an_undo_leaves_the_videos(cx: AsyncApp) {
    let bag = Bag::new(cx);
    bag.keep_all(&[bag.video("Rain.mov", "drops"), bag.video("Snow.mov", "flakes")]).await;
    let both = ["Rain", "Snow"].map(|name| named(&bag, name));
    for one in &both {
        bag.desk.until(|model| model.video_seconds(&one.recipe).is_some()).await;
    }
    let blocked = bag.desk.folder.picture_file(&both[0].id);
    let text = fs::read(&blocked).unwrap();
    fs::remove_file(&blocked).unwrap();
    fs::create_dir_all(&blocked).unwrap();
    bag.desk.undo();
    assert!(bag.desk.notice().unwrap().starts_with("Only a part of it is undone. "), "{:?}", bag.desk.notice());
    fs::remove_dir(&blocked).unwrap();
    fs::write(&blocked, text).unwrap();
    assert!(bag.desk.go(|model, cx| model.undo(cx)));
    assert!(bag.desk.read(|model| both.iter().all(|one| model.picture(&one.id).is_none())));
    assert!(bag.desk.go(|model, cx| model.redo(cx)));
    assert!(both.iter().all(|one| bag.moves(&one.recipe)));
}

async fn a_light_that_was_changed_again_is_left_alone(cx: AsyncApp) {
    let desk = Desk::new(vec![laptop()], false, cx);
    let mut own = desk.collection(HALO);
    own.sun.swaps.insert(SunLight::Noon, BLUE.into());
    desk.save(&own);
    desk.go(|model, cx| model.put_back(SunLight::Noon, HALO, cx));
    assert!(desk.has_way_back() && !desk.collection(HALO).sun.swaps.contains_key(&SunLight::Noon));
    desk.go(|model, cx| model.swap(SunLight::Noon, EMBER, HALO, cx));
    desk.undo();
    assert_eq!(desk.collection(HALO).sun.swaps.get(&SunLight::Noon).map(String::as_str), Some(EMBER));
}

async fn a_photo_on_its_way_in_isnt_deleted_for_good(cx: AsyncApp) {
    let bag = Bag::new(cx);
    let rain = moving(&bag, "Rain", "slow drops").await;
    bag.desk.delete(&rain.id);
    let files =
        ["drops", "ice", "flakes", "hail", "sleet", "fog"].map(|words| bag.video(&format!("New {words}.mov"), &format!("slow {words}")));
    let coming = bag.desk.go(|model, cx| model.take_in(files.to_vec(), Some(GLASS), cx));
    // The first one has its photo by now, and nobody has heard of it.
    bag.desk.wait(120).await;
    for_good(&bag.desk, &rain.id);
    coming.await;
    let again = named(&bag, "New drops");
    assert_eq!(photo_of(&again), photo_of(&rain));
    assert!(bag.desk.read(|model| !model.is_missing(&again.recipe)));
    bag.desk.until(|model| model.video_seconds(&again.recipe).is_some()).await;
}

async fn a_picture_that_is_gone_for_good_is_nobodys_look(cx: AsyncApp) {
    let desk = Desk::new(vec![laptop()], false, cx);
    let own = desk.go(|model, cx| model.new_collection("Mine", vec![BLUE.into(), EMBER.into()], freshcoat_kit::Mode::Interval, cx));
    let look = |desk: &Desk| {
        desk.read(|model| {
            let gone = model.recently_deleted().into_iter().find(|gone| gone.id() == own.id).expect("the collection");
            assert!(matches!(gone, Gone::Collection(_)));
            model.look_of(&gone).cloned()
        })
    };
    let [blue, ember] = [BLUE, EMBER].map(|id| desk.read(|model| model.picture(id).unwrap().recipe.clone()));
    desk.go(|model, cx| model.delete_collection(&own.id, cx));
    desk.delete(BLUE);
    assert_eq!(look(&desk), Some(blue));
    for_good(&desk, BLUE);
    assert_eq!(look(&desk), Some(ember));
    assert!(desk.read(|model| !model.is_gone_for_good(EMBER) && model.is_gone_for_good(BLUE)));
}

async fn a_light_of_a_picture_that_is_gone_for_good_counts_no_more(cx: AsyncApp) {
    let desk = Desk::new(vec![laptop()], false, cx);
    let own = desk.collection(HALO);
    let main = own.sun_picture().unwrap().clone();
    let lights = [(SunLight::Dawn, EMBER), (SunLight::Noon, BLUE)].map(|(light, id)| (light, id.to_owned()));
    let own = WallpaperCollection { sun: freshcoat_kit::SunSetup { picture: Some(main), swaps: lights.into(), ..own.sun }, ..own };
    let swaps = || desk.collection(HALO).sun.swaps;
    desk.save(&own);
    desk.delete(EMBER);
    desk.go(|model, cx| model.put_back(SunLight::Noon, HALO, cx));
    assert_eq!(swaps().len(), 1, "it can still come back");
    desk.go(|model, cx| model.undo(cx));
    for_good(&desk, EMBER);
    desk.go(|model, cx| model.put_back(SunLight::Noon, HALO, cx));
    assert!(swaps().is_empty(), "all six are made of one picture again");
}
