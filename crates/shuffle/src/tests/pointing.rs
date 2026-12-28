//! Pointer and keys on the wall of a page in a window.

use freshcoat_kit::{PhotoBase, Samples};
use freshcoat_model::{
    PhotoInHand,
    fixtures::{self, Fixture},
};
use freshcoat_render::PhotoFile;
use gpui::{AppContext, Modifiers, TestAppContext, VisualTestContext, size};

use super::*;

const RESTED: Duration = Duration::from_millis(40);

struct Visit<'a> {
    page: Entity<PhotoPage>,
    cx: &'a mut VisualTestContext,
}

impl<'a> Visit<'a> {
    fn new(cx: &'a mut TestAppContext) -> Self {
        cx.executor().allow_parking();
        cx.update(freshcoat_ui::init);
        freshcoat_render::set_up();
        let (page, cx) = cx.add_window_view(|window, cx| {
            let model = Fixture { has_mac_wallpapers: false, ..Default::default() }.model(cx);
            model.update(cx, |model, _| {
                let file = model.folder.root.join("Walk.heic");
                fixtures::photo_file(model, &Samples::pictures()[0].id, &file).expect("a photo");
                let source = PhotoBaseSource::clone(&PhotoFile::import(&file, &model.folder).expect("taken in"));
                model.photo_in_hand = Some(PhotoInHand::new(PhotoBase::new(source), "Walk"));
            });
            let navigator = cx.new(Navigator::new);
            navigator.update(cx, |navigator, cx| navigator.open(Route::Photo, cx));
            PhotoPage::new(model, navigator, window, cx)
        });
        cx.simulate_resize(size(px(1440.0), px(900.0)));
        cx.run_until_parked();
        Self { page, cx }
    }

    fn point(&mut self, at: Point<Pixels>) {
        self.cx.simulate_mouse_move(at, None, Modifiers::default());
    }

    fn point_at(&mut self, tile: usize) {
        let at = self.page.read_with(self.cx, |page, _| page.grid.expect("drawn").cell(tile).center());
        self.point(at);
    }

    /// Onto the dock, which lies over it.
    fn leave(&mut self) {
        let dock = self.page.read_with(self.cx, |page, _| page.places.chip(crate::Picker::Colours).get().expect("a chip").center());
        self.point(dock);
    }

    fn rest(&mut self) {
        self.cx.executor().advance_clock(RESTED);
        self.cx.run_until_parked();
    }

    fn selected(&mut self) -> Option<usize> {
        self.page.read_with(self.cx, |page, cx| page.around.wall.read(cx).selected)
    }
}

#[gpui::test]
fn a_key_takes_the_wall_from_a_pointer_on_its_way(cx: &mut TestAppContext) {
    let mut visit = Visit::new(cx);
    visit.point_at(5);
    visit.rest();
    assert_eq!(visit.selected(), Some(5));
    visit.point_at(6);
    visit.cx.simulate_keystrokes("space");
    visit.rest();
    assert_eq!(visit.selected(), None, "a new wall stays whole until the pointer moves");
    visit.point_at(5);
    visit.cx.simulate_keystrokes("down");
    visit.rest();
    assert_eq!(visit.selected(), Some(0));
}

#[gpui::test]
fn leaving_the_wall_is_seen_at_once_and_what_the_keys_chose_stays(cx: &mut TestAppContext) {
    let mut visit = Visit::new(cx);
    visit.point_at(5);
    visit.rest();
    visit.leave();
    assert_eq!(visit.selected(), None);
    // On its way to a tile, and gone again.
    visit.point_at(5);
    visit.leave();
    visit.rest();
    assert_eq!(visit.selected(), None);

    visit.point_at(5);
    visit.cx.simulate_keystrokes("down down");
    assert_eq!(visit.selected(), Some(4));
    visit.leave();
    visit.rest();
    assert_eq!(visit.selected(), Some(4));
}
