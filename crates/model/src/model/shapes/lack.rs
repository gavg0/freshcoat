//! What to say about a picture whose shape or effect isn't there.

use freshcoat_kit::{Own, Recipe, ShapeKind};
use freshcoat_render::PhotoSource;

use super::super::WallpaperModel;

/// A shape or an effect a picture needs and doesn't have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lack {
    pub own: Own,
    /// How it looked last is kept. Otherwise only its colours are.
    pub is_drawn: bool,
    /// It came with the picture and waits for a yes.
    pub waits: bool,
    /// Its file is there and can't be used as it is.
    is_wrong: bool,
    is_effect: bool,
}

impl Lack {
    /// "Night Rain isn't in the Shapes folder", or "Its shape Night Rain waits for your yes"
    pub fn words(self) -> String {
        if self.waits {
            let what = if self.is_effect { "effect" } else { "shape" };
            return format!("Its {what} {} waits for your yes", self.own.title());
        }
        if self.is_wrong {
            return format!("The file of {} has to be changed before it can be used", self.own.title());
        }
        format!("{} isn't in the Shapes folder", self.own.title())
    }

    /// The same with what is seen instead.
    pub fn line(self) -> String {
        format!("{}. {}", self.words(), if self.is_drawn { "This is how it looked last" } else { "Only its colours are here" })
    }
}

impl WallpaperModel {
    /// None for a picture that is drawn as it should be.
    pub fn lack(&self, recipe: &Recipe) -> Option<Lack> {
        let own = recipe.missing()?;
        let is_effect = recipe.shape().and_then(ShapeKind::own) != Some(own);
        let is_wrong = self.shapes.mistakes.contains_key(own.id());
        let (is_drawn, waits) = (self.cache().shelf.last(recipe).is_some(), self.waiting_shape(own).is_some());
        Some(Lack { own, is_drawn, waits, is_wrong, is_effect })
    }
}
