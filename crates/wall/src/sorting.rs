//! A collection is dragged to another place among the others: a gap goes with it, and they move aside.

use std::{rc::Rc, time::Duration};

use freshcoat_kit::{CollectionID, Rect, Showing};
use gpui::{App, Context, Task, Window};

use crate::{
    hung::Hung,
    shelf::{Piece, is_own},
    wall::{Face, Wall},
};

/// A hand on its way to somewhere else doesn't push them around.
const REST: Duration = Duration::from_millis(110);
/// Between two of them it is still about the one that is nearer.
const NEAR: f64 = 30.0;
/// Further away it isn't about any of them.
const FAR: f64 = 180.0;

/// What would happen if it was let go here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Aim {
    /// It goes into the gap there is.
    Gap,
    /// The gap would go there first.
    Place(usize),
    /// Its pictures go into the collection at this place.
    Into(usize),
    /// It goes back to where it came from.
    Back,
}

/// The places of the collections it can go between, and where the gap is.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Slots {
    pub places: Vec<Rect>,
    pub from: usize,
    pub to: usize,
}

impl Slots {
    /// Over the middle of another one its pictures would go into that. Everywhere else on it, it takes its place.
    pub fn aim(&self, at: (f64, f64)) -> Aim {
        let away = |place: &Rect| {
            let x = (place.min_x() - at.0).max(at.0 - place.max_x()).max(0.0);
            x.hypot((place.min_y() - at.1).max(at.1 - place.max_y()).max(0.0))
        };
        let Some((index, place)) = self.places.iter().enumerate().min_by(|(_, a), (_, b)| away(a).total_cmp(&away(b))) else {
            return Aim::Back;
        };
        let is_middle = (at.0 - place.mid_x()).abs() < place.width * 0.17 && (at.1 - place.mid_y()).abs() < place.height * 0.28;
        match away(place) {
            far if far > FAR => Aim::Back,
            far if far > NEAR || index == self.to => Aim::Gap,
            _ if is_middle => Aim::Into(index),
            _ => Aim::Place(index),
        }
    }

    /// Which of them, in the order without the drag, stands at a place now.
    pub fn at(&self, place: usize) -> usize {
        match place {
            place if place == self.to => self.from,
            place => {
                let among_others = place - usize::from(place > self.to);
                among_others + usize::from(among_others >= self.from)
            }
        }
    }
}

pub(crate) struct Sorting {
    pub id: CollectionID,
    to: Option<usize>,
    aim: Aim,
    /// It has rested there, so it counts.
    is_sure: bool,
    rest: Option<Task<()>>,
    /// How it hangs with the gap, for this order and this gap.
    hung: Option<(Rc<Hung>, usize, Rc<Hung>)>,
}

impl Wall {
    pub(crate) fn begin_sorting(&mut self, id: &str, cx: &mut Context<Self>) {
        let model = self.model.read(cx);
        let ids = model.collection(id).map(|own| model.usable(own).pictures).unwrap_or_default();
        self.hand = crate::hand::Hand { ids, ..Default::default() };
        self.sorting = Some(Sorting { id: id.to_owned(), to: None, aim: Aim::Gap, is_sure: true, rest: None, hung: None });
        cx.notify();
    }

    /// The pieces it can change places with. In the Library yours and Freshcoat's hang apart.
    fn row_of(&self, id: &str) -> Vec<usize> {
        let is_one = |piece: &Piece| match piece {
            Piece::Collection(cover) => self.face == Face::Home || cover.is_own == is_own(id),
            Piece::Picture(_) => false,
        };
        self.hung.pieces.iter().enumerate().filter(|(_, (piece, _))| is_one(piece)).map(|(at, _)| at).collect()
    }

    fn slots(&self, sorting: &Sorting) -> Option<(Vec<usize>, Slots)> {
        let row = self.row_of(&sorting.id);
        let key = Showing::Collection(sorting.id.clone());
        let from = row.iter().position(|at| self.hung.keys[*at] == key)?;
        let places = row.iter().map(|at| self.hung.pieces[*at].1).collect::<Vec<_>>();
        let to = sorting.to.unwrap_or(from).min(places.len() - 1);
        Some((row, Slots { places, from, to }))
    }

    fn spot(&self, window: &Window) -> (f64, f64) {
        let held = self.under_mouse(window);
        (held.mid_x(), held.mid_y())
    }

    /// Before the pieces are drawn: what is held over what, and how everything hangs with the gap.
    pub(crate) fn follow_sorting(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Rc<Hung> {
        if self.sorting.is_some() && !cx.has_active_drag() {
            self.end_sorting(window);
        }
        let Some(mut sorting) = self.sorting.take() else { return self.hung.clone() };
        let Some((row, mut slots)) = self.slots(&sorting) else { return self.hung.clone() };
        let aim = slots.aim(self.spot(window));
        if aim != sorting.aim {
            sorting.aim = aim;
            sorting.is_sure = false;
            sorting.rest = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(REST).await;
                this.update(cx, |own, cx| {
                    if let Some(sorting) = &mut own.sorting {
                        sorting.is_sure = true;
                    }
                    cx.notify();
                })
                .ok();
            }));
        }
        if sorting.is_sure {
            match aim {
                Aim::Place(to) => slots.to = to,
                Aim::Back => slots.to = slots.from,
                Aim::Gap | Aim::Into(_) => {}
            }
            sorting.to = Some(slots.to);
        }
        let is_known = |known: &(Rc<Hung>, usize, Rc<Hung>)| Rc::ptr_eq(&known.0, &self.hung) && known.1 == slots.to;
        if !sorting.hung.as_ref().is_some_and(is_known) {
            sorting.hung = Some((self.hung.clone(), slots.to, Rc::new(self.with_gap(&row, &slots))));
        }
        let hung = sorting.hung.as_ref().map_or_else(|| self.hung.clone(), |(.., hung)| hung.clone());
        self.sorting = Some(sorting);
        hung
    }

    fn with_gap(&self, row: &[usize], slots: &Slots) -> Hung {
        let mut pieces = self.hung.pieces.clone();
        for (place, at) in row.iter().enumerate() {
            pieces[*at].0 = self.hung.pieces[row[slots.at(place)]].0.clone();
        }
        let mut hung = Hung::new(pieces);
        hung.height = self.hung.height;
        hung
    }

    pub(crate) fn is_sorted(&self, id: &str) -> bool {
        self.sorting.as_ref().is_some_and(|sorting| sorting.id == id)
    }

    /// The pictures of the dragged one would go in here.
    pub(crate) fn takes_sorted(&self, id: &str) -> bool {
        let Some(sorting) = self.sorting.as_ref().filter(|sorting| sorting.is_sure) else { return false };
        let Aim::Into(place) = sorting.aim else { return false };
        self.slots(sorting).is_some_and(|(row, slots)| self.hung.keys[row[slots.at(place)]] == Showing::Collection(id.to_owned()))
    }

    /// Let go over the wall.
    pub(crate) fn drop_sorted(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(sorting) = self.sorting.take() else { return };
        self.landing = Some((Showing::Collection(sorting.id.clone()), self.under_mouse(window)));
        let Some((row, slots)) = self.slots(&sorting) else { return };
        match slots.aim(self.spot(window)) {
            Aim::Into(place) => {
                let Showing::Collection(into) = self.hung.keys[row[slots.at(place)]].clone() else { return };
                self.add_from(&sorting.id, &into, cx);
            }
            Aim::Place(to) => self.arrange(&sorting.id, &row, &Slots { to, ..slots }, cx),
            Aim::Gap => self.arrange(&sorting.id, &row, &slots, cx),
            Aim::Back => {}
        }
        cx.notify();
    }

    /// The next one it stands in front of. At the end of what is shown, right behind the one before it.
    fn arrange(&mut self, id: &str, row: &[usize], slots: &Slots, cx: &mut Context<Self>) {
        if slots.to == slots.from {
            return;
        }
        let at = |place: usize| match &self.hung.keys[row[slots.at(place)]] {
            Showing::Collection(id) | Showing::Picture(id) => id.clone(),
        };
        let before = if slots.to + 1 < row.len() { Some(at(slots.to + 1)) } else { self.after(&at(slots.to - 1), id, cx) };
        self.model.update(cx, |model, cx| model.arrange_collection(id, before.as_deref(), cx));
    }

    fn after(&self, other: &str, id: &str, cx: &App) -> Option<CollectionID> {
        let mut all = self.model.read(cx).collections_in_order().into_iter().filter(|own| own.id != id).skip_while(|own| own.id != other);
        all.nth(1).map(|own| own.id.clone())
    }

    /// It was let go somewhere else, or Escape put it back.
    fn end_sorting(&mut self, window: &Window) {
        let Some(sorting) = self.sorting.take() else { return };
        let held = self.under_mouse(window);
        // On a display at the top it has arrived: here it is simply there again.
        if held.mid_y() > 0.0 {
            self.landing = Some((Showing::Collection(sorting.id), held));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slots(from: usize, to: usize) -> Slots {
        let places = (0..4).map(|at| Rect::new(f64::from(at) * 420.0, 0.0, 396.0, 190.0)).collect();
        Slots { places, from, to }
    }

    #[test]
    fn the_others_close_up_and_make_room() {
        let order = |from, to| (0..4).map(|place| slots(from, to).at(place)).collect::<Vec<_>>();
        assert_eq!(order(1, 1), [0, 1, 2, 3]);
        assert_eq!(order(0, 2), [1, 2, 0, 3]);
        assert_eq!(order(0, 3), [1, 2, 3, 0]);
        assert_eq!(order(3, 0), [3, 0, 1, 2]);
        assert_eq!(order(2, 1), [0, 2, 1, 3]);
    }

    #[test]
    fn the_middle_takes_its_pictures_and_the_sides_make_room() {
        let slots = slots(0, 0);
        assert_eq!(slots.aim((200.0, 90.0)), Aim::Gap);
        assert_eq!(slots.aim((420.0 + 198.0, 95.0)), Aim::Into(1));
        assert_eq!(slots.aim((420.0 + 40.0, 95.0)), Aim::Place(1));
        assert_eq!(slots.aim((420.0 + 380.0, 95.0)), Aim::Place(1));
        assert_eq!(slots.aim((420.0 + 198.0, 10.0)), Aim::Place(1));
        // Just between two of them, further below, and far away.
        assert_eq!(slots.aim((840.0 - 6.0, 95.0)), Aim::Place(2));
        assert_eq!(slots.aim((500.0, 290.0)), Aim::Gap);
        assert_eq!(slots.aim((500.0, 400.0)), Aim::Back);
        // Once the gap is there, the whole place is its own.
        assert_eq!(Slots { to: 1, ..slots }.aim((420.0 + 198.0, 95.0)), Aim::Gap);
    }
}
