//! A picture whose photo isn't on this Mac any more.

use std::{path::PathBuf, sync::Arc};

use freshcoat_kit::{PixelSize, Recipe};
use freshcoat_model::{Images, WallpaperModel};
use freshcoat_render::PictureCache;
use freshcoat_ui::{FADE, Follow, Icon, PLAY_SIGN_INSET, fg, ground, icon, theme, tipped};
use gpui::{
    App, Bounds, Context, Corners, ElementId, Entity, InteractiveElement, IntoElement, ParentElement, RenderImage, RenderOnce,
    SharedString, Styled, Task, Window, canvas, div, point, px, size,
};

pub const MISSING: &str = "Its photo isn't on this Mac any more";
pub const CHOOSE_AGAIN: &str = "Choose it again";

/// Asks for the photo of a picture. It gets the one that was picked and stays as it is otherwise, with Undo.
pub fn choose_again(id: &str, model: &Entity<WallpaperModel>, cx: &mut App) {
    let (id, asked, model) = (id.to_owned(), model.read(cx).choose_photo(), model.clone());
    cx.spawn(async move |cx| {
        let files = asked.await;
        if !files.is_empty() {
            cx.update(|cx| photo_again(&id, files, &model, cx)).await;
        }
    })
    .detach();
}

/// The same with files that are known: the first one that can be read is its photo from now on.
pub fn photo_again(id: &str, files: Vec<PathBuf>, model: &Entity<WallpaperModel>, cx: &mut App) -> Task<()> {
    let (id, brought, model) = (id.to_owned(), model.update(cx, |model, cx| model.bring_in(files, cx)), model.clone());
    cx.spawn(async move |cx| {
        let photos = brought.await;
        model.update(cx, |model, cx| {
            if let (Some(photo), Some(mut picture)) = (photos.first(), model.picture(&id).cloned())
                && let Some(own) = picture.recipe.photo_mut()
            {
                let is_same = own.source == photo.photo.source;
                (own.source, own.frame) = (photo.photo.source.clone(), if is_same { own.frame } else { photo.photo.frame });
                let text = format!("{} has its photo again", picture.name);
                if is_same {
                    // The same file is back, so nothing about the picture changes.
                    model.photos_changed(cx);
                    model.show(text, cx);
                } else if model.save_picture(&picture, cx) {
                    model.show_step(text, cx);
                }
            }
            model.put_photos_down(&photos, cx);
        });
    })
}

/// Heights the pages draw their small pictures with, the best one for a tile first.
const SMALL: [u32; 10] = [640, 480, 800, 960, 1080, 320, 1600, 240, 160, 90];
/// How much of it is left.
const DIMMED: f32 = 0.38;

/// The last small picture there is of one whose photo is gone, dimmed.
#[derive(IntoElement)]
pub struct LastSeen {
    id: ElementId,
    model: Entity<WallpaperModel>,
    recipe: Recipe,
    radius: f32,
    has_mark: bool,
}

pub fn last_seen(id: impl Into<ElementId>, model: &Entity<WallpaperModel>, recipe: Recipe) -> LastSeen {
    LastSeen { id: id.into(), model: model.clone(), recipe, radius: 0.0, has_mark: false }
}

impl LastSeen {
    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }
    /// A small sign in its corner that says what is wrong.
    pub fn mark(mut self, has_mark: bool) -> Self {
        self.has_mark = has_mark;
        self
    }
}

struct Found {
    of: Option<Recipe>,
    image: Option<Arc<RenderImage>>,
    shown: Follow,
    _search: Task<()>,
}

impl Found {
    fn new(cx: &mut Context<Self>) -> Self {
        cx.on_release(|own, cx| own.image.take().into_iter().for_each(|image| cx.drop_image(image, None))).detach();
        Self { of: None, image: None, shown: Follow::new(0.0, FADE), _search: Task::ready(()) }
    }

    fn look(&mut self, recipe: &Recipe, model: &Entity<WallpaperModel>, cx: &mut Context<Self>) {
        if self.of.as_ref() == Some(recipe) {
            return;
        }
        self.of = Some(recipe.clone());
        if let Some(image) = self.image.take() {
            cx.drop_image(image, None);
        }
        self.shown.snap(0.0);
        let model = model.read(cx);
        let (cache, aspect, recipe) = (model.cache().clone(), model.main_display().size.aspect(), recipe.clone());
        let search = cx.background_executor().spawn(async move {
            SMALL.into_iter().find_map(|height| {
                let key = PictureCache::key(&recipe, PixelSize::new((aspect * f64::from(height)) as u32, height));
                cache.known_key(&key).or_else(|| cache.read_again(&key))
            })
        });
        self._search = cx.spawn(async move |this, cx| {
            let Some(drawn) = search.await else { return };
            this.update(cx, |own, cx| {
                own.image = Images::of(&drawn, cx);
                own.shown.to(1.0);
                cx.notify();
            })
            .ok();
        });
    }
}

impl RenderOnce for LastSeen {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { id, model, recipe, radius, has_mark } = self;
        let state = window.use_keyed_state(ElementId::NamedChild(Arc::new(id.clone()), "last".into()), cx, |_, cx| Found::new(cx));
        let (image, shown) = state.update(cx, |state, cx| {
            state.look(&recipe, &model, cx);
            (state.image.clone(), state.shown.now(window))
        });
        let image = image.map(|image| div().absolute().inset_0().opacity(shown * DIMMED).child(filling(image, radius)));
        let mark = has_mark.then(|| sign(Icon::CloudSlash, MISSING));
        div().id(id).relative().size_full().rounded(px(radius)).bg(theme::panel()).children(image).children(mark)
    }
}

/// A small one in the corner of a tile that says what is wrong with the picture.
pub(crate) fn sign(symbol: Icon, words: impl Into<SharedString>) -> impl IntoElement {
    let round = div().size(px(26.0)).rounded_full().flex().items_center().justify_center().bg(ground().opacity(0.62));
    let mark = div().id("missing").absolute().top(px(PLAY_SIGN_INSET)).left(px(PLAY_SIGN_INSET));
    tipped(mark.child(round.child(icon(symbol, 15.0).text_color(fg().opacity(0.9)))), words)
}

/// An image that covers its place.
fn filling(image: Arc<RenderImage>, radius: f32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |room, (), window, _| {
            let shape = image.size(0);
            let aspect = shape.width.0 as f32 / shape.height.0.max(1) as f32;
            let high = f32::from(room.size.height).max(f32::from(room.size.width) / aspect);
            let full = size(px(high * aspect), px(high));
            let whole = Bounds::new(room.center() - point(full.width / 2.0, full.height / 2.0), full);
            let corners = Corners::all(px(radius)).clamp_radii_for_quad_size(room.size);
            window.paint_image(room, whole, corners, image.clone(), 0, false).ok();
        },
    )
    .size_full()
}
