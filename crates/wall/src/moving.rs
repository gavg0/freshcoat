//! Things that change their place, come and go, or are swapped for another.

use std::{collections::HashMap, hash::Hash};

use freshcoat_kit::Rect;
use freshcoat_ui::{FADE, Follow, SNAPPY};
use gpui::Window;

/// A rectangle on its way to another one.
#[derive(Clone, Copy)]
pub struct Moving([Follow; 4]);

impl Moving {
    pub fn new(at: Rect) -> Self {
        Self(sides(at).map(|side| Follow::new(side, SNAPPY)))
    }

    pub fn to(&mut self, to: Rect) {
        self.0.iter_mut().zip(sides(to)).for_each(|(follow, side)| follow.to(side));
    }

    pub fn snap(&mut self, at: Rect) {
        if self.0.iter().zip(sides(at)).any(|(follow, side)| follow.target() != side) {
            *self = Self::new(at);
        }
    }

    fn target(&self) -> Rect {
        let [x, y, width, height] = self.0.each_ref().map(|follow| f64::from(follow.target()));
        Rect::new(x, y, width, height)
    }

    pub fn shift(&mut self, down: f64) {
        self.0[1].shift(down as f32);
    }

    pub fn is_moving(&self) -> bool {
        self.0.iter().any(Follow::is_moving)
    }

    pub fn now(&mut self, window: &Window) -> Rect {
        let [x, y, width, height] = self.0.each_mut().map(|follow| f64::from(follow.now(window)));
        Rect::new(x, y, width.max(0.0), height.max(0.0))
    }
}

fn sides(of: Rect) -> [f32; 4] {
    [of.x, of.y, of.width, of.height].map(|side| side as f32)
}

struct One<D> {
    at: Moving,
    shown: Follow,
    data: D,
    leaves: bool,
}

/// Many things, each with a place of its own: they move when the list changes, new ones fade in and gone ones fade out where
/// they were.
pub struct Crowd<K, D>(HashMap<K, One<D>>);

/// One of a crowd in this frame.
pub struct Seen<K, D> {
    pub key: K,
    pub at: Rect,
    pub shown: f32,
    pub data: D,
    /// Its place in the list. None: it is on its way out.
    pub index: Option<usize>,
}

impl<K, D> Default for Crowd<K, D> {
    fn default() -> Self {
        Self(HashMap::new())
    }
}

impl<K: Eq + Hash + Clone, D: Clone> Crowd<K, D> {
    /// Everything is that much further down, without having moved to the eye.
    pub fn shift(&mut self, down: f64) {
        self.0.values_mut().for_each(|one| one.at.shift(down));
    }

    /// It comes from there: whatever `follow` says next, it moves to its place.
    pub fn from(&mut self, key: &K, at: Rect) {
        if let Some(one) = self.0.get_mut(key) {
            let to = one.at.target();
            one.at = Moving::new(at);
            one.at.to(to);
        }
    }

    /// Those that are drawn, those that leave first. `moves` says that the list changed; otherwise only the window did, or
    /// the page was scrolled, and everything is at its place at once.
    pub fn follow(&mut self, items: Vec<(K, Rect, D)>, moves: bool, window: &Window) -> Vec<Seen<K, D>> {
        for one in self.0.values_mut() {
            one.leaves = true;
        }
        let mut order = Vec::with_capacity(items.len());
        for (key, place, data) in items {
            order.push(key.clone());
            let one = self.0.entry(key).or_insert_with(|| {
                let shown = Follow::new(if moves { 0.0 } else { 1.0 }, FADE);
                One { at: Moving::new(place), shown, data: data.clone(), leaves: false }
            });
            if moves {
                one.at.to(place)
            } else {
                one.at.snap(place)
            }
            one.shown.to(1.0);
            (one.data, one.leaves) = (data, false);
        }
        self.0.retain(|_, one| {
            if one.leaves {
                let was_leaving = one.shown.target() == 0.0;
                one.shown.to(0.0);
                return (moves || was_leaving) && one.shown.is_moving();
            }
            true
        });
        let gone = self.0.iter().filter(|(_, one)| one.leaves).map(|(key, _)| (key.clone(), None));
        let all: Vec<_> =
            gone.collect::<Vec<_>>().into_iter().chain(order.into_iter().enumerate().map(|(index, key)| (key, Some(index)))).collect();
        all.into_iter()
            .filter_map(|(key, index)| {
                let one = self.0.get_mut(&key)?;
                Some(Seen { at: one.at.now(window), shown: one.shown.now(window), data: one.data.clone(), key, index })
            })
            .collect()
    }
}

/// One thing that is swapped for another: the new one fades in over the old one.
pub struct Swap<T>(Vec<(T, Follow)>);

impl<T: PartialEq + Clone> Swap<T> {
    pub fn new(first: T) -> Self {
        Self(vec![(first, Follow::new(1.0, FADE))])
    }

    /// Those that can be seen and how much, the newest last.
    pub fn follow(&mut self, now: &T, window: &Window) -> Vec<(T, f32)> {
        if self.0.last().is_none_or(|(last, _)| last != now) {
            for (_, shown) in &mut self.0 {
                shown.to(0.0);
            }
            let from = match self.0.iter().position(|(other, _)| other == now) {
                Some(there) => self.0.remove(there).1,
                None => Follow::new(0.0, FADE),
            };
            self.0.push((now.clone(), from));
        }
        if let Some((_, shown)) = self.0.last_mut() {
            shown.to(1.0);
        }
        let seen: Vec<(T, f32)> = self.0.iter_mut().map(|(value, shown)| (value.clone(), shown.now(window))).collect();
        let last = self.0.len() - 1;
        let mut at = 0;
        self.0.retain(|(_, shown)| {
            at += 1;
            at > last || shown.is_moving() || shown.at() > 0.0
        });
        seen.into_iter().filter(|(_, shown)| *shown > 0.0).collect()
    }
}
