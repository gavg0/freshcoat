//! Several pictures at once: ⌘ click and ⇧ click choose them, then they are taken out or moved together.

use freshcoat_kit::{PictureID, WallpaperCollection};
use freshcoat_ui::{Icon, button, sans};
use gpui::{AnyElement, Context, FontWeight, IntoElement, ParentElement, Styled, px};

use crate::{
    page::StagePage,
    rhythm::{quiet, row},
};

#[derive(Default)]
pub(crate) struct Chosen {
    ids: Vec<PictureID>,
    /// Where a click with ⇧ begins.
    from: Option<PictureID>,
}

impl Chosen {
    pub fn ids(&self) -> &[PictureID] {
        &self.ids
    }

    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    pub fn has(&self, id: &PictureID) -> bool {
        self.ids.contains(id)
    }

    /// True when there was something to let go of.
    pub fn clear(&mut self) -> bool {
        !std::mem::take(self).ids.is_empty()
    }

    /// `kept` is the one the window shows: what is chosen with ⇧ begins there when nothing else was clicked.
    pub fn click(&mut self, id: &PictureID, to_here: bool, kept: Option<&PictureID>, order: &[PictureID]) {
        let place = |id: &PictureID| order.iter().position(|other| other == id);
        if to_here {
            let Some(end) = place(id) else { return };
            let from = self.from.as_ref().or(kept).and_then(place).unwrap_or(end);
            for id in &order[from.min(end)..=from.max(end)] {
                if !self.has(id) {
                    self.ids.push(id.clone());
                }
            }
            self.from.get_or_insert_with(|| order[from].clone());
        } else if self.has(id) {
            self.ids.retain(|other| other != id);
            self.from = (!self.ids.is_empty()).then(|| id.clone());
        } else {
            self.ids.push(id.clone());
            self.from = Some(id.clone());
        }
        self.keep(order);
    }

    /// Only what is there, in the order it has there.
    pub fn keep(&mut self, order: &[PictureID]) {
        self.ids = order.iter().filter(|id| self.has(id)).cloned().collect();
        self.from = self.from.take().filter(|from| order.contains(from));
    }
}

/// `ids` one after the other at `index` among the shown ones that stay. What isn't shown keeps its place.
pub(crate) fn placed(ids: &[PictureID], pictures: &[PictureID], shown: &[PictureID], index: usize) -> Vec<PictureID> {
    let mut rest: Vec<PictureID> = pictures.iter().filter(|other| !ids.contains(other)).cloned().collect();
    let next = shown.iter().filter(|other| !ids.contains(other)).nth(index);
    let at = next.and_then(|next| rest.iter().position(|other| other == next)).unwrap_or(rest.len());
    rest.splice(at..at, ids.iter().cloned());
    rest
}

fn without(ids: &[PictureID], stored: &WallpaperCollection) -> WallpaperCollection {
    let mut copy = stored.clone();
    let stays = |id: &PictureID| !ids.contains(id);
    copy.pictures.retain(stays);
    copy.sun.swaps.retain(|_, swapped| stays(swapped));
    copy.single = copy.single.filter(stays);
    copy.sun.picture = copy.sun.picture.filter(stays);
    copy.focus.retain(|rule| stays(&rule.picture));
    copy
}

impl StagePage {
    /// False when it couldn't be saved.
    pub(crate) fn place_several(&mut self, ids: &[PictureID], index: usize, cx: &mut Context<Self>) -> bool {
        let Some(stored) = self.stored(cx) else { return false };
        self.model.update(cx, |model, cx| {
            let pictures = placed(ids, &stored.pictures, &model.usable(&stored).pictures, index);
            pictures == stored.pictures || model.save_collection(&WallpaperCollection { pictures, ..stored }, cx)
        })
    }

    pub(crate) fn take_several(&mut self, ids: &[PictureID], cx: &mut Context<Self>) -> bool {
        let Some(stored) = self.stored(cx) else { return false };
        let is_saved = self.model.update(cx, |model, cx| {
            let is_saved = model.save_collection(&without(ids, &stored), cx);
            if is_saved {
                let what = if ids.len() == 1 { "1 picture".to_owned() } else { format!("{} pictures", ids.len()) };
                model.show_step(format!("Took {what} out of {}", stored.name), cx);
            }
            is_saved
        });
        if is_saved {
            self.chosen.clear();
            self.model.update(cx, |model, cx| model.know_tip("stage/row", cx));
        }
        cx.notify();
        is_saved
    }

    pub(crate) fn take_chosen(&mut self, cx: &mut Context<Self>) {
        let ids = self.chosen.ids().to_vec();
        self.take_several(&ids, cx);
    }

    /// In place of the rhythm while some are chosen.
    pub(crate) fn chosen_part(&self, count: usize, cx: &mut Context<Self>) -> AnyElement {
        let take = button("take-chosen", "Take out").small().on_click(cx.listener(|own, _, _, cx| own.take_chosen(cx)));
        let none =
            button("choose-none", "Choose none").quiet().small().icon(Icon::Xmark).icon_only().on_click(cx.listener(|own, _, _, cx| {
                own.chosen.clear();
                cx.notify();
            }));
        row()
            .gap(px(12.0))
            .child(sans(15.0).font_weight(FontWeight::SEMIBOLD).whitespace_nowrap().child(format!("{count} chosen")))
            .child(quiet("Drag them to a place, or"))
            .child(take)
            .child(none)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(names: &str) -> Vec<PictureID> {
        names.chars().map(String::from).collect()
    }

    fn click(chosen: &mut Chosen, id: &str, to_here: bool) -> String {
        chosen.click(&id.to_owned(), to_here, None, &ids("abcdef"));
        chosen.ids().concat()
    }

    #[test]
    fn one_after_the_other_and_all_between_two() {
        let mut chosen = Chosen::default();
        assert_eq!(click(&mut chosen, "d", false), "d");
        assert_eq!(click(&mut chosen, "b", false), "bd", "in the order of the row");
        assert_eq!(click(&mut chosen, "e", true), "bcde");
        assert_eq!(click(&mut chosen, "c", false), "bde");
        chosen.keep(&ids("aef"));
        assert_eq!(chosen.ids().concat(), "e", "what is gone isn't chosen");
        assert!(chosen.clear() && !chosen.clear());
    }

    #[test]
    fn shift_begins_at_the_one_the_window_shows() {
        let mut chosen = Chosen::default();
        chosen.click(&"d".to_owned(), true, Some(&"b".to_owned()), &ids("abcdef"));
        assert_eq!(chosen.ids().concat(), "bcd");
    }

    #[test]
    fn several_land_side_by_side() {
        let place = |what: &str, index| placed(&ids(what), &ids("abcxdef"), &ids("abcdef"), index).concat();
        assert_eq!(place("bd", 0), "bdacxef");
        assert_eq!(place("bd", 2), "acxbdef", "x isn't shown and keeps its place");
        assert_eq!(place("bd", 4), "acxefbd");
        assert_eq!(place("ab", 0), "abcxdef");
    }
}
