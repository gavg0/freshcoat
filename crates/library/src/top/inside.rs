//! What lies over a display's picture: a video that plays, the last small picture of a photo that is gone, the dimness of
//! what is only left over, and the dashes of a display with nothing on it.

use freshcoat_kit::{DisplayInfo, PixelSize, Recipe};
use freshcoat_model::{LiveView, Movement, WallpaperModel};
use freshcoat_render::PictureCache;
use freshcoat_screens::DisplayShape;
use freshcoat_ui::{FADE, Follow, fg, ground, sans};
use gpui::{
    AnyElement, App, AppContext, Div, Entity, FontWeight, IntoElement, ParentElement, Styled, Window, black, div, prelude::FluentBuilder,
    px,
};

/// Heights a small picture may have been drawn in before, the largest first.
const HEIGHTS: [u32; 10] = [1600, 1080, 960, 800, 640, 480, 320, 240, 160, 90];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Over {
    Nothing,
    Video,
    /// The size it was drawn in while its photo was there.
    Last(PixelSize),
}

/// One for each display that is drawn.
pub(crate) struct Inside {
    /// What `over` was found out for. The files are only looked for when that changes.
    asked: Option<(Option<Recipe>, bool, bool)>,
    over: Over,
    live: Option<Entity<LiveView>>,
    shown: Follow,
    dim: Follow,
    empty: Option<Follow>,
}

impl Default for Inside {
    fn default() -> Self {
        let none = || Follow::new(0.0, FADE);
        Self { asked: None, over: Over::Nothing, live: None, shown: none(), dim: none(), empty: None }
    }
}

/// What a display shows, and what is to be said about it without words.
pub(crate) struct Sight<'a> {
    pub recipe: Option<&'a Recipe>,
    /// The photo isn't on this Mac any more.
    pub is_missing: bool,
    /// Nothing is on, only the last picture is still up.
    pub is_left: bool,
    /// Whether a video plays here.
    pub plays: bool,
}

fn last_size(model: &WallpaperModel, recipe: &Recipe, display: &DisplayInfo) -> Option<PixelSize> {
    let folder = model.cache().thumbnails();
    let aspects = [model.main_display().size.aspect(), display.size.aspect()];
    let sizes = HEIGHTS.iter().flat_map(|height| aspects.map(|aspect| PixelSize::new((aspect * f64::from(*height)) as u32, *height)));
    sizes.into_iter().find(|size| folder.join(format!("{}.heic", PictureCache::key(recipe, *size))).exists())
}

impl Inside {
    /// Whether `DisplayTile` has nothing to draw: there is only what was drawn before.
    pub fn replaces(&self) -> bool {
        matches!(self.over, Over::Last(_))
    }

    /// Finds out what is over the picture. Before the display is drawn.
    pub fn look(&mut self, sight: &Sight, display: &DisplayInfo, model: &Entity<WallpaperModel>, cx: &App) {
        let own = model.read(cx);
        let is_video = sight.plays && sight.recipe.is_some_and(|recipe| matches!(own.movement(recipe), Movement::Video(_)));
        let asks = (sight.recipe.cloned(), sight.is_missing, is_video);
        if self.asked.as_ref() == Some(&asks) {
            return;
        }
        self.over = match sight.recipe {
            Some(recipe) if sight.is_missing => last_size(own, recipe, display).map_or(Over::Nothing, Over::Last),
            Some(_) if is_video => Over::Video,
            _ => Over::Nothing,
        };
        self.asked = Some(asks);
    }

    /// To go over the whole display. `rests` is its shape where it comes to a stop: a video is only drawn for that.
    pub fn over(
        &mut self,
        sight: &Sight,
        (shape, rests): (DisplayShape, DisplayShape),
        display: &DisplayInfo,
        model: &Entity<WallpaperModel>,
        window: &Window,
        cx: &mut App,
    ) -> Vec<AnyElement> {
        let inner = shape.inner_radius();
        let place = || div().absolute().inset(px(shape.frame)).rounded(px(inner));
        if let (Some(recipe), true) = (sight.recipe, self.over != Over::Nothing) {
            let live = self.live.get_or_insert_with(|| cx.new(|cx| LiveView::for_library(model, cx)));
            let pixels = |side: f32| ((side - 2.0 * rests.frame) * window.scale_factor()).round().max(1.0) as u32;
            let size = if let Over::Last(size) = self.over { size } else { PixelSize::new(pixels(rests.width), pixels(rests.height)) };
            let is_video = self.over == Over::Video;
            live.update(cx, |live, cx| {
                live.show_at(recipe, size, true, cx);
                live.play(is_video, cx);
            });
        }
        self.shown.to(f32::from(self.over != Over::Nothing));
        self.dim.to(if self.replaces() { 0.5 } else { 0.42 * f32::from(sight.is_left) });
        let (shown, dim) = (self.shown.now(window), self.dim.now(window));
        if shown == 0.0 && self.over == Over::Nothing {
            self.live = None;
        }
        let mut parts = Vec::new();
        if let Some(live) = self.live.clone() {
            live.update(cx, |live, _| live.set_radius(inner));
            parts.push(place().opacity(shown).child(live).into_any_element());
            parts.extend(notch(shape, display).map(IntoElement::into_any_element));
        }
        if dim > 0.0 {
            parts.push(place().bg(ground().opacity(dim)).into_any_element());
        }
        let is_empty = f32::from(sight.recipe.is_none());
        let empty = self.empty.get_or_insert(Follow::new(is_empty, FADE));
        empty.to(is_empty);
        let empty = empty.now(window);
        if empty > 0.0 {
            parts.push(dashes(shape, place()).opacity(empty).into_any_element());
        }
        parts
    }
}

/// The one of `DisplayTile`, over what plays.
fn notch(shape: DisplayShape, display: &DisplayInfo) -> Option<Div> {
    let width = shape.width - 2.0 * shape.frame;
    let notch = width * 0.186;
    let round = notch * 0.073;
    display.has_notch.then(|| {
        let place = div().absolute().top(px(shape.frame - round - 1.0)).left(px(shape.frame + (width - notch) / 2.0)).w(px(notch));
        place.h(px(notch * 0.156 + round + 1.0)).rounded(px(round)).bg(ground().blend(black().opacity(0.42)))
    })
}

/// "Nothing yet", where there is room for words.
fn dashes(shape: DisplayShape, place: Div) -> Div {
    let is_large = shape.width > 300.0;
    let (size, inset) = if is_large { (17.0, 14.0) } else { (12.0, 4.0) };
    let words =
        (shape.width >= 92.0).then(|| sans(size).font_weight(FontWeight::MEDIUM).text_color(fg().opacity(0.72)).child("Nothing yet"));
    let inside = div().absolute().inset(px(inset)).rounded(px(shape.inner_radius())).border_dashed().border_color(fg().opacity(0.34));
    place
        .bg(ground())
        .child(inside.flex().items_center().justify_center().map(|el| if is_large { el.border_2() } else { el.border_1() }).children(words))
}
