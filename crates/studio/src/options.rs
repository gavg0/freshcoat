use freshcoat_kit::{
    Base, CharacterRamp, EffectKind, Layer, Palette, ParamStyle, PosterLayout, RGB, Recipe, ShapeKind, SunLight, Tray, Values,
};
use uuid::Uuid;

use crate::editor::Selection;

#[derive(Clone, Debug, PartialEq)]
pub enum Role {
    Add,
    /// Takes the place of the selected layer; the text is what goes.
    Replace(String),
    /// Changes the shape at the bottom.
    Base,
    /// Colours and light: nothing moves in the stack.
    Whole,
}

/// One tile of the tray: the picture as it would be with it, and what a click does.
#[derive(Clone, Debug, PartialEq)]
pub struct StudioOption {
    pub id: String,
    pub title: String,
    pub recipe: Recipe,
    pub selection: Selection,
    pub role: Role,
    /// The picture already has it.
    pub is_current: bool,
}

impl StudioOption {
    /// Stands in for a layer that isn't there yet, so the same option stays the same between draws.
    pub const PENDING: Uuid = Uuid::from_u128(0x5750_0000_0000_0000_0000_0000_0000_0001);

    /// The recipe and the selection for a click, with an id of its own for a new layer.
    pub fn taken(&self) -> (Recipe, Selection) {
        let mut copy = self.recipe.clone();
        let Some(layer) = copy.layers.iter_mut().find(|layer| layer.id == Self::PENDING) else { return (copy, self.selection) };
        let id = Uuid::new_v4();
        layer.id = id;
        let selection = if self.selection == Selection::Layer(Self::PENDING) { Selection::Layer(id) } else { self.selection };
        (copy, selection)
    }

    /// ASCII tiles show the characters themselves: at this size a drawn picture would hide them.
    pub fn specimen(&self) -> Option<&str> {
        if !self.id.starts_with("ascii.") {
            return None;
        }
        self.recipe.layers.iter().find(|layer| self.selection == Selection::Layer(layer.id))?.characters.as_deref()
    }
}

/// The tray where a selected layer's alternatives are.
pub fn tray_of(selection: Selection, recipe: &Recipe) -> Tray {
    let layer = recipe.layers.iter().find(|layer| selection == Selection::Layer(layer.id));
    layer.map_or(Tray::Shape, |layer| layer.kind.tray())
}

/// What "Your own" characters begin with.
pub const OWN: &str = " freshcoat";

/// Every tile of a tray for a picture. `adds` puts a new layer on top even when the selected one could be replaced.
pub fn options(tray: Tray, recipe: &Recipe, selection: Selection, adds: bool) -> Vec<StudioOption> {
    let maker = Maker { recipe, selection, adds };
    match tray {
        Tray::Shape => {
            // Their own are easier to find in front of so many.
            let (own, ours): (Vec<_>, Vec<_>) = ShapeKind::all().into_iter().partition(|kind| kind.own().is_some());
            own.into_iter().chain(ours).map(|kind| maker.shape(kind)).collect()
        }
        Tray::Colours => maker.own_colors().into_iter().chain(Palette::ALL.iter().map(|palette| maker.palette(palette))).collect(),
        Tray::Glass | Tray::Print | Tray::Bend => tray.effects().into_iter().map(|kind| maker.effect(kind)).collect(),
        Tray::Light => {
            let lights = SunLight::ALL.into_iter().map(|light| maker.light(light));
            tray.effects().into_iter().map(|kind| maker.effect(kind)).chain(lights).collect()
        }
        Tray::Ascii => {
            let own = maker.own_characters();
            CharacterRamp::ALL.iter().map(|ramp| maker.ascii(ramp.id, ramp.title, ramp.characters)).chain([own]).collect()
        }
        Tray::Text => PosterLayout::ALL.into_iter().map(|layout| maker.text(layout)).collect(),
    }
}

struct Maker<'a> {
    recipe: &'a Recipe,
    selection: Selection,
    adds: bool,
}

impl Maker<'_> {
    fn selected(&self) -> Option<&Layer> {
        self.recipe.layers.iter().find(|layer| self.selection == Selection::Layer(layer.id))
    }

    fn whole(&self, id: String, title: &str, recipe: Recipe, is_current: bool) -> StudioOption {
        StudioOption { id, title: title.to_owned(), recipe, selection: self.selection, role: Role::Whole, is_current }
    }

    fn shape(&self, kind: ShapeKind) -> StudioOption {
        let mut copy = self.recipe.clone();
        let is_current = self.recipe.shape().map(ShapeKind::as_listed) == Some(kind);
        if !is_current {
            copy.base = Base::Shape(kind, Values::new());
        }
        StudioOption {
            id: format!("shape.{}", kind.raw_value()),
            title: kind.title().to_owned(),
            recipe: copy,
            selection: Selection::Base,
            role: Role::Base,
            is_current,
        }
    }

    fn palette(&self, palette: &Palette) -> StudioOption {
        let copy = colored(self.recipe, palette.colors);
        let is_current = copy == *self.recipe;
        self.whole(format!("colours.{}", palette.id), palette.title, copy, is_current)
    }

    /// Only a photo has colours of its own to go back to.
    fn own_colors(&self) -> Option<StudioOption> {
        self.recipe.photo()?;
        let mut copy = self.recipe.clone();
        copy.layers.retain(|layer| layer.kind != EffectKind::Recolour);
        let stays = copy.layers.iter().any(|layer| self.selection == Selection::Layer(layer.id));
        let is_current = copy == *self.recipe;
        let made = self.whole("colours.own".into(), "The photo's", copy, is_current);
        Some(StudioOption { selection: if stays { self.selection } else { Selection::Base }, ..made })
    }

    fn light(&self, light: SunLight) -> StudioOption {
        let on = self.recipe.light == Some(light);
        // A click on the light that is on turns it off.
        let recipe = self.recipe.lit((!on).then_some(light));
        self.whole(format!("light.{light:?}").to_lowercase(), light.title(), recipe, on)
    }

    fn effect(&self, kind: EffectKind) -> StudioOption {
        self.place(Layer::new(kind), format!("effect.{}", kind.raw_value()), kind.title(), true)
    }

    /// Another set for the ASCII layer that is selected keeps its rows, outlines and ink.
    fn ascii(&self, id: &str, title: &str, characters: &str) -> StudioOption {
        let mut layer = Layer { characters: Some(characters.to_owned()), ..Layer::new(EffectKind::Ascii) };
        let old = self.selected();
        if let Some(old) = old.filter(|old| old.kind == EffectKind::Ascii) {
            layer.values = old.values.clone();
        }
        let used = old.map_or(CharacterRamp::PLAIN.characters, characters_of);
        self.place(layer, format!("ascii.{id}"), title, used == characters)
    }

    fn own_characters(&self) -> StudioOption {
        let used = self.selected().filter(|layer| layer.kind == EffectKind::Ascii).map(characters_of);
        self.ascii("own", "Your own", used.filter(|used| !is_ramp(used)).unwrap_or(OWN))
    }

    fn text(&self, layout: PosterLayout) -> StudioOption {
        let made = |recipe, selection, role, is_current| StudioOption {
            id: format!("text.{}", layout.title().to_lowercase()),
            title: layout.title().to_owned(),
            recipe,
            selection,
            role,
            is_current,
        };
        if let Some(layer) = self.selected().filter(|_| !self.adds)
            && let Some(old) = &layer.text
        {
            let is_current = old.layout == layout;
            let next = if is_current { self.recipe.clone() } else { restyled(self.recipe, layer.id, layout) };
            return made(next, self.selection, Role::Replace(old.layout.title().to_owned()), is_current);
        }
        let layer = Layer { id: StudioOption::PENDING, ..Layer::text(layout.block(None, None)) };
        let mut copy = self.recipe.clone();
        copy.layers.insert(place_of(layout, &self.recipe.layers), layer);
        made(copy, Selection::Layer(StudioOption::PENDING), Role::Add, false)
    }

    /// Replaces the selected layer when it comes from the same tray, otherwise goes right above the selection.
    fn place(&self, layer: Layer, id: String, title: &str, same: bool) -> StudioOption {
        let mut copy = self.recipe.clone();
        let title = title.to_owned();
        let index = self.recipe.layers.iter().position(|layer| self.selection == Selection::Layer(layer.id));
        if let Some(index) = index.filter(|index| !self.adds && self.recipe.layers[*index].kind.tray() == layer.kind.tray()) {
            let old = &self.recipe.layers[index];
            let is_current = old.kind == layer.kind && same;
            if !is_current {
                copy.layers[index] = Layer { id: old.id, ..layer };
            }
            let gone = if old.kind == EffectKind::Ascii { "the characters" } else { old.kind.title() };
            return StudioOption { id, title, recipe: copy, selection: self.selection, role: Role::Replace(gone.to_owned()), is_current };
        }
        let above = index.map_or(self.recipe.layers.len(), |index| index + 1);
        copy.layers.insert(above, Layer { id: StudioOption::PENDING, ..layer });
        let selection = Selection::Layer(StudioOption::PENDING);
        StudioOption { id, title, recipe: copy, selection, role: Role::Add, is_current: false }
    }
}

/// What an ASCII layer draws with.
pub fn characters_of(layer: &Layer) -> &str {
    layer.characters.as_deref().unwrap_or(CharacterRamp::PLAIN.characters)
}

/// One of the sets that come with Freshcoat.
pub fn is_ramp(characters: &str) -> bool {
    CharacterRamp::ALL.iter().any(|ramp| ramp.characters == characters)
}

/// Where a poster layout belongs in the stack: big letters go under the glass and bend with it, everything else stays clean
/// on top. What tears words apart lets them all go above it.
fn place_of(layout: PosterLayout, layers: &[Layer]) -> usize {
    let bends = matches!(layout, PosterLayout::Stacked | PosterLayout::Cropped);
    let has = |test: fn(EffectKind) -> bool| layers.iter().any(|layer| test(layer.kind));
    let is_glass = |kind| matches!(kind, EffectKind::Reeded | EffectKind::GlassBlocks);
    if bends && has(is_glass) && !has(EffectKind::breaks_words) { 0 } else { layers.len() }
}

/// The text layer in another layout. Words you wrote come along; a layout's own words are swapped for the next one's.
fn restyled(recipe: &Recipe, id: Uuid, layout: PosterLayout) -> Recipe {
    let mut copy = recipe.clone();
    let Some(index) = copy.layers.iter().position(|layer| layer.id == id) else { return copy };
    let mut layer = copy.layers.remove(index);
    if let Some(old) = &layer.text {
        let was_home = index == place_of(old.layout, &copy.layers);
        let stock = old.layout.block(None, None);
        let words = if layout == PosterLayout::Stacked { old.words.clone() } else { old.words.replace('\n', " ") };
        let words = (old.words != stock.words).then_some(words);
        let caption = (old.caption != stock.caption).then(|| old.caption.clone());
        layer.text = Some(layout.block(words.as_deref(), caption.as_deref()));
        let index = if was_home { place_of(layout, &copy.layers) } else { index };
        copy.layers.insert(index, layer);
    }
    copy
}

/// With these colours. A photo keeps its own unless something inks it, so it gets a Recolour layer to show them.
pub fn colored(recipe: &Recipe, colors: [RGB; 5]) -> Recipe {
    const RECOLOUR: Uuid = Uuid::from_u128(0x5750_0000_0000_0000_0000_0000_0000_0002);
    let mut copy = Recipe { colors, ..recipe.clone() };
    if !recipe.shows_photo_colors() {
        return copy;
    }
    match copy.layers.iter_mut().find(|layer| layer.kind == EffectKind::Recolour) {
        Some(hidden) => hidden.is_on = true,
        None => copy.layers.insert(0, Layer { id: RECOLOUR, ..Layer::new(EffectKind::Recolour) }),
    }
    copy
}

/// The small line under a layer's name: "11 reeds", "glow 60 %", "under the glass".
pub fn note(layer: &Layer, recipe: &Recipe) -> String {
    if let Some(text) = &layer.text {
        let mut above = recipe.layers.iter().skip_while(|other| other.id != layer.id).skip(1);
        if above.any(|other| other.is_on && other.kind.tray() == Tray::Glass) {
            return "under the glass".into();
        }
        let words = text.words.replace('\n', " ");
        return if words.trim().is_empty() { "no words yet".into() } else { words };
    }
    if layer.kind.own().is_some_and(|own| !own.is_here()) {
        return "its file isn't here".into();
    }
    let Some(first) = layer.kind.params().first() else { return layer.kind.tray().title().to_lowercase() };
    let (value, title) = (first.text(layer.value(first)), first.title.to_lowercase());
    if first.style == ParamStyle::Whole { format!("{value} {title}") } else { format!("{title} {value}") }
}

/// "Pour", "Tree"
pub fn base_title(recipe: &Recipe, photo: Option<&str>) -> String {
    recipe.shape().map_or_else(|| photo.unwrap_or("Photo").to_owned(), |shape| shape.title().to_owned())
}
