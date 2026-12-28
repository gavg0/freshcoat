use std::time::{Duration, Instant};

use freshcoat_kit::{CollectionID, Layer, PhotoBaseSource, Picture, PictureID, Recipe, TextBlock};
use freshcoat_model::{Draft, TryThis};
use gpui::{App, Context, Entity, Task};
use uuid::Uuid;

use crate::options::StudioOption;

mod steps;

use steps::{Run, Step};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Selection {
    Base,
    Layer(Uuid),
}

/// The library picture this is, as it is on disk.
#[derive(Clone, Debug, PartialEq)]
pub struct Saved {
    pub id: PictureID,
    pub recipe: Recipe,
    pub name: String,
}

/// What the Studio works on: the recipe, what is selected, what is only pointed at, and every step back.
///
/// Its methods know nothing of the screen. A page changes it with [`Hand::act`], which also draws and keeps `settled` going.
pub struct StudioEditor {
    recipe: Recipe,
    name: String,
    selection: Selection,
    /// The option under the pointer. The picture shows it, nothing is changed yet.
    ghost: Option<StudioOption>,
    /// The recipe once the hand rests: small pictures follow this one, so they aren't drawn for every step of a drag.
    settled: Recipe,
    saved: Option<Saved>,
    /// The collection a new picture goes into.
    pub collection: Option<CollectionID>,
    /// How it looked when the Studio opened.
    opened: Step,
    /// It was work already when the Studio opened: from before Freshcoat was quit.
    is_older: bool,
    past: Vec<Step>,
    future: Vec<Step>,
    /// The drag or the typing that is one step so far.
    run: Option<Run>,
    /// How many there were.
    runs: usize,
    /// The drag was let go with Escape, and what it still says isn't heard.
    is_deaf: bool,
    /// The text's size when you began to type.
    size_before: Option<f32>,
    /// When something was changed last.
    changed: Option<Instant>,
    resting: Option<Task<()>>,
    leaving: Option<Task<()>>,
}

impl StudioEditor {
    pub const REST: Duration = Duration::from_millis(150);
    /// Crossing the gap to the next tile doesn't flash the old picture.
    const GRACE: Duration = Duration::from_millis(90);
    pub const LIMIT: usize = 200;

    pub fn new(recipe: Recipe, name: impl Into<String>, saved: Option<Saved>, collection: Option<CollectionID>) -> Self {
        let name = name.into();
        let selection = recipe.layers.last().map_or(Selection::Base, |layer| Selection::Layer(layer.id));
        Self {
            settled: recipe.clone(),
            opened: Step { recipe: recipe.clone(), name: name.clone(), selection },
            is_older: false,
            recipe,
            name,
            selection,
            ghost: None,
            saved,
            collection,
            past: Vec::new(),
            future: Vec::new(),
            run: None,
            runs: 0,
            is_deaf: false,
            size_before: None,
            changed: None,
            resting: None,
            leaving: None,
        }
    }

    /// `library` is the picture the draft changes.
    pub fn of(draft: Draft, library: Option<&Picture>) -> Self {
        let saved = library.map(|picture| Saved { id: picture.id.clone(), recipe: picture.recipe.clone(), name: picture.name.clone() });
        Self::new(draft.recipe, draft.name, saved, draft.collection)
    }

    /// Unfinished work from another day.
    pub fn again(draft: Draft, library: Option<&Picture>) -> Self {
        Self { is_older: true, ..Self::of(draft, library) }
    }

    pub fn draft(&self) -> Draft {
        Draft {
            recipe: self.recipe.clone(),
            name: self.name.clone(),
            picture: self.saved.as_ref().map(|saved| saved.id.clone()),
            collection: self.collection.clone(),
        }
    }

    // Reading

    pub fn recipe(&self) -> &Recipe {
        &self.recipe
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn selection(&self) -> Selection {
        self.selection
    }

    pub fn ghost(&self) -> Option<&StudioOption> {
        self.ghost.as_ref()
    }

    pub fn settled(&self) -> &Recipe {
        &self.settled
    }

    pub fn saved(&self) -> Option<&Saved> {
        self.saved.as_ref()
    }

    /// What the big picture shows.
    pub fn shown(&self) -> &Recipe {
        self.ghost.as_ref().map_or(&self.recipe, |ghost| &ghost.recipe)
    }

    pub fn layer(&self) -> Option<&Layer> {
        self.layer_of(self.selection)
    }

    pub fn layer_of(&self, selection: Selection) -> Option<&Layer> {
        let Selection::Layer(id) = selection else { return None };
        self.recipe.layers.iter().find(|layer| layer.id == id)
    }

    pub fn text(&self) -> Option<&TextBlock> {
        self.layer().and_then(|layer| layer.text.as_ref())
    }

    /// The selected words, unless their layer is hidden: what can be moved and written on the picture.
    pub fn text_on_picture(&self) -> Option<&TextBlock> {
        self.layer().filter(|layer| layer.is_on).and_then(|layer| layer.text.as_ref())
    }

    pub fn is_text(&self) -> bool {
        self.text().is_some()
    }

    pub fn photo(&self) -> Option<&PhotoBaseSource> {
        self.recipe.photo().map(|photo| &photo.source)
    }

    pub fn is_moving(&self) -> bool {
        self.run.is_some()
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty() || self.run.as_ref().is_some_and(|run| run.before != self.step())
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    pub fn changed_at(&self) -> Option<Instant> {
        self.changed
    }

    /// Something here is not in the library.
    pub fn is_unsaved(&self) -> bool {
        self.saved.as_ref().is_none_or(|saved| saved.recipe != self.recipe || saved.name != self.name)
    }

    /// Under its name. It only counts as the library's picture while nothing is changed.
    pub fn to_try(&self) -> TryThis {
        let picture = self.saved.as_ref().filter(|_| !self.is_unsaved()).map(|saved| saved.id.clone());
        TryThis { picture, ..TryThis::new(self.recipe.clone(), &self.name) }
    }

    /// You did something here, and leaving would lose it.
    pub fn has_unsaved_work(&self) -> bool {
        let is_changed = self.is_older || self.recipe != self.opened.recipe || self.name != self.opened.name;
        self.is_unsaved() && (self.saved.is_some() || is_changed)
    }

    /// The start of the notice about that.
    pub fn loss(&self) -> String {
        match self.saved {
            None => format!("{} isn't in the library yet.", self.name),
            Some(_) => format!("What you changed on {} isn't in the library yet.", self.name),
        }
    }

    /// Whether this began with that draft: with the same library picture, or the same new one. Not when the library has
    /// another version of it by now.
    pub fn began_with(&self, draft: &Draft) -> bool {
        if let Some(saved) = &self.saved {
            return draft.picture.as_ref() == Some(&saved.id) && draft.recipe == saved.recipe && draft.name == saved.name;
        }
        draft.picture.is_none()
            && draft.collection == self.collection
            && draft.recipe == self.opened.recipe
            && draft.name == self.opened.name
    }

    // Changing

    pub fn rename(&mut self, text: &str) {
        let clean: String = text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(60).collect();
        if !clean.is_empty() {
            self.commit(None, |own| own.name = clean);
        }
    }

    pub fn change_layer(&mut self, id: Uuid, key: Option<&str>, edit: impl FnOnce(&mut Layer)) {
        self.commit(key, |own| {
            if let Some(layer) = own.recipe.layers.iter_mut().find(|layer| layer.id == id) {
                edit(layer);
            }
        });
    }

    /// Changes the selected text layer.
    pub fn change_text(&mut self, key: Option<&str>, edit: impl FnOnce(&mut TextBlock)) {
        let Selection::Layer(id) = self.selection else { return };
        self.change_layer(id, key, |layer| {
            if let Some(block) = &mut layer.text {
                edit(block);
            }
        });
    }

    /// New words in a text layer. They get smaller when they would no longer fit, and grow back while you delete.
    pub fn write(&mut self, words: &str, id: Uuid) {
        let key = format!("words.{id}");
        if self.run.as_ref().is_none_or(|run| run.key != key) {
            self.rest();
            // Words that were set larger than the layout allows stay that way.
            let block = self.layer_of(Selection::Layer(id)).and_then(|layer| layer.text.as_ref());
            self.size_before = block.filter(|block| block.fitted().size >= block.size * 0.99).map(|block| block.size);
        }
        let size = self.size_before;
        self.change_layer(id, Some(&key), |layer| {
            if let Some(block) = &mut layer.text {
                words.clone_into(&mut block.words);
                if let Some(size) = size {
                    block.size = size;
                    *block = block.fitted();
                }
            }
        });
    }

    // Layers

    pub fn select(&mut self, next: Selection) {
        if next == self.selection {
            return;
        }
        self.rest();
        self.selection = if self.layer_of(next).is_none() { Selection::Base } else { next };
        self.ghost = None;
    }

    pub fn toggle(&mut self, id: Uuid) {
        self.change_layer(id, None, |layer| layer.is_on = !layer.is_on);
    }

    /// Takes a layer out and selects what was under it.
    pub fn delete(&mut self, id: Uuid) {
        let Some(index) = self.recipe.layers.iter().position(|layer| layer.id == id) else { return };
        let was_selected = self.selection == Selection::Layer(id);
        self.commit(None, |own| {
            own.recipe.layers.remove(index);
            if was_selected {
                let under = index.checked_sub(1).map(|under| own.recipe.layers[under].id);
                own.selection = under.map_or(Selection::Base, Selection::Layer);
            }
        });
    }

    pub fn duplicate(&mut self, id: Uuid) {
        let Some(index) = self.recipe.layers.iter().position(|layer| layer.id == id) else { return };
        let copy = Layer { id: Uuid::new_v4(), ..self.recipe.layers[index].clone() };
        self.commit(None, |own| {
            own.selection = Selection::Layer(copy.id);
            own.recipe.layers.insert(index + 1, copy);
        });
    }

    /// Moves a layer to a row of the stack as you see it: 0 is the top. The whole drag is one step.
    pub fn move_to(&mut self, id: Uuid, row: usize) {
        self.drag(&format!("move.{id}"), |recipe| recipe.layers = Self::moved(&recipe.layers, id, row));
    }

    /// The stack shows layers from the top, the recipe keeps them from the bottom.
    pub fn moved(layers: &[Layer], id: Uuid, row: usize) -> Vec<Layer> {
        let mut copy = layers.to_vec();
        if let Some(from) = copy.iter().position(|layer| layer.id == id) {
            let layer = copy.remove(from);
            copy.insert((layers.len() - 1).saturating_sub(row), layer);
        }
        copy
    }

    /// The row a layer has in the stack.
    pub fn row(&self, id: Uuid) -> usize {
        self.recipe.layers.iter().rev().position(|layer| layer.id == id).unwrap_or(0)
    }

    // Pointing

    /// Shows an option on the picture without changing anything.
    pub fn point(&mut self, option: &StudioOption) {
        self.leaving = None;
        if self.is_moving() {
            // Words you just typed are done; a drag that is still going is not.
            if self.settled != self.recipe {
                return;
            }
            self.rest();
        }
        self.ghost = (!option.is_current).then(|| option.clone());
    }

    /// The tiles are gone, and the pointer with them.
    pub fn stop_pointing(&mut self) {
        self.leaving = None;
        self.ghost = None;
    }

    /// The click: what the pointer showed becomes the picture.
    pub fn take(&mut self, option: &StudioOption) {
        self.leaving = None;
        let (recipe, selection) = option.taken();
        self.commit(None, |own| (own.recipe, own.selection) = (recipe, selection));
    }

    // Library

    /// The picture is in the library now, exactly as it is here.
    pub fn did_save(&mut self, picture: &Picture) {
        self.saved = Some(Saved { id: picture.id.clone(), recipe: self.recipe.clone(), name: picture.name.clone() });
        self.name.clone_from(&picture.name);
    }

    /// `settled` comes after a moment without a change.
    fn follow(&mut self, cx: &mut Context<Self>) {
        self.resting = (self.settled != self.recipe).then(|| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Self::REST).await;
                this.update(cx, |own, cx| {
                    own.settled = own.recipe.clone();
                    cx.notify();
                })
                .ok();
            })
        });
    }
}

/// How a page works on the editor.
pub trait Hand {
    fn act<R>(&self, cx: &mut App, change: impl FnOnce(&mut StudioEditor) -> R) -> R;
    /// The pointer left that option.
    fn leave(&self, id: &str, cx: &mut App);
}

impl Hand for Entity<StudioEditor> {
    fn act<R>(&self, cx: &mut App, change: impl FnOnce(&mut StudioEditor) -> R) -> R {
        self.update(cx, |editor, cx| {
            let out = change(editor);
            editor.follow(cx);
            cx.notify();
            out
        })
    }

    fn leave(&self, id: &str, cx: &mut App) {
        self.update(cx, |editor, cx| {
            if editor.ghost.as_ref().is_none_or(|ghost| ghost.id != id) {
                return;
            }
            let id = id.to_owned();
            editor.leaving = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(StudioEditor::GRACE).await;
                this.update(cx, |editor, cx| {
                    if editor.ghost.as_ref().is_some_and(|ghost| ghost.id == id) {
                        editor.ghost = None;
                        cx.notify();
                    }
                })
                .ok();
            }));
        });
    }
}
