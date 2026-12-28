//! More pictures than fit, and several of them at once.

use freshcoat_kit::{Mode, PictureID};
use gpui::{Modifiers, TestAppContext, point, px};

use crate::hand::{Held, tests::Visit};

impl Visit<'_> {
    fn chosen(&mut self) -> Vec<PictureID> {
        self.page.read_with(self.cx, |page, _| page.chosen.ids().to_vec())
    }

    fn is_unfolded(&mut self) -> bool {
        self.page.read_with(self.cx, |page, _| page.tiles.sheet.is_shown())
    }

    fn unfold(&mut self) {
        self.page.update(self.cx, |page, cx| page.unfold(true, cx));
        self.rest();
    }

    /// Chooses the ones at these places.
    fn choose_at(&mut self, slots: &[usize]) -> Vec<PictureID> {
        for slot in slots {
            let at = self.row(*slot);
            self.click(at, 1, Modifiers::command());
        }
        self.chosen()
    }
}

#[gpui::test]
fn keys_with_a_click_choose_several_and_escape_lets_go(cx: &mut TestAppContext) {
    let mut visit = Visit::filled(8, Mode::Interval, cx);
    let all = visit.stored().pictures;
    assert_eq!(visit.choose_at(&[4, 1]), [all[1].clone(), all[4].clone()]);
    let at = visit.row(3);
    visit.click(at, 1, Modifiers::shift());
    assert_eq!(visit.chosen(), all[1..=4]);
    let at = visit.row(2);
    visit.click(at, 1, Modifiers::default());
    assert_eq!(visit.chosen().len(), 3, "a plain click goes on choosing");
    visit.key("escape");
    assert!(visit.chosen().is_empty());
}

#[gpui::test]
fn the_chosen_ones_are_taken_out_together_and_come_back_together(cx: &mut TestAppContext) {
    let mut visit = Visit::filled(8, Mode::Interval, cx);
    let before = visit.stored().pictures;
    let gone = visit.choose_at(&[0, 2, 5]);
    visit.key("backspace");
    assert_eq!(visit.stored().pictures.len(), 5);
    assert!(gone.iter().all(|id| !visit.stored().pictures.contains(id)));
    assert_eq!(visit.notice(), "Took 3 pictures out of Evening walk");
    assert!(visit.chosen().is_empty());
    visit.model.update(visit.cx, |model, cx| model.undo(cx));
    assert_eq!(visit.stored().pictures, before);
}

#[gpui::test]
fn the_chosen_ones_are_moved_and_dragged_out_together(cx: &mut TestAppContext) {
    let mut visit = Visit::filled(8, Mode::Interval, cx);
    let all = visit.stored().pictures;
    let two = visit.choose_at(&[1, 3]);
    let end = visit.row(7);
    assert_eq!(visit.drag(Held::Tile(two[1].clone()), end), "slot");
    let after = visit.stored().pictures;
    assert_eq!((after.len(), &after[6..]), (8, &two[..]));
    assert_eq!(visit.chosen(), two, "they stay chosen");
    assert_eq!(visit.drag(Held::Tile(two[0].clone()), point(px(700.0), px(300.0))), "away");
    assert_eq!(visit.stored().pictures, all.into_iter().filter(|id| !two.contains(id)).collect::<Vec<_>>());
}

#[gpui::test]
fn the_row_unfolds_when_more_are_in_it_than_fit(cx: &mut TestAppContext) {
    let mut visit = Visit::filled(47, Mode::Interval, cx);
    let ceiling = |visit: &mut Visit| visit.page.read_with(visit.cx, |page, _| page.scene().unwrap().frame.top());
    let before = ceiling(&mut visit);
    visit.unfold();
    let top = ceiling(&mut visit);
    assert!(top < before - 60.0 && top >= 450.0 - 0.5, "{before} {top}");
    let all = visit.stored().pictures;
    let at = visit.row(20);
    visit.click(at, 1, Modifiers::default());
    assert_eq!(visit.shown().picture, all[20], "a click finds the tile where it lies now");
    visit.key("down");
    let columns = visit.page.read_with(visit.cx, |page, _| page.scene().unwrap().sheet.columns);
    assert_eq!(visit.shown().picture, all[20 + columns]);
    visit.key("escape");
    assert!(visit.is_unfolded(), "first it lets go of the picture");
    visit.key("escape");
    assert!(!visit.is_unfolded());
}

#[gpui::test]
fn one_that_scrolled_away_is_found_again(cx: &mut TestAppContext) {
    let mut visit = Visit::filled(47, Mode::Interval, cx);
    let first = visit.stored().pictures[0].clone();
    let beyond = |visit: &mut Visit| visit.page.read_with(visit.cx, |page, _| page.lies_beyond(&first, &page.scene().unwrap()));
    assert_eq!(beyond(&mut visit), None);
    visit.page.update(visit.cx, |page, _| page.tiles.scroll.snap(900.0));
    visit.draw();
    assert_eq!(beyond(&mut visit), Some(false));
    visit.page.update(visit.cx, |page, _| page.tiles.reveal(&first));
    visit.draw();
    assert_eq!(beyond(&mut visit), None);
}

#[gpui::test]
fn it_folds_when_all_of_them_fit_again(cx: &mut TestAppContext) {
    let mut visit = Visit::filled(16, Mode::Interval, cx);
    visit.unfold();
    assert!(visit.is_unfolded());
    visit.choose_at(&[0, 1, 2, 3, 4, 5]);
    visit.key("backspace");
    assert!(!visit.is_unfolded());
}
