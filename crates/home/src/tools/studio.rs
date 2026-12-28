//! The Studio in small: a picture under reeded glass with its two most telling settings and five palettes.

use std::{path::PathBuf, sync::Arc};

use freshcoat_kit::{Base, EffectKind, Layer, Palette, Param, RGB, Recipe, ShapeKind, Shuffler};
use freshcoat_model::{Draft, PhotoInHand, WallpaperModel, paint_of};
use freshcoat_render::{Face, Strip, Way};
use freshcoat_ui::{FADE, Item, Paint, Phase, Presence, button, item, motion::lerp};
use gpui::{App, Bounds, Context, Div, Entity, ParentElement, Task, Window, point, size};

use super::{
    Frame,
    big::Big,
    turn::{Look, Manner, Turn},
    words,
};
use crate::{HomePage, Tool};

/// Far apart from each other. The first one's colours are the picture's own.
const PALETTES: [[RGB; 5]; 4] = [
    Palette::PLUM.colors,
    Palette::COBALT.colors,
    Palette::GOLDEN.colors,
    [RGB::code(0x04120C), RGB::code(0x0B4A2C), RGB::code(0x17824C), RGB::code(0x9BE070), RGB::code(0xF0FFE0)],
];

pub struct Studio {
    pub big: Big,
    pub recipe: Recipe,
    pub photo: Option<PhotoInHand>,
    /// Which of the five it wears.
    pub palette: usize,
    /// A photo's own colours, once they were seen.
    own: Option<[RGB; 4]>,
    turn: Turn,
    /// A photo on its way into the library folder.
    pub coming: Option<Task<()>>,
    /// It was chosen and is being copied.
    pub is_copying: bool,
    /// Files are held over the tools.
    pub holds: Presence,
    /// A slider is in somebody's hand.
    pub is_pulled: bool,
}

/// A wave that runs through the dark, behind glass.
fn first() -> Recipe {
    let glass = Layer::with(EffectKind::Reeded, [("count", 13.0), ("amount", 0.56)]);
    Recipe::shaped(ShapeKind::Pour, [("scale", 0.42)], Palette::RING.colors)
        .with_seed(55.0)
        .with_layers([glass])
        .with_grain(0.1)
        .with_vignette(0.3)
}

/// Without the glass on top.
fn bare(recipe: &Recipe) -> Recipe {
    let mut bare = recipe.clone();
    bare.layers.pop();
    bare
}

impl Studio {
    pub fn new(model: &Entity<WallpaperModel>, cx: &App) -> Self {
        let recipe = first();
        Self {
            big: Big::new(model, cx),
            turn: Turn::new(Arc::new(recipe.clone())),
            recipe,
            photo: None,
            palette: 0,
            own: None,
            coming: None,
            is_copying: false,
            holds: Presence::new(false, FADE),
            is_pulled: false,
        }
    }

    /// The two settings that change the picture most: the first ones of the glass.
    pub fn params() -> &'static [Param] {
        &EffectKind::Reeded.params()[..2]
    }

    pub fn value(&self, param: &Param) -> f32 {
        self.recipe.layers.last().map_or(param.standard, |glass| glass.value(param))
    }

    /// The four colours of a chip.
    pub fn chip(&self, index: usize) -> [RGB; 4] {
        let four = |colors: &[RGB; 5]| [colors[0], colors[2], colors[3], colors[4]];
        match index.checked_sub(1) {
            Some(index) => four(&PALETTES[index.min(3)]),
            None if self.photo.is_some() => self.own.unwrap_or([RGB::code(0x2A2627); 4]),
            None => {
                let own = Palette::RING.colors;
                [own[0], own[1], own[2], own[3]]
            }
        }
    }

    /// What its sliders fill with.
    pub fn paint(&self) -> Paint {
        paint_of(&self.recipe, self.own.map(|[first, second, third, last]| [first, second, third, last, last]))
    }

    pub fn name(&self) -> String {
        match &self.photo {
            Some(photo) => Shuffler::name(&self.recipe, Some(&photo.name)),
            None => Shuffler::name(&self.recipe, None),
        }
    }

    fn set(&mut self, param: &Param, value: f32) {
        if let Some(glass) = self.recipe.layers.last_mut() {
            glass.values.insert(param.id.to_owned(), value);
            self.turn.change(Arc::new(self.recipe.clone()));
        }
    }

    /// `at` is where the new colours run from, in shares.
    fn wear(&mut self, index: usize, at: [f32; 2]) {
        self.palette = index;
        let glass = self.recipe.layers.pop();
        match (&self.recipe.base, index.checked_sub(1)) {
            (Base::Photo(_), None) => self.recipe.layers.clear(),
            (Base::Photo(_), Some(index)) => {
                self.recipe.colors = PALETTES[index];
                if self.recipe.layers.is_empty() {
                    self.recipe.layers.push(Layer::with(EffectKind::Recolour, [("contrast", 0.2)]));
                }
            }
            (Base::Shape(..), None) => self.recipe.colors = Palette::RING.colors,
            (Base::Shape(..), Some(index)) => self.recipe.colors = PALETTES[index],
        }
        self.recipe.layers.extend(glass);
        self.go(Manner { way: Way::Soak, at, from: 0.0, seconds: 0.9 });
    }

    fn go(&mut self, manner: Manner) {
        self.turn.go(Arc::new(self.recipe.clone()), manner, &mut self.big.film);
    }

    /// The photo goes under the same glass.
    fn take(&mut self, photo: PhotoInHand, at: [f32; 2]) -> Option<PhotoInHand> {
        let glass = self.recipe.layers.pop();
        self.recipe = Recipe::plain(photo.photo.clone()).with_layers(glass.into_iter().collect::<Vec<_>>());
        (self.palette, self.own) = (0, None);
        self.go(Manner { way: Way::Ring, at, from: 0.0, seconds: 0.9 });
        self.photo.replace(photo)
    }

    /// Where the light line stands: glass on its right, none on its left. As a share of the picture, at a tool this much open.
    pub fn line(frame: &Frame) -> f32 {
        let share = frame.shares[Tool::Studio.index()].clamp(0.0, 1.0);
        lerp(0.5, -0.01, share)
    }

    /// Four colours of the picture that is there, from its darkest to its lightest.
    fn colors(&self) -> [RGB; 4] {
        let at = |across: usize, down: usize| Bounds::new(point(across as f32 / 8.0, down as f32 / 5.0), size(0.125, 0.2));
        let mut all: Vec<_> = (0..40).map(|index| self.big.film.color(at(index % 8, index / 8))).collect();
        let light = |[r, g, b]: &[f32; 3]| 0.3 * r + 0.59 * g + 0.11 * b;
        all.sort_by(|a, b| light(a).total_cmp(&light(b)));
        [1, 14, 28, 39].map(|index| {
            let [r, g, b] = all[index];
            RGB::new(r, g, b)
        })
    }

    pub fn step(&mut self, frame: &Frame, window: &mut Window, cx: &mut App) {
        self.turn.step(window);
        if self.is_pulled {
            // In the screen's time and not in that of the hand.
            window.request_animation_frame();
        }
        let line = Self::line(frame);
        let shot = self.turn.shot(|look: &Look| {
            let whole = Face::Picture(look.clone());
            if line <= 0.0 {
                return whole;
            }
            let recipe = Arc::new(bare(look));
            let left = Strip { recipe, left: 0.0, right: line, shift: 0.0, comes: 1.0, from_above: false };
            Face::Strips(Box::new(whole), vec![left])
        });
        self.big.step(shot, frame.moves(Tool::Studio) && !self.is_pulled, frame.pixels, frame.words(Tool::Studio), window, cx);
        if self.photo.is_some() && self.own.is_none() && self.palette == 0 && !self.turn.is_turning() && self.big.film.has_frame() {
            self.own = Some(self.colors());
            window.request_animation_frame();
        }
    }
}

impl HomePage {
    pub(super) fn pull_slider(&mut self, param: &Param, value: f32, phase: Phase, cx: &mut Context<Self>) {
        self.tools.studio.is_pulled = phase == Phase::Changing;
        self.tools.studio.set(param, value);
        cx.notify();
    }

    pub(super) fn wear(&mut self, index: usize, at: [f32; 2], cx: &mut Context<Self>) {
        if self.tools.studio.palette != index {
            self.tools.studio.wear(index, at);
            cx.notify();
        }
    }

    /// Takes exactly this picture along.
    pub fn open_studio(&mut self, cx: &mut Context<Self>) {
        let studio = &self.tools.studio;
        self.open_draft(Draft { recipe: studio.recipe.clone(), name: studio.name(), picture: None, collection: None }, cx);
    }

    /// What the Studio was at, over its name.
    pub(super) fn waiting(&self, cx: &mut Context<Self>) -> Option<Div> {
        let name = self.model.read(cx).unfinished()?.draft.name.clone();
        let on = button("go-on", "Go on with it").small().on_click(cx.listener(|own, _, _, cx| own.go_on(cx)));
        Some(words::said(format!("{name} is waiting, not in your library yet")).child(on))
    }

    pub fn go_on(&mut self, cx: &mut Context<Self>) {
        if let Some(draft) = self.model.read(cx).unfinished().map(|work| work.draft.clone()) {
            self.open_draft(draft, cx);
        }
    }

    pub(super) fn studio_menu(&self, cx: &App) -> Vec<Item> {
        let Some(name) = self.model.read(cx).unfinished().map(|work| work.draft.name.clone()) else { return Vec::new() };
        let (own, model) = (self.own.clone(), self.model.clone());
        vec![
            item(format!("Go on with {name}")).on_pick(move |_, cx| _ = own.update(cx, |own, cx| own.go_on(cx))),
            item("Throw it away").on_pick(move |_, cx| model.update(cx, |model, cx| model.throw_unfinished_away(cx))),
        ]
    }

    pub fn ask_for_photo(&mut self, cx: &mut Context<Self>) {
        let files = self.model.read(cx).choose_photos();
        self.tools.studio.coming = Some(cx.spawn(async move |this, cx| {
            let files = files.await;
            this.update(cx, |own, cx| {
                own.tools.studio.coming = None;
                own.take_photos(files, [0.5, 0.5], cx);
            })
            .ok();
        }));
    }

    /// One goes under the glass. Several are kept as they are, and that is said.
    pub fn take_photos(&mut self, files: Vec<PathBuf>, at: [f32; 2], cx: &mut Context<Self>) {
        if files.is_empty() {
            return cx.notify();
        }
        if files.len() > 1 {
            return crate::drops::keep(&self.model, files, cx);
        }
        self.open_tool(Tool::Studio, cx);
        self.tools.studio.is_copying = true;
        let bring = self.model.update(cx, |model, cx| model.bring_in(files, cx));
        self.tools.studio.coming = Some(cx.spawn(async move |this, cx| {
            let photo = bring.await.pop();
            this.update(cx, |own, cx| {
                (own.tools.studio.coming, own.tools.studio.is_copying) = (None, false);
                let last = photo.and_then(|photo| own.tools.studio.take(photo, at));
                let now = own.tools.studio.photo.as_ref().map(|photo| photo.photo.source.clone());
                if let Some(last) = last.filter(|last| Some(&last.photo.source) != now.as_ref()) {
                    own.model.update(cx, |model, cx| model.put_photos_down(&[last], cx));
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// The wall of finishes for the photo that is there.
    pub(super) fn open_finishes(&mut self, cx: &mut Context<Self>) {
        let Some(photo) = self.tools.studio.photo.clone() else { return };
        self.model.update(cx, |model, cx| {
            model.photo_in_hand = Some(photo);
            cx.notify();
        });
        self.go_to_photos(cx);
    }

    pub(super) fn go_to_photos(&mut self, cx: &mut Context<Self>) {
        self.navigator.update(cx, |navigator, cx| navigator.open(freshcoat_model::Route::Photo, cx));
    }
}
