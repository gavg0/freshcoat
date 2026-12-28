//! One that takes the graphics chip far longer than it did when it was tried is put aside, until somebody changes its file.

use freshcoat_kit::{Mistake, Own, own::stamp};
use gpui::Context;

use super::super::WallpaperModel;

const WHY: &str = "It suddenly took the graphics chip far too long, so it isn't used any more. Make it simpler and save it";

impl WallpaperModel {
    /// The drawing tells it from any thread.
    pub(super) fn listen_for_rest(&mut self, cx: &mut Context<Self>) {
        let (tell, heard) = async_channel::unbounded();
        Own::when_one_rests(move |own| tell.try_send(own).is_ok());
        cx.spawn(async move |this, cx| {
            while let Ok(own) = heard.recv().await {
                if this.update(cx, |model, cx| model.shape_rests(own, cx)).is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    fn shape_rests(&mut self, own: Own, cx: &mut Context<Self>) {
        if !self.shapes.here.remove(&own) {
            return;
        }
        let why = Mistake::whole(WHY);
        // Without it the next start would find nothing wrong with it.
        if let Some(kept) = self.folder.kept_shape(own.id()) {
            let _ = self.folder.keep_shape(own.id(), &kept.put_aside(why.clone()));
        }
        self.say_mistakes(own.id(), vec![why], cx);
        self.shapes_changed(cx);
    }

    /// Whether this text was put aside before.
    pub(super) fn still_rests(&mut self, id: &str, text: &str, cx: &mut Context<Self>) -> bool {
        let kept = Own::checked(id).and_then(|_| self.folder.kept_shape(id));
        let Some(why) = kept.and_then(|kept| kept.rests(text).cloned()) else { return false };
        self.shapes.looked.insert(id.to_owned(), stamp(text));
        self.say_mistakes(id, vec![why], cx);
        true
    }
}
