//! A sun collection with several pictures: which light has which, and those that have none.

use freshcoat_kit::{Mode, SunLight};
use freshcoat_model::{RingItem, has_own_pictures};
use gpui::{Modifiers, TestAppContext, point, px};

use crate::hand::{
    Held,
    tests::{HALO, Visit},
};

impl Visit<'_> {
    fn spares(&mut self) -> usize {
        self.draw();
        self.page.read_with(self.cx, |page, _| page.scene().unwrap().spares.len())
    }

    fn choose(&mut self, one: bool) {
        self.page.update(self.cx, |page, cx| page.choose_lights(one, cx));
        self.draw();
    }

    fn of(&mut self, light: SunLight) -> String {
        self.stored().sun_slot(light).expect("a picture").picture
    }
}

#[gpui::test]
fn one_picture_or_one_for_every_light(cx: &mut TestAppContext) {
    let mut visit = Visit::filled(10, Mode::Sun, cx);
    visit.choose(false);
    assert!(has_own_pictures(&visit.stored().sun));
    assert_eq!(visit.spares(), 4);
    let before = visit.stored().sun;
    visit.choose(false);
    assert_eq!(visit.stored().sun, before, "a click on what it is already keeps your lights");

    let shown = visit.shown().picture;
    visit.choose(true);
    assert!(visit.stored().sun.swaps.is_empty());
    assert_eq!(visit.of(SunLight::Noon), shown, "the one the window showed");
    assert_eq!(visit.spares(), 9);
}

#[gpui::test]
fn a_click_changes_the_chosen_light_only(cx: &mut TestAppContext) {
    let mut visit = Visit::filled(10, Mode::Sun, cx);
    visit.choose(true);
    let (main, spare) = (visit.of(SunLight::Dawn), visit.page.read_with(visit.cx, |page, _| page.scene().unwrap().spares[2].clone()));
    let item = RingItem::Picture(spare.clone());
    visit.page.update(visit.cx, |page, cx| page.click_spare(&item, cx));
    assert_eq!(visit.of(SunLight::Noon), main, "no light was chosen");
    assert!(visit.notice().contains("click a light first"), "{}", visit.notice());

    visit.page.update(visit.cx, |page, cx| {
        page.click_light(SunLight::Noon, cx);
        page.click_spare(&item, cx);
    });
    assert_eq!((visit.of(SunLight::Noon), visit.of(SunLight::Dawn)), (spare, main));
    assert!(visit.notice().starts_with("Noon shows"), "{}", visit.notice());
    assert_eq!(visit.spares(), 8);
}

#[gpui::test]
fn a_spare_one_is_dragged_onto_a_light_and_not_onto_its_own_place(cx: &mut TestAppContext) {
    let mut visit = Visit::filled(10, Mode::Sun, cx);
    visit.choose(true);
    visit.page.update(visit.cx, |page, _| page.spare.open.show(true));
    visit.rest();
    let (id, light) = (visit.page.read_with(visit.cx, |page, _| page.scene().unwrap().spares[0].clone()), visit.light(SunLight::Noon));
    let held = || Held::Library { item: RingItem::Picture(id.clone()), face: crate::hand::Face::Empty, is_here: true };
    let before = visit.stored();
    assert_eq!(visit.drag(held(), point(px(720.0), px(860.0))), "back");
    assert_eq!(visit.stored(), before);
    assert_eq!(visit.drag(held(), light), "away");
    assert_eq!(visit.of(SunLight::Noon), id);
}

#[gpui::test]
fn the_window_shows_the_light_under_the_mouse(cx: &mut TestAppContext) {
    let mut visit = Visit::new(HALO, cx);
    visit.rest();
    let now = visit.shown().light;
    let (dawn, noon) = (visit.light(SunLight::Dawn), visit.light(SunLight::Noon));
    visit.point(dawn);
    assert_eq!(visit.shown().light, now, "not at once");
    visit.wait(200);
    assert_eq!(visit.shown().light, Some(SunLight::Dawn));
    visit.point(noon);
    visit.wait(80);
    assert_eq!(visit.shown().light, Some(SunLight::Noon), "quicker from one to the next");
    visit.point(point(px(720.0), px(300.0)));
    visit.wait(80);
    assert_eq!(visit.shown().light, now);
}

#[gpui::test]
fn a_click_keeps_a_light_and_another_one_is_only_passed(cx: &mut TestAppContext) {
    let mut visit = Visit::new(HALO, cx);
    visit.rest();
    let (dawn, noon) = (visit.light(SunLight::Dawn), visit.light(SunLight::Noon));
    visit.click(dawn, 1, Modifiers::default());
    visit.point(noon);
    visit.wait(200);
    assert_eq!(visit.shown().light, Some(SunLight::Noon));
    visit.point(point(px(720.0), px(300.0)));
    visit.wait(80);
    assert_eq!(visit.shown().light, Some(SunLight::Dawn));
}
