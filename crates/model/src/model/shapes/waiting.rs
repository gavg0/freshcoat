//! Shapes that came with somebody else's pictures. Nothing is drawn with one before somebody has said yes to it.

use std::collections::HashSet;

use freshcoat_kit::{Own, PictureID, Recipe, WaitingShape};
use freshcoat_render::Cancel;
use freshcoat_ui::{Item, item};
use gpui::{App, Context, Entity, Task};

use super::{super::WallpaperModel, Done, try_it};
use crate::Arrived;

impl WallpaperModel {
    pub(in crate::model) fn read_waiting_shapes(&mut self) {
        let waiting = self.folder.all_waiting_shapes();
        self.shapes.waiting = waiting.into_iter().filter_map(|(id, shape)| Some((Own::checked(&id)?, shape))).collect();
    }

    /// What is known about one that waits for a yes. None as soon as it is used.
    pub fn waiting_shape(&self, own: Own) -> Option<&WaitingShape> {
        self.shapes.waiting.get(&own).filter(|_| !own.is_here() && !self.shapes.mistakes.contains_key(own.id()))
    }

    /// The ones that this picture waits for.
    pub fn waits_for(&self, recipe: &Recipe) -> Vec<Own> {
        recipe.own().filter(|own| self.waiting_shape(*own).is_some()).collect()
    }

    /// "Use Night Rain…", for what has the window ask about them. None without any.
    pub fn use_words(shapes: &[Own]) -> Option<String> {
        match shapes {
            [] => None,
            [one] if one.title().chars().count() <= 20 => Some(format!("Use {}…", one.title())),
            [_] => Some("Use its shape…".to_owned()),
            many => Some(format!("Use its {} shapes…", many.len())),
        }
    }

    /// The same as a row in a menu, for some pictures of the library.
    pub fn use_item(model: &Entity<Self>, pictures: &[PictureID], cx: &App) -> Option<Item> {
        let own = model.read(cx);
        let mut shapes: Vec<Own> = Vec::new();
        for shape in pictures.iter().filter_map(|id| own.picture(id)).flat_map(|picture| own.waits_for(&picture.recipe)) {
            if !shapes.contains(&shape) {
                shapes.push(shape);
            }
        }
        let (words, model) = (Self::use_words(&shapes)?, model.clone());
        Some(item(words).on_pick(move |_, cx| model.update(cx, |model, cx| model.ask_about_shapes(shapes.clone(), cx))))
    }

    /// Has the window ask whether they may be used.
    pub fn ask_about_shapes(&self, shapes: Vec<Own>, cx: &mut Context<Self>) {
        let waiting: Vec<Own> = shapes.into_iter().filter(|own| self.waiting_shape(*own).is_some()).collect();
        if !waiting.is_empty() {
            cx.emit(Arrived::Shapes(waiting));
        }
    }

    /// Somebody said yes. They are tried first, and from then on they are files in the Shapes folder like any other. The answer
    /// says what is wrong with the first one that doesn't work. One step for all of them.
    pub fn use_shapes(&mut self, shapes: &[Own], cx: &mut Context<Self>) -> Task<Result<(), String>> {
        let wanted: Vec<(String, String)> =
            shapes.iter().filter_map(|own| Some((own.id().to_owned(), self.waiting_shape(*own)?.text.clone()))).collect();
        let tools = self.tools();
        let tried = cx
            .background_executor()
            .spawn(async move { wanted.into_iter().map(|(id, text)| try_it(id, text, &tools, &Cancel::new())).collect::<Vec<_>>() });
        let (tell, answer) = async_channel::bounded(1);
        // On its own: the window can go meanwhile.
        cx.spawn(async move |this, cx| {
            let tried = tried.await;
            this.update(cx, |model, cx| tell.try_send(model.take_tried(tried, cx)).ok()).ok();
        })
        .detach();
        cx.background_executor().spawn(async move { answer.recv().await.unwrap_or(Ok(())) })
    }

    fn take_tried(&mut self, tried: Vec<Done>, cx: &mut Context<Self>) -> Result<(), String> {
        let (mut used, mut problem) = (Vec::new(), None);
        for done in tried {
            let id = done.id.clone();
            let title = Own::checked(&id).map_or("The shape", Own::title);
            let why = if self.folder.shape_file(&id).exists() {
                Some(format!("Your Shapes folder has another {id}.metal already. Give that one a new name first."))
            } else {
                let (own, tried) = self.write_shape(done, cx);
                used.extend(own);
                let first = || tried.mistakes.first().map(ToString::to_string).unwrap_or_default();
                own.is_none().then(|| format!("{title} doesn't work on this Mac. {}", first()))
            };
            problem = problem.or(why);
        }
        match &used[..] {
            [] => {}
            [one] => self.show_step(format!("{} is used now", one.title()), cx),
            many => self.show_step(format!("{} shapes are used now", many.len()), cx),
        }
        problem.map_or(Ok(()), Err)
    }

    /// All that some picture still needs, also one that Undo could bring back.
    pub(in crate::model) fn needed_shapes(&self) -> HashSet<Own> {
        self.every_recipe().chain(self.history.recipes()).flat_map(Recipe::every_own).collect()
    }
}
