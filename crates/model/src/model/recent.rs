//! What has been up on the display the pages are built around, the newest first, to go back to one of them. In a file of its
//! own, so it is there after Freshcoat was quit.

use std::collections::BTreeSet;

use freshcoat_kit::{CollectionID, PictureID, Showing};
use gpui::Context;
use serde::{Deserialize, Serialize};

use super::WallpaperModel;

/// With the one that is up.
const MOST: usize = 13;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Recent {
    pub picture: PictureID,
    /// Where it came from. None: it was on alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collection: Option<CollectionID>,
}

impl WallpaperModel {
    pub(super) fn read_recent(&mut self) {
        self.recent = self.folder.read(&self.folder.recent()).unwrap_or_default();
    }

    /// Whenever the desktop may have changed. A light of the same picture is no other picture.
    pub(super) fn note_up(&mut self) {
        if !self.is_loaded || self.state.try_on.is_some() {
            return;
        }
        let Some(now) = self.showing(None) else { return };
        let up = Recent { picture: now.slot.picture, collection: self.collection_showing(None).map(|own| own.id.clone()) };
        if self.recent.first() == Some(&up) {
            return;
        }
        if self.history.is_quiet() && self.recent.get(1) == Some(&up) {
            // Taken back: as if the other one had never been up.
            self.recent.remove(0);
        } else {
            self.recent.retain(|known| *known != up);
            self.recent.insert(0, up);
            self.recent.truncate(MOST);
        }
        if !self.is_on_trial {
            let _ = self.folder.write(&self.recent, &self.folder.recent());
        }
    }

    fn is_there(&self, recent: &Recent) -> bool {
        self.pictures.contains_key(&recent.picture)
    }

    /// Where it would run: gone from there, it goes up alone.
    fn home_of(&self, recent: &Recent) -> Option<&CollectionID> {
        let own = self.collection(recent.collection.as_ref()?)?;
        super::library::members(own).any(|id| *id == recent.picture).then_some(&own.id)
    }

    /// The pictures that were up before the one that is, each once.
    pub fn recent(&self) -> Vec<Recent> {
        let left = || self.left_over(None)?.look.map(|(slot, _)| slot);
        let mut seen: BTreeSet<PictureID> = self.showing(None).map(|now| now.slot).or_else(left).map(|up| up.picture).into_iter().collect();
        self.recent.iter().filter(|recent| self.is_there(recent) && seen.insert(recent.picture.clone())).cloned().collect()
    }

    /// What was on before a collection that is deleted.
    pub(super) fn before_the_deleted(&self) -> Option<Recent> {
        self.recent().into_iter().find(|to| to.collection.as_ref().is_none_or(|own| self.collection(own).is_some()))
    }

    /// Whether a collection changes by itself where it runs.
    fn takes_turns(&self, collection: &str) -> bool {
        let running = freshcoat_kit::Running::new(Showing::Collection(collection.to_owned()), self.now);
        self.now_of(&running).is_some_and(|now| now.until.is_some())
    }

    /// What is up on the main display changes only when somebody changes it.
    fn is_still(&self) -> bool {
        self.showing(None).is_none_or(|now| now.until.is_none()) && !self.stays(None)
    }

    /// What Back goes to. While something is up that doesn't change, that is the collection that ran before it.
    pub fn back(&self) -> Option<Recent> {
        let on = self.running(None).map(|running| &running.showing);
        let is_other = |id: &CollectionID| on != Some(&Showing::Collection(id.clone()));
        let ran = |recent: &&Recent| self.home_of(recent).is_some_and(|id| is_other(id) && self.takes_turns(id));
        let before = self.recent.iter().filter(|recent| self.is_there(recent)).find(ran).filter(|_| self.is_still());
        before.cloned().or_else(|| self.recent().into_iter().next())
    }

    /// "My autumn" when going back starts that collection again, otherwise the picture's name.
    pub fn back_name(&self, to: &Recent) -> String {
        let own = self.home_of(to).filter(|id| self.is_still() && self.takes_turns(id)).and_then(|id| self.collection(id));
        own.map(|own| own.name.clone()).or_else(|| Some(self.picture(&to.picture)?.name.clone())).unwrap_or_default()
    }

    /// Puts one of them up again on the main display, in its collection when that still has it.
    pub fn go_back(&mut self, to: &Recent, cx: &mut Context<Self>) -> bool {
        let text = format!("Back to {}", self.back_name(to));
        let home = self.home_display();
        let worked = match self.home_of(to).cloned() {
            Some(own) => {
                let is_home = |display: &String| home.as_ref().is_none_or(|home| home == display);
                let there = self.displays_of(&own).into_iter().filter(is_home).collect();
                self.start_at(&to.picture, None, &own, there, home.as_deref(), cx)
            }
            None => self.is_there(to) && self.set_it(Showing::Picture(to.picture.clone()), home.as_deref(), cx),
        };
        if worked {
            self.show_desktop_step(text, cx);
        }
        worked
    }
}
