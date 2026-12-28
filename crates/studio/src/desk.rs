//! Keeps the open editor while another page covers the Studio, so Settings and back loses neither the picture nor the steps,
//! and puts what was made into the library.

use std::collections::HashMap;

use freshcoat_kit::{Dice, PhotoBaseSource, ShuffleOptions, ShuffleText, Shuffler};
use freshcoat_model::{Draft, LiveView, Unfinished, WallpaperModel};
use gpui::{App, AppContext, Context, Entity, Global};

use crate::editor::{Hand, StudioEditor};

#[derive(Clone)]
pub struct Work {
    pub editor: Entity<StudioEditor>,
    pub live: Entity<LiveView>,
}

#[derive(Default)]
struct Desk {
    work: Option<Work>,
    /// Whose work is the unfinished one that is saved.
    waiting: Option<Entity<StudioEditor>>,
    /// The notice that says so.
    said: Option<u64>,
    /// Names of dropped photos: the library only knows them by their content.
    photos: HashMap<String, String>,
}

impl Global for Desk {}

/// What lies on the desk.
pub fn work(cx: &App) -> Option<Work> {
    cx.try_global::<Desk>().and_then(|desk| desk.work.clone())
}

pub fn clear(cx: &mut App) {
    *cx.default_global::<Desk>() = Desk::default();
}

pub(crate) fn name_photo(file: String, name: String, cx: &mut App) {
    cx.default_global::<Desk>().photos.insert(file, name);
}

pub(crate) fn photo_name(file: &str, model: &WallpaperModel, cx: &App) -> Option<String> {
    let known = cx.try_global::<Desk>().and_then(|desk| desk.photos.get(file).cloned());
    let is_it = |source: &PhotoBaseSource| matches!(source, PhotoBaseSource::File(name) if name == file);
    known.or_else(|| model.photo_in_hand.as_ref().filter(|photo| is_it(&photo.photo.source)).map(|photo| photo.name.clone()))
}

/// The editor for `model.draft`: the one from before when it is still the same work, or when you open what it began with and
/// there are changes that aren't kept. Otherwise a new one, and a notice offers to keep those. Without a draft it is what
/// waits here, also from before Freshcoat was quit.
pub fn open(model: &Entity<WallpaperModel>, cx: &mut App) -> Work {
    let (own, draft) = (work(cx), model.read(cx).draft.clone());
    if let Some(own) = own.clone().filter(|own| draft.as_ref() == Some(&own.editor.read(cx).draft())) {
        return back(own, model, cx);
    }
    let has_work = |own: &Work| own.editor.read(cx).has_unsaved_work();
    let before = own.filter(has_work).or_else(|| waiting(model, cx));
    if let Some(work) = &before {
        let editor = work.editor.read(cx);
        let mine = editor.draft();
        let Some(draft) = &draft else {
            model.update(cx, |model, _| model.draft = Some(mine));
            return back(work.clone(), model, cx);
        };
        if mine == *draft {
            return back(work.clone(), model, cx);
        }
        if editor.began_with(draft) {
            model.update(cx, |model, cx| {
                model.show(format!("{}, as you left it", mine.name), cx);
                model.draft = Some(mine);
            });
            return back(work.clone(), model, cx);
        }
    }
    if let Some(old) = before.map(|work| work.editor) {
        let id = old.read(cx).saved().map(|saved| saved.id.clone());
        // Another version of the picture opens now, and keeping that one would overwrite this.
        let is_same = id.is_some() && id == draft.as_ref().and_then(|draft| draft.picture.clone());
        let loss = old.read(cx).loss();
        offer(loss, &old, is_same, model, cx);
    }
    let draft = draft.unwrap_or_else(fresh);
    let own = model.read(cx);
    let library = draft.picture.as_ref().and_then(|id| own.picture(id)).cloned();
    lay(StudioEditor::of(draft, library.as_ref()), model, cx)
}

/// It lies on the desk, and what is done to it is written down.
fn lay(editor: StudioEditor, model: &Entity<WallpaperModel>, cx: &mut App) -> Work {
    let editor = cx.new(|_| editor);
    let live = cx.new(|cx| LiveView::for_work(model, cx));
    let made = Work { editor, live };
    let own = model.downgrade();
    cx.observe(&made.editor, move |editor, cx| {
        if let Some(model) = own.upgrade() {
            note(&editor, &model, cx);
        }
    })
    .detach();
    cx.observe(model, |model, cx| {
        let is_wanted = model.read(cx).unfinished().is_some();
        let desk = cx.default_global::<Desk>();
        if let Some(thrown) = desk.waiting.take_if(|_| !is_wanted) {
            desk.work.take_if(|work| work.editor == thrown);
        }
    })
    .detach();
    cx.default_global::<Desk>().work = Some(made.clone());
    made
}

/// The notice that it waits goes: here it is.
fn back(work: Work, model: &Entity<WallpaperModel>, cx: &mut App) -> Work {
    if let Some(said) = cx.default_global::<Desk>().said.take() {
        model.update(cx, |model, cx| model.drop_notice(said, cx));
    }
    work.editor.act(cx, StudioEditor::stop_pointing);
    cx.default_global::<Desk>().work = Some(work.clone());
    work
}

/// Unfinished work of another picture, or of another day.
fn waiting(model: &Entity<WallpaperModel>, cx: &mut App) -> Option<Work> {
    let Unfinished { draft, photo_name } = model.read(cx).unfinished()?.clone();
    if let Some(editor) = cx.default_global::<Desk>().waiting.clone().filter(|own| own.read(cx).draft() == draft) {
        return Some(Work { editor, live: cx.new(|cx| LiveView::for_work(model, cx)) });
    }
    if let (Some(PhotoBaseSource::File(file)), Some(name)) = (draft.recipe.photo().map(|photo| photo.source.clone()), photo_name) {
        name_photo(file, name, cx);
    }
    let library = draft.picture.as_ref().and_then(|id| model.read(cx).picture(id)).cloned();
    let before = work(cx);
    let made = lay(StudioEditor::again(draft, library.as_ref()), model, cx);
    let desk = cx.default_global::<Desk>();
    (desk.work, desk.waiting) = (before, Some(made.editor.clone()));
    Some(made)
}

/// Called with every change. Of a drag only where the hand rests is written down.
fn note(editor: &Entity<StudioEditor>, model: &Entity<WallpaperModel>, cx: &mut App) {
    let own = editor.read(cx);
    if own.settled() != own.recipe() {
        return;
    }
    let work = own.has_unsaved_work().then(|| {
        let photo_name = match own.photo() {
            Some(PhotoBaseSource::File(file)) => photo_name(file, model.read(cx), cx),
            _ => None,
        };
        Unfinished { draft: own.draft(), photo_name }
    });
    let desk = cx.default_global::<Desk>();
    let is_mine = desk.waiting.as_ref() == Some(editor);
    if work.is_none() && !is_mine {
        return;
    }
    let other = std::mem::replace(&mut desk.waiting, work.is_some().then(|| editor.clone())).filter(|_| !is_mine);
    if let Some(other) = other.filter(|other| other.read(cx).has_unsaved_work()) {
        let text = format!("{} The Studio holds only one.", other.read(cx).loss());
        offer(text, &other, false, model, cx);
    }
    model.update(cx, |model, cx| model.set_unfinished(work, cx));
}

fn offer(text: String, old: &Entity<StudioEditor>, is_copy: bool, model: &Entity<WallpaperModel>, cx: &mut App) {
    let old = old.clone();
    model.update(cx, |model, cx| {
        let action = if is_copy { "Keep a copy" } else { "Keep it" };
        model.show_with(text, action, cx, move |model, cx| if is_copy { keep_copy(&old, model, cx) } else { keep(&old, model, cx) });
    });
}

/// A shuffled picture without words, for a Studio that was opened with nothing.
pub fn fresh() -> Draft {
    let recipe = Shuffler::recipe(&ShuffleOptions { text: ShuffleText::Off, ..Default::default() }, &mut Dice::fresh());
    let name = Shuffler::name(&recipe, None);
    Draft::new(recipe, name)
}

/// Saves the change to the library picture, or puts the new one in.
pub fn keep(editor: &Entity<StudioEditor>, model: &mut WallpaperModel, cx: &mut Context<WallpaperModel>) {
    editor.act(cx, StudioEditor::rest);
    let own = editor.read(cx);
    let (draft, saved) = (own.draft(), own.saved().cloned());
    if let Some(saved) = saved
        && let Some(mut picture) = model.picture(&saved.id).cloned()
    {
        picture.recipe = draft.recipe.clone();
        // A new name from elsewhere stays unless you gave it another one here.
        if draft.name != saved.name {
            picture.name = draft.name;
        }
        model.save_picture(&picture, cx);
        if let Some(now) = model.picture(&saved.id).filter(|now| now.recipe == draft.recipe).cloned() {
            editor.act(cx, |editor| editor.did_save(&now));
        }
        return;
    }
    let made = model.keep(&draft.recipe, Some(&draft.name), draft.collection.as_deref(), cx);
    if model.picture(&made.id).is_none() {
        return;
    }
    editor.act(cx, |editor| editor.did_save(&made));
    let into = draft.collection.and_then(|id| model.collection(&id)).filter(|into| into.pictures.contains(&made.id));
    if let Some(collection) = into.map(|into| into.name.clone()) {
        model.show(format!("Kept {} in {collection}", made.name), cx);
    }
}

/// The library picture stays as it was; you go on with the new one.
pub fn keep_copy(editor: &Entity<StudioEditor>, model: &mut WallpaperModel, cx: &mut Context<WallpaperModel>) {
    editor.act(cx, StudioEditor::rest);
    let draft = editor.read(cx).draft();
    let made = model.keep(&draft.recipe, Some(&draft.name), draft.collection.as_deref(), cx);
    if model.picture(&made.id).is_some() {
        editor.act(cx, |editor| editor.did_save(&made));
        let into = draft.collection.and_then(|id| model.collection(&id));
        if into.is_none_or(|into| into.pictures.contains(&made.id)) {
            model.show(format!("Kept as {}", made.name), cx);
        }
    }
}

/// Leaving for good keeps the work for the next time when there is something to lose, and says so. Under another page
/// (Settings) it stays as it is.
pub fn leave(editor: &Entity<StudioEditor>, model: &Entity<WallpaperModel>, is_covered: bool, cx: &mut App) {
    editor.act(cx, StudioEditor::rest);
    note(editor, model, cx);
    let own = editor.read(cx);
    let (draft, loss, has_work) = (own.draft(), own.loss(), own.has_unsaved_work());
    let editor = editor.clone();
    let said = model.update(cx, |model, cx| {
        model.draft = (is_covered || has_work).then_some(draft);
        if is_covered || !has_work {
            return None;
        }
        let waits = if model.save_unfinished() { "It waits in the Studio." } else { "It can't be saved, so it is gone when you quit." };
        model.show_with(format!("{loss} {waits}"), "Keep it", cx, move |model, cx| {
            keep(&editor, model, cx);
            if !editor.read(cx).has_unsaved_work() {
                model.draft = None;
            }
        });
        model.notice().map(|notice| notice.id)
    });
    if said.is_some() {
        cx.default_global::<Desk>().said = said;
    }
}
