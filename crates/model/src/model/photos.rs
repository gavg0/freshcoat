//! Photos and videos from Finder.

use std::{
    collections::{BTreeSet, HashSet},
    path::PathBuf,
    rc::Rc,
};

use freshcoat_desktop::{OpenKind, OpenPanel};
use freshcoat_kit::{Mode, Picture, PictureID, SunLight, WallpaperCollection};
use gpui::{Context, Task};

use super::{
    PhotoInHand, WallpaperModel,
    coming::{Arrived, StayedOut},
    history::never_there,
    library::already_in,
    notices::Perform,
};

impl WallpaperModel {
    /// Copies dropped photos into the library folder, and of videos the first frame; their loop follows. Returns the readable ones
    /// and says which weren't. They are in the caller's hand until `put_photos_down`. Dropping the task stops it: what was copied
    /// by then goes with the unused photos.
    pub fn bring_in(&mut self, files: Vec<PathBuf>, cx: &mut Context<Self>) -> Task<Vec<PhotoInHand>> {
        let files = self.sort_out(files, cx);
        if files.is_empty() {
            return Task::ready(Vec::new());
        }
        let copied = self.copy_in(files, cx);
        cx.spawn(async move |this, cx| {
            let (photos, out) = copied.await;
            this.update(cx, |model, cx| model.say_what_stayed_out(&out, cx)).ok();
            photos
        })
    }

    /// Whoever had them in hand is done with them: they are in the library now, or not wanted. Until then their videos are
    /// prepared.
    pub fn put_photos_down(&mut self, photos: &[PhotoInHand], cx: &mut Context<Self>) {
        self.put_down(photos.iter().map(|photo| &photo.photo.source), cx);
    }

    /// "2 photos", "3 videos", "2 photos and 1 video"
    fn counted(&self, pictures: &[&Picture]) -> String {
        let videos = pictures.iter().filter(|picture| self.is_from_video(&picture.recipe)).count();
        match (pictures.len() - videos, videos) {
            (photos, 0) => count(photos, "photo"),
            (0, videos) => count(videos, "video"),
            (photos, videos) => format!("{} and {}", count(photos, "photo"), count(videos, "video")),
        }
    }

    /// Takes photos into the library. One photo that isn't meant for a collection is `photo_in_hand` then and comes back to be
    /// finished; the rest is kept as it is.
    pub fn take_in(&mut self, files: Vec<PathBuf>, into: Option<&str>, cx: &mut Context<Self>) -> Task<Option<PhotoInHand>> {
        let files = self.sort_out(files, cx);
        if files.is_empty() {
            return Task::ready(None);
        }
        let (into, copied) = (into.map(str::to_owned), self.copy_in(files, cx));
        let (tell, answer) = async_channel::bounded::<PhotoInHand>(1);
        // On its own, so leaving the page doesn't lose half of them.
        cx.spawn(async move |this, cx| {
            let (mut photos, out) = copied.await;
            let one = if photos.len() == 1 && into.is_none() { photos.pop() } else { None };
            this.update(cx, |model, cx| {
                if photos.is_empty() {
                    model.say_what_stayed_out(&out, cx);
                } else {
                    model.keep_all(&photos, into, &out, cx);
                }
                if let Some(one) = one {
                    // It takes the place of the last one, unless the page that asked is gone.
                    if tell.try_send(one.clone()).is_ok() {
                        let last = model.photo_in_hand.replace(one.clone());
                        photos.extend(last.filter(|last| last.photo.source != one.photo.source));
                        cx.notify();
                    } else {
                        photos.push(one);
                    }
                }
                model.put_photos_down(&photos, cx);
            })
            .ok();
        })
        .detach();
        cx.background_executor().spawn(async move { answer.recv().await.ok() })
    }

    fn say_what_stayed_out(&mut self, out: &StayedOut, cx: &mut Context<Self>) {
        if let Some(text) = out.reasons().or_else(|| out.line()) {
            self.show_problem(text, cx);
        }
    }

    fn keep_all(&mut self, photos: &[PhotoInHand], into: Option<String>, out: &StayedOut, cx: &mut Context<Self>) {
        let before: HashSet<PictureID> = self.pictures.keys().cloned().collect();
        let stored = into.as_deref().and_then(|id| self.collection(id)).cloned();
        if into.is_some() && stored.is_none() {
            // Deleted meanwhile, and they were meant for it.
            return self.say_what_stayed_out(out, cx);
        }
        let (kept, failed) = self.keep_each(photos, cx);
        if kept.is_empty() {
            return;
        }
        let ids: Vec<PictureID> = kept.iter().map(|picture| picture.id.clone()).collect();
        let new: Vec<Picture> = kept.iter().filter(|picture| !before.contains(&picture.id)).cloned().collect();
        if stored.as_ref().is_some_and(|stored| !self.add(&ids, &stored.id, None, cx)) {
            // They were meant for the collection. Alone in the library nobody would know of them.
            if self.throw_away(&new, cx) {
                self.forget_videos_of(&new, cx);
            }
            return;
        }
        let came: Vec<Picture> = match &stored {
            Some(stored) => kept.iter().filter(|picture| !stored.pictures.contains(&picture.id)).cloned().collect(),
            None => new.clone(),
        };
        if came.is_empty() {
            // A photo that couldn't be saved has the notice.
            if failed == 0 {
                let one = if let [one] = &kept[..] { Some(one.name.as_str()) } else { None };
                let here = || "Those are in the library already".to_owned();
                self.tell(stored.as_ref().map_or_else(here, |stored| already_in(one, &stored.name)), 0, out, None, cx);
            }
            return;
        }
        let one = if let [one] = &came[..] { Some(one.name.clone()) } else { None };
        let what = one.clone().unwrap_or_else(|| self.counted(&came.iter().collect::<Vec<_>>()));
        let text = match &stored {
            Some(collection) => format!("Added {what} to {}", collection.name),
            None => format!("Added {what}"),
        };
        let is_loose = stored.is_none();
        let added: BTreeSet<PictureID> = came.into_iter().map(|picture| picture.id).collect();
        let undo: Perform = Rc::new(move |model, cx| {
            // One that stays in the collection stays in the library too.
            let is_out = stored.as_ref().is_none_or(|stored| model.unlist(&added, &stored.id, stored.single.as_ref(), cx));
            if is_out && model.throw_away_too(&new, stored.is_some(), cx) {
                model.show(one.as_ref().map_or_else(|| "Took them out again".to_owned(), |one| format!("Took {one} out again")), cx);
            }
        });
        self.tell(text, failed, out, Some(undo), cx);
        if is_loose {
            cx.emit(Arrived::Pictures(ids));
        }
    }

    /// One notice for what came, how many couldn't be saved and what couldn't be read.
    fn tell(&mut self, text: String, failed: usize, out: &StayedOut, undo: Option<Perform>, cx: &mut Context<Self>) {
        let problem = out.line();
        let (is_problem, mut text) = (failed > 0 || problem.is_some(), text);
        if failed > 0 {
            text.push_str(&format!(". {failed} more couldn't be saved"));
        }
        if let Some(problem) = problem {
            text.push_str(&format!(". {}", problem.trim_end_matches('.')));
        }
        let seconds = if is_problem {
            8
        } else if undo.is_some() {
            7
        } else {
            3
        };
        let undo = undo.map(|undo| ("Undo".into(), undo));
        self.present(text.into(), is_problem, undo.into_iter().chain(out.why()), seconds, cx);
    }

    /// The photos as library pictures, each once, and how many couldn't be saved.
    fn keep_each(&mut self, photos: &[PhotoInHand], cx: &mut Context<Self>) -> (Vec<Picture>, usize) {
        let mut kept: Vec<Picture> = photos.iter().map(|photo| self.keep_photo(photo, cx)).collect();
        kept.retain(|picture| self.pictures.contains_key(&picture.id));
        let failed = photos.len() - kept.len();
        let mut seen = HashSet::new();
        kept.retain(|picture| seen.insert(picture.id.clone()));
        (kept, failed)
    }

    /// Takes back that these were kept, without a word of its own: they don't count as deleted. False when one of them couldn't
    /// be: that was said.
    pub(super) fn throw_away(&mut self, pictures: &[Picture], cx: &mut Context<Self>) -> bool {
        let mut worked = true;
        for picture in pictures {
            worked &= self.save_picture(&never_there(picture), cx);
        }
        worked
    }

    /// `throw_away_last`, and what they brought along goes too: their videos.
    fn throw_away_too(&mut self, pictures: &[Picture], has_begun: bool, cx: &mut Context<Self>) -> bool {
        let worked = self.throw_away_last(pictures, has_begun, cx);
        // Stuck half-way, a part of them can still be brought back.
        if worked {
            self.forget_videos_of(pictures, cx);
        }
        worked
    }

    /// The last step of an Undo. When it gets stuck after a part was done, `has_begun` or some of these, it says so.
    pub(super) fn throw_away_last(&mut self, pictures: &[Picture], has_begun: bool, cx: &mut Context<Self>) -> bool {
        let worked = self.throw_away(pictures, cx);
        if !worked && (has_begun || pictures.iter().any(|picture| !self.pictures.contains_key(&picture.id))) {
            self.undone_in_part(cx);
        }
        worked
    }

    /// What it got stuck on has the notice already.
    pub(super) fn undone_in_part(&mut self, cx: &mut Context<Self>) {
        self.done_in_part("undone", cx);
    }

    pub(super) fn done_in_part(&mut self, what: &str, cx: &mut Context<Self>) {
        if let Some(problem) = self.notice.as_ref().map(|notice| notice.text.clone()) {
            self.show_problem(format!("Only a part of it is {what}. {problem}"), cx);
        }
    }

    /// Photos from Finder as they are. `add` puts them where they were dropped and answers whether that could be saved; Undo
    /// takes that back and removes the new ones.
    pub fn bring_photos(
        &mut self,
        files: Vec<PathBuf>,
        to: &str,
        cx: &mut Context<Self>,
        add: impl FnOnce(&mut Self, &[PictureID], &mut Context<Self>) -> bool + 'static,
    ) {
        let files = self.sort_out(files, cx);
        if files.is_empty() {
            return;
        }
        let (to, copied) = (to.to_owned(), self.copy_in(files, cx));
        cx.spawn(async move |this, cx| {
            let (photos, out) = copied.await;
            this.update(cx, |model, cx| match model.collection(&to).cloned() {
                Some(before) if !photos.is_empty() => {
                    model.bring(&photos, &out, before, add, cx);
                    model.put_photos_down(&photos, cx);
                }
                _ => {
                    model.say_what_stayed_out(&out, cx);
                    model.put_photos_down(&photos, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn bring(
        &mut self,
        photos: &[PhotoInHand],
        out: &StayedOut,
        before: WallpaperCollection,
        add: impl FnOnce(&mut Self, &[PictureID], &mut Context<Self>) -> bool,
        cx: &mut Context<Self>,
    ) {
        let known: HashSet<PictureID> = self.pictures.keys().cloned().collect();
        let (kept, mut failed) = self.keep_each(photos, cx);
        let ids: Vec<PictureID> = kept.iter().map(|picture| picture.id.clone()).collect();
        let is_in = !kept.is_empty() && add(self, &ids, cx);
        let Some(after) = self.collection(&before.id).cloned() else { return };
        let (inside, outside): (Vec<Picture>, Vec<Picture>) = kept.into_iter().partition(|picture| after.pictures.contains(&picture.id));
        let is_new = |picture: &&Picture| !known.contains(&picture.id);
        if !is_in {
            // They were meant for the collection. Alone in the library nobody would know of them.
            let lost: Vec<Picture> = outside.iter().filter(is_new).cloned().collect();
            if self.throw_away(&lost, cx) {
                self.forget_videos_of(&lost, cx);
            }
            failed += outside.len();
        }
        let came: Vec<&Picture> = inside.iter().filter(|picture| !before.pictures.contains(&picture.id)).collect();
        let light = changed_light(&before, &after);
        let new: Vec<Picture> =
            inside.iter().chain(&outside).filter(is_new).filter(|picture| self.pictures.contains_key(&picture.id)).cloned().collect();
        let has_undo = is_in && !new.is_empty() || !came.is_empty() || light.is_some();
        // What couldn't be saved has the notice.
        if failed > 0 && !has_undo {
            return;
        }
        let mut text = match (&came[..], light) {
            ([one], _) => format!("Added {}", one.name),
            ([], Some(light)) => {
                let shown = after.sun_slot(light).and_then(|slot| self.picture(&slot.picture)).map(|picture| picture.name.as_str());
                format!("{} shows {} now", light.title(), shown.unwrap_or_default())
            }
            ([], None) => already_in(if let [one] = &inside[..] { Some(one.name.as_str()) } else { None }, &before.name),
            (many, _) => format!("Added {}", self.counted(many)),
        };
        match outside.len() {
            _ if !is_in => {}
            0 => {}
            1 => text.push_str(". The other one is in the library"),
            many => text.push_str(&format!(". The other {many} are in the library")),
        }
        let undo: Perform = Rc::new(move |model, cx| {
            // One that stays in the collection stays in the library too.
            if model.take_back(&ids, &before, &after, cx) {
                model.throw_away_too(&new, before != after, cx);
            }
        });
        self.tell(text, failed, out, has_undo.then_some(undo), cx);
    }

    /// Not `remove`: what the drop changed, from `before` to `after`, is as it was again, and what was changed since then
    /// stays. False when it couldn't be saved.
    fn take_back(&mut self, ids: &[PictureID], before: &WallpaperCollection, after: &WallpaperCollection, cx: &mut Context<Self>) -> bool {
        let Some(stored) = self.collection(&before.id) else { return true };
        let is_added = |id: &PictureID| ids.contains(id) && !before.pictures.contains(id);
        let is_dropped = |old: Option<&PictureID>, then: Option<&PictureID>, now: Option<&PictureID>| {
            (old != then && then == now) || now.is_some_and(is_added)
        };
        let mut copy = stored.clone();
        if stored.pictures == after.pictures {
            copy.pictures.clone_from(&before.pictures);
        } else {
            copy.pictures.retain(|id| !is_added(id));
        }
        for light in SunLight::ALL {
            let old = before.sun.swaps.get(&light);
            if is_dropped(old, after.sun.swaps.get(&light), stored.sun.swaps.get(&light)) {
                match old {
                    Some(old) => copy.sun.swaps.insert(light, old.clone()),
                    None => copy.sun.swaps.remove(&light),
                };
            }
        }
        if is_dropped(before.sun.picture.as_ref(), after.sun.picture.as_ref(), stored.sun.picture.as_ref()) {
            copy.sun.picture.clone_from(&before.sun.picture);
        }
        if copy.single.as_ref().is_some_and(is_added) {
            copy.single.clone_from(&before.single);
        }
        copy == *stored || self.save_collection(&copy, cx)
    }

    /// Asks for photos and videos in macOS's panel. A lab never opens one: it takes what is in the folder `drop` of its library.
    pub fn choose_photos(&self) -> impl Future<Output = Vec<PathBuf>> + use<> {
        self.ask_for_files("Add", true)
    }

    /// For one place that is there already.
    pub fn choose_photo(&self) -> impl Future<Output = Vec<PathBuf>> + use<> {
        self.ask_for_files("Choose", false)
    }

    fn ask_for_files(&self, prompt: &'static str, several: bool) -> impl Future<Output = Vec<PathBuf>> + use<> {
        let drop = freshcoat_ui::lab::is_driven().then(|| self.folder.root.join("drop"));
        let asked = drop.is_none().then(|| OpenPanel { kind: OpenKind::Library, prompt, several }.open());
        async move {
            match asked {
                Some(asked) => asked.await,
                None => drop
                    .and_then(|drop| std::fs::read_dir(drop).ok())
                    .map(|files| files.flatten().map(|file| file.path()).collect())
                    .unwrap_or_default(),
            }
        }
    }
}

/// "1 photo", "2 photos"
pub(super) fn count(n: usize, word: &str) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}

/// The light a photo was dropped on: it shows another picture. Others can be lit again along with it.
fn changed_light(before: &WallpaperCollection, after: &WallpaperCollection) -> Option<SunLight> {
    if after.mode != Mode::Sun {
        return None;
    }
    let picture = |own: &WallpaperCollection, light| own.sun_slot(light).map(|slot| slot.picture);
    let other = SunLight::ALL.into_iter().find(|light| picture(before, *light) != picture(after, *light));
    other.or_else(|| SunLight::ALL.into_iter().find(|light| before.sun_slot(*light) != after.sun_slot(*light)))
}
