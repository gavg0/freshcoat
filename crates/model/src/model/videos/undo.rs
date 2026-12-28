//! Taking own videos back out: the ones just brought in, and the loops an import brought.

use std::{fs, time::Duration};

use freshcoat_kit::{PhotoBaseSource, Picture};
use gpui::Context;

use super::{hash_in, hash_of};
use crate::WallpaperModel;

/// How long after an import the originals of videos it brought the loops for are kept. Its Undo is gone long before.
pub(super) const UNDO: Duration = Duration::from_secs(30);

impl WallpaperModel {
    /// Until `import_ended`, and a while longer, a loop that comes along can go again: the originals stay.
    pub(in crate::model) fn import_began(&mut self) {
        self.videos.imports += 1;
    }

    pub(in crate::model) fn is_importing(&self) -> bool {
        self.videos.imports > 0
    }

    pub(in crate::model) fn import_ended(&mut self, cx: &mut Context<Self>) {
        self.videos.imports -= 1;
        self.videos.undo = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(UNDO).await;
            this.update(cx, |model, cx| {
                model.videos.undo = None;
                model.go_on_with_videos(cx);
            })
            .ok();
        }));
    }

    /// Undo of bringing them in: nothing else shows these photos, so their videos go at once. The photos follow with the others
    /// nobody uses.
    pub(in crate::model) fn forget_videos_of(&mut self, pictures: &[Picture], cx: &mut Context<Self>) {
        let unused = self.unused_photos(pictures);
        self.videos.aside.retain(|job| !unused.iter().any(|name| name.split('.').next() == Some(&job.hash)));
        self.take_off_videos(&unused, cx);
    }

    /// Undo of an import. `videos` are the photos whose loop came with it. All in one go: what was being made before is in the
    /// queue again after it, and a second round would take it for something the import brought.
    pub(in crate::model) fn forget_import(&mut self, pictures: &[Picture], videos: &[String], cx: &mut Context<Self>) {
        let mut photos = self.unused_photos(pictures);
        photos.extend(videos.iter().cloned());
        self.take_off_videos(&photos, cx);
    }

    /// The photos of these pictures that nothing else shows. The one on the open wall isn't kept yet and is wanted all the same.
    fn unused_photos(&mut self, pictures: &[Picture]) -> Vec<String> {
        let wall = self.photo_in_hand.as_ref().and_then(|photo| hash_of(&photo.photo.source)).map(str::to_owned);
        let mut unused = Vec::new();
        for source in pictures.iter().filter_map(|picture| Some(&picture.recipe.photo()?.source)) {
            let (PhotoBaseSource::File(name), Some(hash)) = (source, hash_of(source)) else { continue };
            if wall.as_deref() == Some(hash) {
                continue;
            }
            self.videos.in_hand.remove(hash);
            if !self.needs_video(hash) && !self.may_need_video(hash, pictures) {
                unused.push(name.clone());
            }
        }
        unused
    }

    /// Whether something else than `pictures` could come back and show the photo of this name.
    fn may_need_video(&self, hash: &str, pictures: &[Picture]) -> bool {
        let deleted = self.deleted.pictures.values().filter(|own| own.can_come_back(self.now)).map(|own| &own.recipe);
        deleted.chain(self.history.recipes_without(pictures)).any(|recipe| hash_in(recipe) == Some(hash))
    }

    /// The photos of these names stand still from now on.
    fn take_off_videos(&mut self, photos: &[String], cx: &mut Context<Self>) {
        let is_one = |hash: &str| photos.iter().any(|name| name.split('.').next() == Some(hash));
        if self.videos.running.as_ref().is_some_and(|running| is_one(&running.hash)) {
            self.interrupt_video();
        }
        if self.videos.queue.iter().any(|job| is_one(&job.hash)) || self.videos.loops.keys().any(|hash| is_one(hash)) {
            // Done again it would only be a photo.
            self.history.ends_here();
        }
        self.videos.queue.retain(|job| !is_one(&job.hash));
        self.videos.done.retain(|(hash, _)| !is_one(hash));
        self.later.retain(|news| news.about.is_empty() || !news.about.iter().all(|hash| is_one(hash)));
        let had_loop = self.videos.loops.keys().any(|hash| is_one(hash));
        // Of one that was being made before an import only the loop goes.
        let is_aside = |name: &&String| self.videos.aside.iter().any(|job| name.split('.').next() == Some(&job.hash));
        let (aside, others): (Vec<&String>, Vec<&String>) = photos.iter().partition(is_aside);
        for file in aside.into_iter().filter_map(|name| self.folder.video_of(&PhotoBaseSource::File(name.clone()))) {
            let _ = fs::remove_file(file);
        }
        self.folder.forget_videos(others);
        if had_loop {
            self.read_videos();
            self.driver.changed();
            cx.notify();
        }
        self.go_on_with_videos(cx);
    }
}
