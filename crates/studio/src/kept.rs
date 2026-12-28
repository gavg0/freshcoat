//! What the button in the bar is for: to keep the picture, then to set it as wallpaper, then only to say that it is.

use std::time::Duration;

use freshcoat_kit::{DisplayInfo, PictureID, Recipe, Showing};
use freshcoat_model::WallpaperModel;
use freshcoat_ui::{Item, item, line_item};
use gpui::{App, Context, Entity, FontWeight, TextRun, Window, font, px, white};

use crate::{
    editor::{Hand, StudioEditor},
    page::StudioPage,
};

/// The second click of a double click on Keep.
const TWICE: Duration = Duration::from_millis(400);
pub const DOT: f32 = 8.0;

#[derive(Clone, Debug, PartialEq)]
pub enum Kept {
    /// It isn't in the library as you see it.
    Not,
    Is(PictureID),
    /// It is on a desktop now.
    Shows(PictureID),
}

impl Kept {
    pub fn of(editor: &StudioEditor, model: &WallpaperModel) -> Self {
        let Some(saved) = editor.saved().filter(|_| !editor.is_unsaved()) else { return Self::Not };
        let id = saved.id.clone();
        if model.is_showing(&Showing::Picture(id.clone())) { Self::Shows(id) } else { Self::Is(id) }
    }

    pub fn says(&self) -> &'static str {
        match self {
            Self::Not => "Keep",
            Self::Is(_) => "Put it on",
            Self::Shows(_) => "On your desktop",
        }
    }

    /// How wide its words are.
    pub fn width(&self, window: &Window) -> f32 {
        let words = self.says();
        let font = gpui::Font { weight: FontWeight::SEMIBOLD, ..font(freshcoat_ui::SANS) };
        let run = TextRun { len: words.len(), font, color: white(), background_color: None, underline: None, strikethrough: None };
        f32::from(window.text_system().layout_line(words, px(14.0), &[run], None).width).ceil()
    }
}

/// There is more than one desktop to choose from.
pub fn has_choice(model: &WallpaperModel) -> bool {
    model.state().separate && model.displays().len() > 1
}

fn put_on(id: &str, on: Option<&str>, model: &Entity<WallpaperModel>, cx: &mut App) {
    model.update(cx, |model, cx| _ = model.put_on(Showing::Picture(id.to_owned()), on, cx));
}

/// Each display, and all of them.
fn displays(id: &str, model: &Entity<WallpaperModel>, cx: &App) -> Vec<Item> {
    let showing = Showing::Picture(id.to_owned());
    let set = |on: Option<String>| {
        let (id, model) = (id.to_owned(), model.clone());
        move |_: &mut Window, cx: &mut App| put_on(&id, on.as_deref(), &model, cx)
    };
    let of = model.read(cx);
    let one = |display: &DisplayInfo| {
        let shows = of.running(Some(&display.id)).is_some_and(|running| running.showing == showing);
        item(display.name.clone()).checked(shows).on_pick(set(Some(display.id.clone())))
    };
    of.displays().iter().map(one).chain([line_item(), item("Every display").on_pick(set(None))]).collect()
}

/// A try-on that is going on: what is tried, and whether the library had it before.
pub type Tried = Option<(Recipe, bool)>;

impl StudioPage {
    /// The click on it. The rows of the menu it opens, if any.
    pub(crate) fn go_on(&mut self, cx: &mut Context<Self>) -> Vec<Item> {
        let kept = Kept::of(self.editor.read(cx), self.model.read(cx));
        match kept {
            Kept::Not => self.keep(cx),
            Kept::Is(_) if self.kept_at.is_some_and(|at| at.elapsed() < TWICE) => {}
            Kept::Is(id) | Kept::Shows(id) if has_choice(self.model.read(cx)) => {
                // It would hang over the offer.
                self.offer.show(false);
                cx.notify();
                return displays(&id, &self.model, cx);
            }
            Kept::Is(id) => put_on(&id, None, &self.model, cx),
            Kept::Shows(_) => {}
        }
        Vec::new()
    }

    /// "Leave it on" and a collection chosen while trying on put the picture into the library, and this is that picture then.
    pub(crate) fn follow_try_on(&mut self, cx: &mut Context<Self>) {
        let (editor, model) = (self.editor.read(cx), self.model.read(cx));
        let tried = model.state().try_on.as_ref().map(|tried| tried.recipe.clone());
        if let Some(recipe) = tried {
            if self.tried.as_ref().is_none_or(|(before, _)| *before != recipe) {
                let had = model.picture_like(&recipe).is_some();
                self.tried = Some((recipe, had));
            }
            return;
        }
        let Some((recipe, had)) = self.tried.take() else { return };
        if *editor.recipe() != recipe || !editor.is_unsaved() {
            return;
        }
        let made = model.picture_like(&recipe).filter(|own| !had || model.is_showing(&Showing::Picture(own.id.clone())));
        if let Some(made) = made.cloned() {
            self.editor.act(cx, |editor| editor.did_save(&made));
        }
    }
}
