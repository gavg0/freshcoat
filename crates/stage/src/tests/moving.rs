//! What starts the picture in the window and what stops it, with keys and mouse on a page in a window.

use freshcoat_kit::{Dice, PhotoBase, Recipe, ShuffleOptions, Shuffler, SunLight, WallpaperCollection};
use freshcoat_model::Route;
use gpui::{TestAppContext, WindowVisibility, point, px};

use crate::hand::{
    Held,
    tests::{GLASS, HALO, Visit},
};

impl Visit<'_> {
    fn moves(&mut self) -> bool {
        self.draw();
        self.page.read_with(self.cx, |page, cx| page.is_moving(cx))
    }

    /// Pins the first picture that moves, or that doesn't.
    fn look_at(&mut self, moves: bool) {
        let stored = self.stored();
        self.page.update(self.cx, |page, cx| {
            let model = page.model.read(cx);
            let is_it = |id: &&String| model.picture(id).is_some_and(|picture| model.movement(&picture.recipe).moves() == moves);
            page.pinned = stored.pictures.iter().find(is_it).cloned();
            assert!(page.pinned.is_some(), "no such picture in the collection");
            cx.notify();
        });
        self.draw();
    }
}

#[gpui::test]
fn space_starts_it_and_stops_it(cx: &mut TestAppContext) {
    let mut visit = Visit::new(GLASS, cx);
    visit.look_at(true);
    assert!(!visit.moves(), "never by itself");
    visit.key("space");
    assert!(visit.moves());
    visit.key("space");
    assert!(!visit.moves());
}

#[gpui::test]
fn another_picture_stands_still(cx: &mut TestAppContext) {
    let mut visit = Visit::new(GLASS, cx);
    visit.look_at(true);
    visit.key("space");
    visit.key("right");
    assert!(!visit.moves());
}

#[gpui::test]
fn a_drag_and_files_stop_it(cx: &mut TestAppContext) {
    let mut visit = Visit::new(GLASS, cx);
    visit.look_at(true);
    let first = visit.stored().pictures[0].clone();
    visit.key("space");
    visit.drag(Held::Tile(first), point(px(700.0), px(300.0)));
    assert!(!visit.moves());

    let mut visit = Visit::new(HALO, visit.cx);
    visit.key("space");
    assert!(visit.moves());
    visit.page.update(visit.cx, |page, cx| page.files_move(point(px(700.0), px(300.0)), cx));
    assert!(!visit.page.read_with(visit.cx, |page, cx| page.is_moving(cx)));
}

#[gpui::test]
fn the_day_plays_the_light_that_is_shown(cx: &mut TestAppContext) {
    let mut visit = Visit::new(HALO, cx);
    visit.page.update(visit.cx, |page, cx| page.click_light(SunLight::Dawn, cx));
    visit.key("space");
    assert!(visit.moves());
    let shown = visit.page.read_with(visit.cx, |page, cx| page.live.read(cx).recipe().and_then(|recipe| recipe.light));
    assert_eq!(shown, Some(SunLight::Dawn));
    visit.page.update(visit.cx, |page, cx| page.click_light(SunLight::Night, cx));
    assert!(!visit.moves());
}

#[gpui::test]
fn it_ends_when_you_leave_the_page(cx: &mut TestAppContext) {
    let mut visit = Visit::new(HALO, cx);
    visit.key("space");
    assert!(visit.moves());
    visit.navigator.update(visit.cx, |navigator, cx| navigator.open(Route::Studio, cx));
    visit.cx.run_until_parked();
    assert!(!visit.page.read_with(visit.cx, |page, cx| page.is_moving(cx)));
}

#[gpui::test]
fn a_photo_has_nothing_to_play(cx: &mut TestAppContext) {
    let visit = Visit::new(GLASS, cx);
    let photo = Recipe::plain(PhotoBase::mac("Big Sur"));
    let drawn = Shuffler::recipe(&ShuffleOptions::default(), &mut Dice::new(1));
    visit.page.update(visit.cx, |page, cx| {
        assert!(!page.is_moving(cx));
        page.live.update(cx, |live, cx| live.show(&photo, true, cx));
        assert!(!page.can_move(cx) && !page.see_it_move(cx) && !page.is_moving(cx));
        page.live.update(cx, |live, cx| live.show(&drawn, true, cx));
    });
}

#[gpui::test]
fn it_ends_with_the_window_and_only_waits_while_that_is_covered(cx: &mut TestAppContext) {
    let mut visit = Visit::new(HALO, cx);
    visit.key("space");
    for seen in [WindowVisibility::Hidden, WindowVisibility::Visible] {
        visit.cx.simulate_visibility_change(seen);
        assert!(visit.moves());
    }
    // As the app does it when its window closes.
    visit.model.update(visit.cx, |model, cx| {
        model.page_closed(cx);
        cx.notify();
    });
    visit.cx.simulate_visibility_change(WindowVisibility::Hidden);
    visit.model.update(visit.cx, |model, cx| {
        model.page_opened(cx);
        model.refresh(cx);
    });
    visit.cx.simulate_visibility_change(WindowVisibility::Visible);
    assert!(!visit.moves(), "never by itself");
    visit.key("space");
    assert!(visit.moves());
}

#[gpui::test]
fn a_picture_that_was_taken_out_and_comes_back_stands_still(cx: &mut TestAppContext) {
    let mut visit = Visit::new(GLASS, cx);
    visit.look_at(true);
    let id = visit.page.read_with(visit.cx, |page, _| page.pinned.clone()).expect("pinned");
    let collection = visit.stored();
    let put = |visit: &mut Visit, pictures: Vec<String>| {
        let stored = WallpaperCollection { pictures, ..collection.clone() };
        visit.model.update(visit.cx, |model, cx| model.save_collection(&stored, cx));
        visit.draw();
    };
    put(&mut visit, vec![id.clone()]);
    visit.key("space");
    assert!(visit.moves());
    put(&mut visit, Vec::new());
    assert!(!visit.moves());
    put(&mut visit, vec![id]);
    assert!(!visit.moves(), "never by itself");
}
