use std::{collections::HashMap, hash::Hash};

use gpui::Window;

use super::{Follow, Motion};

/// A Follow for each of many things, by key. One that leaves is forgotten once it has arrived.
#[derive(Clone, Debug)]
pub struct Many<K> {
    motion: Motion,
    all: HashMap<K, (Follow, bool)>,
}

impl<K: Eq + Hash + Clone> Many<K> {
    pub fn new(motion: Motion) -> Self {
        Self { motion, all: HashMap::new() }
    }

    /// Follows `to`. A new one starts from `from`.
    pub fn enter(&mut self, key: K, from: f32, to: f32) {
        let (follow, leaves) = self.all.entry(key).or_insert_with(|| (Follow::new(from, self.motion), false));
        *leaves = false;
        follow.to(to);
    }

    /// Follows `to`. A new one is there at once.
    pub fn to(&mut self, key: K, to: f32) {
        self.enter(key, to, to);
    }

    pub fn snap(&mut self, key: K, at: f32) {
        self.all.insert(key, (Follow::new(at, self.motion), false));
    }

    /// Follows `to` and is forgotten when it gets there.
    pub fn leave(&mut self, key: &K, to: f32) {
        if let Some((follow, leaves)) = self.all.get_mut(key) {
            *leaves = true;
            follow.to(to);
        }
    }

    /// Everything that isn't in `keys` leaves for `to`.
    pub fn leave_others(&mut self, keys: &[K], to: f32) {
        for (key, (follow, leaves)) in &mut self.all {
            if !keys.contains(key) {
                *leaves = true;
                follow.to(to);
            }
        }
    }

    pub fn remove(&mut self, key: &K) {
        self.all.remove(key);
    }

    /// The value for this frame, or nothing for what was never here or has left.
    pub fn now(&mut self, key: &K, window: &Window) -> Option<f32> {
        let (follow, leaves) = self.all.get_mut(key)?;
        let at = follow.now(window);
        if *leaves && !follow.is_moving() {
            self.all.remove(key);
            return None;
        }
        Some(at)
    }

    pub fn step(&mut self, dt: f32) {
        self.all.retain(|_, (follow, leaves)| {
            follow.step(dt);
            !*leaves || follow.is_moving()
        });
    }

    pub fn at(&self, key: &K) -> Option<f32> {
        self.all.get(key).map(|(follow, _)| follow.at())
    }

    pub fn is_leaving(&self, key: &K) -> bool {
        self.all.get(key).is_some_and(|(_, leaves)| *leaves)
    }

    pub fn keys(&self) -> impl Iterator<Item = &K> {
        self.all.keys()
    }

    pub fn is_moving(&self) -> bool {
        self.all.values().any(|(follow, _)| follow.is_moving())
    }
}
