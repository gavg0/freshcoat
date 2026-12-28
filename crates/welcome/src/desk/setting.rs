//! Set and Undo: what was there before comes back exactly.

use freshcoat_kit::{CollectionID, Running, Showing};
use freshcoat_model::{Before, WallpaperModel};
use gpui::Context;

/// A collection that was set here.
struct Done {
    set: CollectionID,
    /// The main display of that moment.
    on: String,
    before: Before,
}

#[derive(Default)]
pub struct Setting {
    done: Vec<Done>,
    /// The problem that was said already.
    told: Option<String>,
    /// The notice that something couldn't be saved. It goes once it could.
    refused: Option<u64>,
}

fn shows(running: Option<&Running>, collection: &str) -> bool {
    running.is_some_and(|running| matches!(&running.showing, Showing::Collection(id) if id == collection))
}

/// Whether the desktop shows it, on every display or on the main one while each has its own.
pub fn is_on(model: &WallpaperModel, collection: &str) -> bool {
    shows(model.running(None), collection)
}

impl Setting {
    pub fn set(&mut self, collection: &str, model: &mut WallpaperModel, cx: &mut Context<WallpaperModel>) {
        if is_on(model, collection) {
            return;
        }
        let before = model.before();
        model.set_home(Showing::Collection(collection.to_owned()), cx);
        // It says itself why it couldn't.
        let is_set = is_on(model, collection);
        if is_set {
            self.done.push(Done { set: collection.to_owned(), on: model.main_display().id, before });
            self.told = None;
        }
        self.note(is_set, model, cx);
    }

    pub fn can_undo(&self, collection: &str, model: &WallpaperModel) -> bool {
        // On its own display when each has one, and another one may be the main one by now.
        let is_here = |done: &Done| !model.state().separate || done.on == model.main_display().id;
        self.done.last().is_some_and(|done| done.set == collection && is_here(done)) && is_on(model, collection)
    }

    /// What Undo would take back now.
    pub fn undoes(&self, model: &WallpaperModel) -> Option<CollectionID> {
        self.done.last().map(|done| done.set.clone()).filter(|set| self.can_undo(set, model))
    }

    pub fn undo(&mut self, model: &mut WallpaperModel, cx: &mut Context<WallpaperModel>) {
        if self.undoes(model).is_none() {
            return;
        }
        let Some(done) = self.done.pop() else { return };
        let is_back = model.bring_back(&done.before, cx);
        if !is_back {
            self.done.push(done);
        }
        self.note(is_back, model, cx);
    }

    fn note(&mut self, is_saved: bool, model: &mut WallpaperModel, cx: &mut Context<WallpaperModel>) {
        let said = model.notice().map(|notice| notice.id);
        let refused = std::mem::replace(&mut self.refused, said.filter(|_| !is_saved));
        if is_saved && refused.is_some() && refused == said {
            model.dismiss_notice(cx);
        }
    }

    /// Why the desktop doesn't follow although it was set here, once for each reason. Asked after every change, so it is also
    /// where it learns that something else was set meanwhile, which isn't undone from here.
    pub fn problem(&mut self, collection: &str, model: &WallpaperModel) -> Option<String> {
        if self.done.last().is_some_and(|done| !shows(model.state().running(&done.on), &done.set)) {
            self.done.clear();
        }
        if !self.can_undo(collection, model) {
            return None;
        }
        let main = model.main_display().id;
        let problem = model.status().and_then(|status| status.displays.get(&main)?.problem.clone())?;
        (self.told.as_ref() != Some(&problem)).then(|| {
            self.told = Some(problem.clone());
            problem
        })
    }
}
