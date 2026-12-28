//! In which order the collections stand on every page.

use std::collections::HashMap;

use freshcoat_kit::{CollectionID, WallpaperCollection};
use gpui::Context;

use super::{WallpaperModel, history::Part};

impl WallpaperModel {
    /// What is on, your own from the newest on, then what Freshcoat brought. Once you have moved one by hand they stay as they
    /// are, and only new ones come in front.
    pub fn collections_in_order(&self) -> Vec<&WallpaperCollection> {
        let by_hand: HashMap<&str, usize> = self.settings.collection_order.iter().map(String::as_str).zip(1..).collect();
        let mut all: Vec<_> = self.collections.iter().collect();
        all.sort_by_key(|own| {
            let is_own = !own.id.starts_with("starter-");
            let is_on = by_hand.is_empty() && !self.displays_of(&own.id).is_empty();
            let place = by_hand.get(own.id.as_str()).copied().unwrap_or(0);
            (place, !is_on, !is_own, if is_own { -own.created_at.as_nanosecond() } else { 0 })
        });
        all
    }

    /// Puts one in front of another, or at the end.
    pub fn arrange_collection(&mut self, id: &str, before: Option<&str>, cx: &mut Context<Self>) {
        if before == Some(id) || self.collection(id).is_none() {
            return;
        }
        let there: Vec<CollectionID> = self.collections_in_order().into_iter().map(|own| own.id.clone()).collect();
        let mut next: Vec<CollectionID> = there.iter().filter(|own| *own != id).cloned().collect();
        let place = before.and_then(|before| next.iter().position(|own| own == before)).unwrap_or(next.len());
        next.insert(place, id.to_owned());
        if next != there {
            self.set_collection_order(next, cx);
        }
    }

    pub(super) fn set_collection_order(&mut self, order: Vec<CollectionID>, cx: &mut Context<Self>) -> bool {
        let before = self.settings.collection_order.clone();
        let is_saved = self.change_settings(|settings| settings.collection_order.clone_from(&order), cx);
        if is_saved && before != order {
            self.note(Part::Order(before, order), cx);
        }
        is_saved
    }
}
