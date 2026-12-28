//! Shapes and effects from the library's `Shapes` folder. A file that is saved is tried in the background, and when it works it
//! is there everywhere an included one is. Until then, and when it doesn't, the version before stays.

mod lack;
mod last;
mod rest;
mod waiting;

use std::{
    any::Any,
    collections::{BTreeMap, HashMap, HashSet},
    time::Duration,
};

use freshcoat_desktop::{FolderWatcher, reveal};
use freshcoat_kit::{
    KeptShape, Mistake, Own, OwnFile, Tray, WaitingShape,
    own::{skeleton, stamp},
};
use freshcoat_render::{Cancel, Tried, try_shape};
use gpui::{Context, Task};

use super::{WallpaperModel, history::Part};

pub use lack::Lack;

#[derive(Default)]
pub(super) struct Shapes {
    /// Those this library has. Others in this process are from somebody else.
    here: HashSet<Own>,
    /// What stood in the files that were looked at last, by name.
    looked: HashMap<String, u64>,
    mistakes: BTreeMap<String, Vec<Mistake>>,
    /// The notice about one of them, and whose it is.
    said: Option<(String, u64)>,
    looking: Option<Task<()>>,
    /// Something changed while it was looking.
    is_behind: bool,
    /// The first look has nothing to tell: nobody did anything just now.
    has_looked: bool,
    /// Counts up whenever one of them comes, goes or looks otherwise.
    changes: usize,
    watching: Option<Box<dyn Any>>,
    soon: Option<Task<()>>,
    last: last::Last,
    /// Came with somebody else's pictures and aren't used.
    waiting: HashMap<Own, WaitingShape>,
}

/// Editors empty a file before they write it.
const PAUSE: Duration = Duration::from_millis(180);

/// A file and what came of trying it.
struct Done {
    id: String,
    text: String,
    tried: Tried,
    file: Option<OwnFile>,
}

/// Off the main thread: it takes a moment, and up to some seconds for one that doesn't work.
fn try_it(id: String, text: String, model: &Tools, cancel: &Cancel) -> Done {
    let mut tried = try_shape(&id, &text, cancel);
    let mut file = tried.works().then(|| OwnFile::read(&id, &text).ok()).flatten();
    if let Some(ready) = &mut file {
        *ready = tried.allow(ready.clone());
        // No window has to wait for its shaders then.
        if let Err(error) = model.renderer.prepare_file(ready) {
            tried.mistakes.push(Mistake::whole(error.to_string()));
            file = None;
        }
    }
    Done { id, text, tried, file }
}

#[derive(Clone)]
struct Tools {
    renderer: std::sync::Arc<freshcoat_render::WallpaperRenderer>,
}

impl WallpaperModel {
    fn tools(&self) -> Tools {
        Tools { renderer: self.cache().renderer.clone() }
    }

    /// Before anything is drawn: what worked last time is there at once.
    pub(super) fn recall_shapes(&mut self, cx: &mut Context<Self>) {
        let (here, gone) = self.folder.kept_shapes_here();
        gone.into_iter().for_each(|(own, stamp)| own.was(stamp));
        self.read_waiting_shapes();
        self.listen_for_rest(cx);
        let renderer = self.cache().renderer.clone();
        for file in here {
            let ready = file.clone();
            self.shapes.looked.insert(file.own.id().to_owned(), file.stamp);
            self.shapes.here.insert(Own::put(file));
            let renderer = renderer.clone();
            cx.background_executor().spawn(async move { renderer.prepare_file(&ready).ok() }).detach();
        }
    }

    /// The folder or a file in it changed.
    pub(super) fn shapes_stirred(&mut self, cx: &mut Context<Self>) {
        self.shapes.soon = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PAUSE).await;
            this.update(cx, |model, cx| {
                model.shapes.soon = None;
                model.look_at_shapes(cx);
            })
            .ok();
        }));
    }

    /// Reads the folder and tries what is new in it.
    pub fn look_at_shapes(&mut self, cx: &mut Context<Self>) {
        if self.is_on_trial {
            return;
        }
        if self.shapes.looking.is_some() {
            self.shapes.is_behind = true;
            return;
        }
        let (folder, tools) = (self.folder.clone(), self.tools());
        self.shapes.looking = Some(cx.spawn(async move |this, cx| {
            loop {
                let read = folder.clone();
                let files = cx.background_executor().spawn(async move { read.shape_files() }).await;
                let Ok((new, gone)) = this.update(cx, |model, cx| model.sort_shapes(files, cx)) else { return };
                if !gone.is_empty() {
                    // While they can still be drawn.
                    let Ok(kept) = this.update(cx, |model, cx| model.draw_last(cx)) else { return };
                    kept.await;
                    if this.update(cx, |model, cx| model.shapes_went(&gone, cx)).is_err() {
                        return;
                    }
                }
                for (id, text) in new {
                    let tools = tools.clone();
                    let done = cx.background_executor().spawn(async move { try_it(id, text, &tools, &Cancel::new()) }).await;
                    if this.update(cx, |model, cx| model.shape_was_tried(done, cx)).is_err() {
                        return;
                    }
                }
                let Ok(is_behind) = this.update(cx, |model, _| std::mem::take(&mut model.shapes.is_behind)) else { return };
                if !is_behind {
                    break;
                }
            }
            this.update(cx, |model, cx| {
                model.shapes.has_looked = true;
                model.shapes.looking = None;
                model.keep_last(cx);
            })
            .ok();
        }));
    }

    /// What nobody has tried yet, and those whose file went away.
    fn sort_shapes(&mut self, files: Vec<freshcoat_kit::ShapeFile>, cx: &mut Context<Self>) -> (Vec<(String, String)>, Vec<Own>) {
        let gone: Vec<Own> = self.shapes.here.iter().copied().filter(|own| files.iter().all(|file| file.id != own.id())).collect();
        self.shapes.mistakes.retain(|id, _| files.iter().any(|file| file.id == *id));
        self.shapes.looked.retain(|id, _| files.iter().any(|file| file.id == *id));
        self.watch_shapes(&files, cx);
        self.take_back_what_was_said(cx);
        let mut new = Vec::new();
        for file in files {
            match file.text {
                Err(mistake) => self.say_mistakes(&file.id, vec![mistake], cx),
                Ok(text) if self.shapes.looked.get(&file.id) == Some(&stamp(&text)) => {}
                Ok(text) if self.still_rests(&file.id, &text, cx) => {}
                Ok(text) => new.push((file.id, text)),
            }
        }
        (new, gone)
    }

    /// The notice about a mistake that isn't there any more.
    fn take_back_what_was_said(&mut self, cx: &mut Context<Self>) {
        if let Some((_, notice)) = self.shapes.said.take_if(|(id, _)| !self.shapes.mistakes.contains_key(id)) {
            self.drop_notice(notice, cx);
        }
    }

    fn watch_shapes(&mut self, files: &[freshcoat_kit::ShapeFile], cx: &mut Context<Self>) {
        if self.fixed_now.is_some() && !freshcoat_ui::lab::is_driven() {
            return;
        }
        let paths: Vec<_> = files.iter().map(|file| self.folder.shape_file(&file.id)).collect();
        let (tell, heard) = async_channel::bounded(1);
        let watcher = FolderWatcher::files(&paths, move || _ = tell.try_send(()));
        let listen = cx.spawn(async move |this, cx| {
            while heard.recv().await.is_ok() {
                if this.update(cx, Self::shapes_stirred).is_err() {
                    return;
                }
            }
        });
        self.shapes.watching = Some(Box::new((watcher, listen)));
    }

    fn shape_was_tried(&mut self, done: Done, cx: &mut Context<Self>) {
        self.shapes.looked.insert(done.id.clone(), stamp(&done.text));
        let Some(file) = done.file else { return self.say_mistakes(&done.id, done.tried.mistakes, cx) };
        let (had_mistakes, was_here) = (self.shapes.mistakes.contains_key(&done.id), file.own.is_here());
        let is_back = !was_here && file.own.stamp() != 0;
        let title = file.title;
        self.take_shape(file, cx);
        if !self.shapes.has_looked {
            return;
        }
        if is_back {
            self.show(format!("{title} is back"), cx);
        } else if !was_here {
            self.show(format!("{title} is there now, in the Studio and in Shuffle"), cx);
        } else if had_mistakes {
            self.show(format!("{title} works again"), cx);
        }
    }

    /// From now on it is what this file says, everywhere.
    fn take_shape(&mut self, file: OwnFile, cx: &mut Context<Self>) {
        let id = file.own.id();
        // Without it the next start tries it once more.
        let _ = self.folder.keep_shape(id, &KeptShape::of(&file));
        self.shapes.mistakes.remove(id);
        self.take_back_what_was_said(cx);
        self.shapes.looked.insert(id.to_owned(), file.stamp);
        self.shapes.here.insert(Own::put(file));
        self.shapes_changed(cx);
    }

    fn say_mistakes(&mut self, id: &str, mistakes: Vec<Mistake>, cx: &mut Context<Self>) {
        if self.shapes.mistakes.get(id) == Some(&mistakes) {
            return;
        }
        let first = mistakes.first().map(ToString::to_string).unwrap_or_default();
        self.shapes.mistakes.insert(id.to_owned(), mistakes);
        if self.shapes.has_looked {
            let stays = if Own::checked(id).is_some_and(Own::is_here) { " The version before stays." } else { "" };
            let file = self.folder.shape_file(id);
            let text = format!("{id}.metal: {}.{stays}", first.trim_end_matches('.'));
            self.show_problem_with(text, "Show in Finder", cx, move |_, _| reveal(std::slice::from_ref(&file)));
            self.shapes.said = Some((id.to_owned(), self.notices));
        }
        cx.notify();
    }

    fn shapes_went(&mut self, gone: &[Own], cx: &mut Context<Self>) {
        for own in gone {
            own.take_away();
            self.shapes.here.remove(own);
        }
        self.shapes_changed(cx);
        let users = |own: &Own| self.pictures.values().filter(|picture| picture.recipe.own().any(|used| used == *own)).count();
        let Some((own, users)) = gone.iter().map(|own| (*own, users(own))).max_by_key(|(_, users)| *users).filter(|(_, users)| *users > 0)
        else {
            return;
        };
        let text = format!(
            "{} is gone from the Shapes folder. {users} {} as it looked last",
            own.title(),
            if users == 1 { "picture stays" } else { "pictures stay" }
        );
        self.show_with(text, "Put it back", cx, move |model, cx| {
            if let Some(kept) = model.folder.kept_shape(own.id()) {
                model.turn_shape(own.id(), Some(&kept), cx);
            }
        });
    }

    /// Pictures with one of them are drawn again, wherever they are.
    fn shapes_changed(&mut self, cx: &mut Context<Self>) {
        self.photo_arrivals += 1;
        self.shapes.changes += 1;
        self.recall(cx);
        self.measure(cx);
        self.driver.changed();
        self.keep_last(cx);
        cx.notify();
    }

    pub fn shape_changes(&self) -> usize {
        self.shapes.changes
    }

    /// What is wrong with the files in the folder, by their names.
    pub fn shape_mistakes(&self) -> &BTreeMap<String, Vec<Mistake>> {
        &self.shapes.mistakes
    }

    /// Whether nothing in the folder waits to be tried.
    pub fn knows_shapes(&self) -> bool {
        self.shapes.has_looked && self.shapes.looking.is_none() && self.shapes.soon.is_none()
    }

    /// Tries a text without keeping anything.
    pub fn check_shape(&self, id: &str, text: String, cancel: &Cancel, cx: &Context<Self>) -> Task<Tried> {
        let (id, cancel) = (id.to_owned(), cancel.clone());
        cx.background_executor().spawn(async move { try_shape(&id, &text, &cancel) })
    }

    /// A new file for one of the Studio's trays that works already, for somebody who wants to write one.
    pub fn begin_shape(&mut self, tray: Tray, cx: &mut Context<Self>) -> Task<Option<Own>> {
        let title = Self::free(if tray == Tray::Shape { "My Shape" } else { "My Effect" }, Own::all().iter().map(|file| file.title));
        let written = self.save_shape(None, skeleton(tray, &title), cx);
        cx.spawn(async move |this, cx| {
            let (own, tried) = written.await;
            this.update(cx, |model, cx| match (own, tried.mistakes.first()) {
                (Some(_), _) => model.show_step(format!("{title} is a file now. Change it and save, and the picture follows"), cx),
                (None, why) => {
                    model.show_problem(format!("There is no new file. {}", why.map(ToString::to_string).unwrap_or_default()), cx)
                }
            })
            .ok();
            own
        })
    }

    /// Shows its file in Finder.
    pub fn reveal_shape(&self, own: Own) {
        // A lab opens nothing.
        if !freshcoat_ui::lab::is_driven() {
            reveal(&[self.folder.shape_file(own.id())]);
        }
    }

    /// Writes a shape file that works, and it is there. One that doesn't isn't written, and the answer says why. Without an id it
    /// gets a new one after its title. Undo takes it out again or brings the version before back.
    pub fn save_shape(&mut self, id: Option<String>, text: String, cx: &mut Context<Self>) -> Task<(Option<Own>, Tried)> {
        self.save_shape_by(None, id, text, &Cancel::new(), cx)
    }

    /// The same for an agent of this name. Cancelled before it is through, nothing is written.
    pub fn save_shape_by(
        &mut self,
        agent: Option<String>,
        id: Option<String>,
        text: String,
        cancel: &Cancel,
        cx: &mut Context<Self>,
    ) -> Task<(Option<Own>, Tried)> {
        let title = text.lines().find_map(|line| line.trim_start_matches('/').trim().split_once(':')).map_or("", |(_, title)| title.trim());
        let id = id.unwrap_or_else(|| self.folder.free_shape_id(title));
        let tools = self.tools();
        let (cancel, stops) = (cancel.clone(), cancel.clone());
        let tried = cx.background_executor().spawn(async move { try_it(id, text, &tools, &stops) });
        let (tell, answer) = async_channel::bounded(1);
        cx.spawn(async move |this, cx| {
            let done = tried.await;
            if cancel.is_cancelled() {
                return;
            }
            this.update(cx, |model, cx| {
                let written = match agent {
                    Some(who) => model.as_agent(&who, cx, |model, cx| model.write_shape(done, cx)),
                    None => model.write_shape(done, cx),
                };
                tell.try_send(written).ok();
            })
            .ok();
        })
        .detach();
        cx.background_executor().spawn(async move { answer.recv().await.unwrap_or_default() })
    }

    fn write_shape(&mut self, done: Done, cx: &mut Context<Self>) -> (Option<Own>, Tried) {
        let Done { id, text, mut tried, file } = done;
        let Some(file) = file else { return (None, tried) };
        let (own, before, after) = (file.own, self.shape_now(&id), KeptShape::of(&file));
        let is_agent = self.is_agent();
        let is_mine = |before: &KeptShape| !self.folder.kept_shape(&id).is_some_and(|kept| kept.by_agent && kept.text == before.text);
        let mine = before.as_ref().filter(|before| is_agent && before.text != text && is_mine(before));
        let saved = mine.map_or(Ok(()), |before| self.folder.save_shape_before(&id, &before.text));
        if let Err(error) = saved.and_then(|()| self.folder.save_shape(&id, &text)) {
            tried.mistakes.push(Mistake::whole(format!("It couldn't be saved: {error}")));
            return (None, tried);
        }
        self.take_shape(file, cx);
        if is_agent {
            let _ = self.folder.keep_shape(&id, &after.clone().by_agent());
        }
        self.note(Part::Shape { id, before, after: Some(after) }, cx);
        (Some(own), tried)
    }

    /// What stands in the file now.
    pub fn shape_text(&self, id: &str) -> Option<String> {
        self.folder.shape_files().into_iter().find(|file| file.id == id)?.text.ok()
    }

    /// The same with what it may cost.
    pub(super) fn shape_now(&self, id: &str) -> Option<KeptShape> {
        let text = self.shape_text(id)?;
        let known = Own::checked(id).and_then(Own::file).filter(|file| file.text == text);
        Some(known.map_or_else(|| KeptShape::untried(text), |file| KeptShape::of(&file)))
    }

    /// The way back for a file: another text, or none. False when it couldn't be written. That was said.
    pub(super) fn turn_shape(&mut self, id: &str, to: Option<&KeptShape>, cx: &mut Context<Self>) -> bool {
        let done = match to {
            Some(kept) => self.folder.save_shape(id, &kept.text),
            None => self.folder.remove_shape(id),
        };
        if let Err(error) = done {
            self.show_problem(format!("{id}.metal couldn't be changed: {error}"), cx);
            return false;
        }
        let Some(own) = Own::checked(id) else { return true };
        match to.map(|kept| kept.file(id)) {
            None => {
                own.take_away();
                self.shapes.here.remove(&own);
                self.shapes.looked.remove(id);
                self.shapes_changed(cx);
            }
            Some(Some(file)) => self.take_shape(file, cx),
            Some(None) => self.look_at_shapes(cx),
        }
        true
    }
}
