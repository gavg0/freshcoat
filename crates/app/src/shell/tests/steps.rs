//! ⌘Z, from the keys and from the menu.

use bezel::ui::input as field;
use freshcoat_model::WallpaperModel;

use super::*;

impl Desk<'_> {
    fn model(&mut self) -> Entity<WallpaperModel> {
        self.cx.update(|cx| cx.global::<Shell>().model.clone())
    }

    /// Deletes a picture that no collection has, and returns its id and name.
    fn delete_one(&mut self) -> (String, String) {
        let (model, mut one) = (self.model(), None);
        model.update(self.cx, |model, cx| {
            let own = model.pictures().values().min_by_key(|picture| picture.id.clone()).expect("a picture").clone();
            model.delete_picture(&own, cx);
            one = Some((own.id, own.name));
        });
        self.settle();
        one.unwrap()
    }

    fn has(&mut self, id: &str) -> bool {
        self.model().read_with(self.cx, |model, _| model.picture(id).is_some())
    }

    /// The seven seconds are over.
    fn wait_for_the_notice(&mut self) {
        self.model().update(self.cx, |model, cx| model.dismiss_notice(cx));
        self.settle();
    }

    fn offered(&mut self) -> (Option<String>, Option<String>) {
        let offers = self.there().read_with(self.cx, |root, _| root.menu_offers()).unwrap();
        (offers.undo.map(Into::into), offers.redo.map(Into::into))
    }
}

#[gpui::test]
fn a_deleted_picture_comes_back_from_every_page(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&[], cx);
    for route in [Route::Home, Route::LIBRARY, long_day(), Route::Settings, Route::Shuffle] {
        desk.navigator().update(desk.cx, |navigator, cx| navigator.open(route.clone(), cx));
        desk.settle();
        let (id, _) = desk.delete_one();
        desk.wait_for_the_notice();
        assert!(!desk.has(&id));
        desk.press("cmd-z");
        assert!(desk.has(&id), "{route:?}");
        desk.press("shift-cmd-z");
        assert!(!desk.has(&id), "again on {route:?}");
        desk.press("cmd-z");
        assert!(desk.has(&id));
        desk.wait_for_the_notice();
    }
}

#[gpui::test]
fn the_studio_only_takes_back_what_is_on_screen_or_its_own(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&[Route::Studio], cx);
    let (id, _) = desk.delete_one();
    desk.press("cmd-z");
    assert!(desk.has(&id), "its Undo is there");
    let (id, _) = desk.delete_one();
    desk.wait_for_the_notice();
    desk.press("cmd-z cmd-z");
    assert!(!desk.has(&id), "nobody sees what that would bring back");
    assert_eq!(desk.offered(), (None, None));
}

#[gpui::test]
fn the_menu_says_what_goes_back(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&[Route::LIBRARY], cx);
    assert_eq!(desk.offered(), (None, None));
    let (id, name) = desk.delete_one();
    let deletes = Some(format!("Delete {name}"));
    assert_eq!(desk.offered(), (deletes.clone(), None));
    desk.act(field::Undo);
    desk.settle();
    assert!(desk.has(&id));
    assert_eq!(desk.offered(), (None, deletes.clone()));
    desk.act(field::Redo);
    desk.settle();
    assert!(!desk.has(&id));
    assert_eq!(desk.offered(), (deletes, None));
}

#[gpui::test]
fn a_sheet_that_asks_keeps_the_library_as_it_is(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&[Route::LIBRARY], cx);
    let (id, _) = desk.delete_one();
    desk.there().update(desk.cx, |root, _, cx| root.bring_in(vec!["/nowhere/a.freshcoat".into()], cx)).unwrap();
    desk.settle();
    assert!(desk.there().read_with(desk.cx, |root, cx| root.asking(cx).is_some()).unwrap());
    desk.press("cmd-z");
    assert!(!desk.has(&id));
}
