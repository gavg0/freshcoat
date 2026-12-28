//! What is in a file, drawn before anybody has said yes: nothing of it is in the library yet, so its photos are laid out in a
//! folder of their own for that long.

use std::{
    collections::{BTreeSet, HashMap},
    path::{Path, PathBuf},
    sync::Arc,
};

use async_channel::Sender;
use freshcoat_kit::{Bundle, PhotoBaseSource, Picture, PixelSize, Recipe, WallpaperFolder, new_id};
use freshcoat_model::image_of;
use freshcoat_render::{Cancel, PhotoShelf, PhotoSource, PictureCache, Quality};
use freshcoat_ui::{FADE, Follow, fg, picture_edge};
use gpui::{App, Div, Entity, ObjectFit, ParentElement, RenderImage, Styled, StyledImage, Window, div, img, px};

use super::files::Thing;

/// Whose picture: the file, which thing in it, and which of what that shows.
pub type Place = (PathBuf, usize, usize);

/// Twice what they take on the sheet.
const LARGE: PixelSize = PixelSize { width: 824, height: 516 };
const SMALL: PixelSize = PixelSize { width: 240, height: 150 };
/// Rows further down are only named.
const MOST: usize = 24;

/// The photos of the file, and the ones that are on this Mac anyway.
struct Photos {
    own: PhotoShelf,
    here: Arc<PhotoShelf>,
}

impl PhotoSource for Photos {
    fn file(&self, source: &PhotoBaseSource) -> Option<PathBuf> {
        self.own.file(source).or_else(|| self.here.file(source))
    }

    fn last(&self, recipe: &Recipe) -> Option<PathBuf> {
        self.own.last(recipe).or_else(|| self.here.last(recipe))
    }
}

/// Goes when nobody draws from it any more.
struct Laid(PathBuf);

impl Drop for Laid {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Draws what the things in a file show, one after the other, until nobody listens. Not on the main thread.
pub fn draw(file: &Path, things: &[Thing], cache: &PictureCache, tell: &Sender<(Place, Arc<RenderImage>)>) {
    let Ok(mut bundle) = Bundle::read(file) else { return };
    bundle.settle(&cache.shelf.folder);
    let is_one = things.len() == 1;
    let shown = |thing: &Thing| thing.slots.iter().take(if is_one { usize::MAX } else { 1 }).cloned().collect::<Vec<_>>();
    let wanted: BTreeSet<_> = things.iter().take(MOST).flat_map(shown).map(|slot| slot.picture).collect();
    let pictures: HashMap<&str, &Picture> =
        bundle.pictures.iter().filter(|picture| wanted.contains(&picture.id)).map(|picture| (picture.id.as_str(), picture)).collect();
    let laid = Laid(std::env::temp_dir().join(format!("freshcoat-look-{}", new_id())));
    let folder = WallpaperFolder::new(laid.0.clone());
    if pictures.values().any(|picture| picture.recipe.photo().is_some() || picture.recipe.missing().is_some()) {
        let _ = bundle.lay_photos(&pictures.values().copied().collect::<Vec<_>>(), &folder);
    }
    let photos = Photos { own: PhotoShelf::new(folder, Arc::new(())), here: cache.shelf.clone() };
    for (at, thing) in things.iter().take(MOST).enumerate() {
        for (index, slot) in shown(thing).into_iter().enumerate() {
            let Some(picture) = pictures.get(slot.picture.as_str()) else { continue };
            let recipe = if slot.light.is_some() { picture.recipe.lit(slot.light) } else { picture.recipe.clone() };
            let (size, quality) = if is_one && index == 0 { (LARGE, Quality::Full) } else { (SMALL, Quality::Full) };
            let drawn = cache.renderer.image(&recipe, size, quality, &photos, &Cancel::new()).and_then(|drawn| drawn.drawn());
            let Some(image) = drawn.ok().and_then(|drawn| image_of(&drawn)) else { continue };
            if tell.send_blocking(((file.to_owned(), at, index), image)).is_err() {
                return;
            }
        }
    }
}

/// Pictures of the library, in the order they are asked for. One alone is large.
pub fn draw_here(file: &Path, recipes: &[Recipe], cache: &PictureCache, tell: &Sender<(Place, Arc<RenderImage>)>) {
    let size = if recipes.len() == 1 { LARGE } else { SMALL };
    for (at, recipe) in recipes.iter().enumerate() {
        let drawn = cache.renderer.image(recipe, size, Quality::Full, &*cache.shelf, &Cancel::new()).and_then(|drawn| drawn.drawn());
        let Some(image) = drawn.ok().and_then(|drawn| image_of(&drawn)) else { continue };
        if tell.send_blocking(((file.to_owned(), at, 0), image)).is_err() {
            return;
        }
    }
}

/// A picture and how much of it is there already.
pub type Seen = Option<(Arc<RenderImage>, f32)>;

/// Fills the place it is put in.
pub fn tile(seen: &Seen, radius: f32) -> Div {
    let empty = div().absolute().inset_0().rounded(px(radius)).bg(fg().opacity(0.08));
    div().relative().child(empty).children(seen.clone().map(|(image, shown)| {
        let picture = img(image).size_full().object_fit(ObjectFit::Cover).rounded(px(radius));
        div().absolute().inset_0().opacity(shown).child(picture).child(picture_edge(radius, 0.0))
    }))
}

/// The ones that are there. Each fades in over the empty place that was kept for it.
#[derive(Default)]
pub struct Covers(HashMap<Place, (Arc<RenderImage>, Follow)>);

impl Covers {
    pub fn put(&mut self, place: Place, image: Arc<RenderImage>) {
        let mut shown = Follow::new(0.0, FADE);
        shown.to(1.0);
        self.0.insert(place, (image, shown));
    }

    pub fn seen(&mut self, place: &Place, window: &Window) -> Seen {
        self.0.get_mut(place).map(|(image, shown)| (image.clone(), shown.now(window)))
    }

    pub fn let_go<T: 'static>(own: &Entity<T>, of: impl Fn(&mut T) -> &mut Self + 'static, cx: &mut App) {
        cx.observe_release(own, move |own, cx| {
            for (_, (image, _)) in of(own).0.drain() {
                cx.drop_image(image, None);
            }
        })
        .detach();
    }
}
