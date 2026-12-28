use std::collections::BTreeSet;

use freshcoat_kit::PictureID;
use gpui::Keystroke;

/// The chosen tiles, the way Finder does it: cmd adds and removes one, shift takes everything up to the last one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PictureSelection {
    ids: BTreeSet<PictureID>,
    /// Where a shift-click starts.
    anchor: Option<PictureID>,
}

impl PictureSelection {
    pub fn ids(&self) -> &BTreeSet<PictureID> {
        &self.ids
    }

    pub fn anchor(&self) -> Option<&PictureID> {
        self.anchor.as_ref()
    }

    pub fn has(&self, id: &str) -> bool {
        self.ids.contains(id)
    }

    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    pub fn len(&self) -> usize {
        self.ids.len()
    }

    /// Returns true when the click is for opening the picture: nothing is chosen and no key is held.
    pub fn click(&mut self, id: &str, command: bool, shift: bool, order: &[PictureID]) -> bool {
        if shift {
            self.extend(id, order);
        } else if command || !self.is_empty() {
            self.toggle(id);
        } else {
            return true;
        }
        false
    }

    pub fn toggle(&mut self, id: &str) {
        if !self.ids.remove(id) {
            self.ids.insert(id.to_owned());
        }
        self.anchor = (!self.ids.is_empty()).then(|| id.to_owned());
    }

    pub fn extend(&mut self, id: &str, order: &[PictureID]) {
        let place = |id: &str| order.iter().position(|other| other == id);
        let Some(end) = place(id) else { return };
        let start = self.anchor.as_deref().and_then(place).unwrap_or(end);
        self.ids.extend(order[start.min(end)..=start.max(end)].iter().cloned());
        self.anchor.get_or_insert_with(|| id.to_owned());
    }

    pub fn all(&mut self, order: &[PictureID]) {
        (self.ids, self.anchor) = (order.iter().cloned().collect(), order.first().cloned());
    }

    /// What was chosen before a rectangle was drawn, and what it touches. `with` keeps the ones from before.
    pub fn draw(&mut self, before: &Self, touched: impl IntoIterator<Item = PictureID>, with: bool) {
        let mut next = if with { before.clone() } else { Self::default() };
        for id in touched {
            next.anchor.get_or_insert_with(|| id.clone());
            next.ids.insert(id);
        }
        *self = next;
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Lets go of what isn't shown any more, so nothing out of sight is deleted.
    pub fn keep(&mut self, order: &[PictureID]) {
        self.ids.retain(|id| order.contains(id));
        if self.anchor.as_ref().is_some_and(|anchor| !self.ids.contains(anchor)) {
            self.anchor = order.iter().find(|id| self.ids.contains(*id)).cloned();
        }
    }
}

/// The library picture before or after one, round and round. `place` is where one was that has left the list: the picture
/// after it stands there now.
pub struct LibrarySteps;

impl LibrarySteps {
    pub fn step(from: &str, by: isize, order: &[PictureID], place: usize) -> Option<PictureID> {
        let count = order.len() as isize;
        let gone = place.min(order.len()) as isize;
        let there = order.iter().position(|id| id == from).map(|index| index as isize);
        let index = there.unwrap_or(if by > 0 { gone - 1 } else { gone });
        (count > 0).then(|| order[(index + by).rem_euclid(count) as usize].clone())
    }

    /// What to show when this one is deleted: the next, at the end the one before. None when it was the last.
    pub fn after(id: &str, order: &[PictureID], place: usize) -> Option<PictureID> {
        match order.iter().position(|other| other == id) {
            None => order.get(place.min(order.len().saturating_sub(1))),
            Some(index) => order.get(index + 1).or_else(|| order.get(index.checked_sub(1)?)),
        }
        .cloned()
    }
}

/// The page's keys, while no text field has them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Left,
    Right,
    Up,
    Down,
    Escape,
    Delete,
    All,
}

impl Key {
    pub fn of(stroke: &Keystroke) -> Option<Self> {
        let held = stroke.modifiers;
        if held.alt || held.control || held.shift {
            return None;
        }
        match (held.platform, stroke.key.as_str()) {
            (true, "a") => Some(Self::All),
            (true, "backspace" | "delete") => Some(Self::Delete),
            (false, "left") => Some(Self::Left),
            (false, "right") => Some(Self::Right),
            (false, "up") => Some(Self::Up),
            (false, "down") => Some(Self::Down),
            (false, "escape") => Some(Self::Escape),
            _ => None,
        }
    }
}
