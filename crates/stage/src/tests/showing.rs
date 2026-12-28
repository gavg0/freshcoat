//! Putting one picture or light up: with two clicks, with Return, and for longer than its rhythm would have it.

use freshcoat_kit::{Mode, PictureSlot, SunLight};
use gpui::{Modifiers, TestAppContext, point, px};

use crate::{
    hand::tests::{GLASS, HALO, Visit},
    pointing::Look,
    stay::Stays,
};

const NONE: Modifiers = Modifiers { control: false, alt: false, shift: false, platform: false, function: false };

impl Visit<'_> {
    pub(crate) fn light(&mut self, light: SunLight) -> gpui::Point<gpui::Pixels> {
        self.page.read_with(self.cx, |page, _| {
            let frame = page.scene().unwrap().frame;
            let parts = crate::day::pieces(&page.track.shown);
            let part = parts.iter().find(|part| part.light == light).expect("a light");
            point(px(crate::sun::x_of((part.from + part.to) / 2.0, &frame)), px(frame.floor() - 50.0))
        })
    }

    fn stays(&mut self) -> Option<Stays> {
        self.page.read_with(self.cx, |page, _| page.scene().unwrap().stays.clone())
    }

    /// The button on a tile or a light is there, or on its way.
    fn offers(&mut self) -> bool {
        self.draw();
        let is_light = |page: &crate::StagePage| page.light.is_some_and(|light| page.now_buttons.lights.at(&light).is_some());
        self.page.read_with(self.cx, |page, cx| page.kept_tile(&page.scene().unwrap(), cx).is_some() || is_light(page))
    }
}

#[gpui::test]
fn two_clicks_put_a_picture_up_and_the_window_shows_nothing_else(cx: &mut TestAppContext) {
    let mut visit = Visit::new(GLASS, cx);
    visit.put_on();
    let (id, at) = (visit.stored().pictures[3].clone(), visit.row(3));
    let slot = PictureSlot::new(id);
    assert_ne!(visit.up(), Some(slot.clone()));
    visit.click(at, 1, NONE);
    assert_eq!(visit.shown(), slot);
    assert!(visit.offers());
    visit.wait(120);
    assert_eq!(visit.shown(), slot);
    visit.click(at, 2, NONE);
    assert_eq!((visit.shown(), visit.up()), (slot.clone(), Some(slot.clone())));
    assert!(!visit.offers(), "it is up");
    assert_eq!(visit.stored().mode, Mode::Interval, "the rhythm goes on from there");
    visit.wait(1000);
    assert_eq!(visit.shown(), slot);
}

#[gpui::test]
fn the_first_click_lets_go_only_when_no_second_one_comes(cx: &mut TestAppContext) {
    let mut visit = Visit::new(GLASS, cx);
    visit.put_on();
    let at = visit.row(2);
    let pinned = |visit: &mut Visit| visit.page.read_with(visit.cx, |page, _| page.pinned.is_some());
    visit.click(at, 1, NONE);
    visit.wait(1000);
    visit.click(at, 1, NONE);
    assert!(pinned(&mut visit), "a second click may still come");
    visit.wait(400);
    assert!(!pinned(&mut visit));

    visit.click(at, 1, NONE);
    visit.wait(1000);
    visit.click(at, 1, NONE);
    visit.click(at, 2, NONE);
    let third = PictureSlot::new(visit.stored().pictures[2].clone());
    assert_eq!(visit.up(), Some(third));
}

#[gpui::test]
fn two_clicks_put_a_light_up(cx: &mut TestAppContext) {
    let mut visit = Visit::new(HALO, cx);
    visit.put_on();
    let at = visit.light(SunLight::Noon);
    visit.click(at, 1, NONE);
    assert!(visit.offers());
    assert_eq!(visit.shown().light, Some(SunLight::Noon));
    visit.click(at, 2, NONE);
    assert_eq!(visit.up().and_then(|slot| slot.light), Some(SunLight::Noon));
    assert_eq!(visit.shown().light, Some(SunLight::Noon));
    assert!(!visit.offers());
}

#[gpui::test]
fn return_puts_up_what_you_walked_to_also_when_nothing_is_on(cx: &mut TestAppContext) {
    let mut visit = Visit::filled(5, Mode::Interval, cx);
    assert_eq!(visit.up(), None);
    visit.key("right");
    visit.key("right");
    assert!(visit.offers());
    visit.key("enter");
    let third = PictureSlot::new(visit.stored().pictures[2].clone());
    assert_eq!(visit.up(), Some(third));
    assert!(visit.notice().contains("Evening walk is on"), "{}", visit.notice());

    let mut visit = Visit::new(HALO, visit.cx);
    visit.put_on();
    visit.page.update(visit.cx, |page, cx| page.click_light(SunLight::Dawn, cx));
    visit.key("enter");
    assert_eq!(visit.up().and_then(|slot| slot.light), Some(SunLight::Dawn));
}

#[gpui::test]
fn a_picture_stays_until_you_go_on(cx: &mut TestAppContext) {
    let mut visit = Visit::new(GLASS, cx);
    visit.put_on();
    let look = Look::Picture(visit.stored().pictures[1].clone());
    visit.page.update(visit.cx, |page, cx| page.stay_with(&look, cx));
    visit.draw();
    assert!(visit.stays().is_some_and(|stays| stays.is(&look)));
    assert_eq!(visit.stored().mode, Mode::Interval);
    assert!(visit.line().ends_with("on your desktop until you go on"), "{}", visit.line());
    let labels = visit.page.read_with(visit.cx, |page, cx| page.labels(&page.scene().unwrap(), cx));
    assert_eq!(labels.values().filter(|(text, is_bright)| text == "stays" && *is_bright).count(), 1);
    visit.page.update(visit.cx, |page, cx| page.go_on(cx));
    visit.draw();
    assert_eq!(visit.stays(), None);
    assert!(visit.line().contains("until"), "{}", visit.line());
}

#[gpui::test]
fn a_light_stays_and_the_page_knows_which(cx: &mut TestAppContext) {
    let mut visit = Visit::new(HALO, cx);
    visit.put_on();
    let look = Look::Light(SunLight::Dawn);
    visit.page.update(visit.cx, |page, cx| page.stay_with(&look, cx));
    visit.draw();
    assert!(visit.stays().is_some_and(|stays| stays.is(&look)));
    assert_eq!(visit.line(), "Dawn, on your desktop until you go on");
    visit.page.update(visit.cx, |page, cx| page.go_on(cx));
    visit.draw();
    assert_eq!(visit.stays(), None);
    assert!(visit.line().starts_with("Sunset"), "{}", visit.line());
}
