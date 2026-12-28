//! Drawn pictures as gpui images. One is held by whoever shows it. For a while longer it stays here, so the page before is
//! there at once when you go back. gpui keeps its own copy of the pixels in graphics memory, which goes as soon as nobody
//! shows the image any more.

use std::{
    collections::HashMap,
    sync::{Arc, Weak},
    time::Duration,
};

use freshcoat_kit::{PixelSize, Recipe, Rect};
use freshcoat_render::{Drawn, PictureCache};
use freshcoat_ui::{Follow, Motion};
use gpui::{
    AnyElement, App, Bounds, Corners, Edges, Global, IntoElement, ParentElement, Pixels, RenderImage, Styled, Task, Window, WindowId,
    canvas, div, point, px, size,
};
use image::{Frame, RgbaImage};

use super::{
    picture_view::BESIDE,
    sheet::{Sheet, begins},
};

/// The images on screen and the last ones that were: two views of one picture share it.
#[derive(Default)]
pub struct Images {
    /// By the drawing, for as long as somebody else holds them.
    shared: HashMap<u64, Weak<RenderImage>>,
    /// By the name of the drawing. They have left `PictureCache`: no picture is in memory twice.
    kept: HashMap<String, Kept>,
    /// Images of work in hand. Nobody comes back for them, but they take room on screen.
    passing: Vec<Weak<Sheet>>,
    /// Reads what is lost once more, for whoever goes back.
    reading: Option<Task<()>>,
    turn: u64,
    tidying: Option<Task<()>>,
    /// Something changed since the tidying began.
    is_stirred: bool,
    emptying: Option<Task<()>>,
}

struct Kept {
    sheet: Arc<Sheet>,
    used: u64,
    /// It was on screen, not only near it.
    was_seen: bool,
    /// gpui has a copy, or may have one.
    is_uploaded: bool,
    /// Where it can be read from again.
    cache: Option<Arc<PictureCache>>,
}

impl Kept {
    fn is_shown(&self) -> bool {
        Arc::strong_count(&self.sheet) > 1
    }
}

impl Global for Images {}

/// Bytes of the images on screen together with the ones that wait for you to come back: a picture of the whole window, and
/// every cover on Collections in a window of 1728 × 1080 points.
const ROOM: usize = 128 * 1_048_576;
/// So many wait at least: Home, or one picture of the whole window.
const LEAST: usize = 32 * 1_048_576;
/// What waits beyond that is lent to the kernel and costs nothing. A whole day in pictures of the window's size.
const SPARE: usize = 192 * 1_048_576;
/// Longer than a page takes to fade over the one before, which is what makes most images spare.
const TIDY: Duration = Duration::from_millis(400);

impl Images {
    /// The image of a drawing somebody else keeps, made from a copy of its pixels when nobody shows it yet.
    pub fn of(drawn: &Drawn, cx: &mut App) -> Option<Arc<RenderImage>> {
        let shared = &mut cx.default_global::<Self>().shared;
        if let Some(there) = shared.get(&drawn.id).and_then(Weak::upgrade) {
            return Some(there);
        }
        let pixels = RgbaImage::from_raw(drawn.width as u32, drawn.height as u32, drawn.bgra.to_vec())?;
        let image = Arc::new(RenderImage::new([Frame::new(pixels)]));
        shared.retain(|_, image| image.strong_count() > 0);
        shared.insert(drawn.id, Arc::downgrade(&image));
        Some(image)
    }

    /// The image of a picture that is in memory and that this window can paint. Cheap enough to ask while drawing a page.
    /// `is_stored` as in `keep`.
    pub(super) fn known(
        cache: &Arc<PictureCache>,
        recipe: &Recipe,
        size: PixelSize,
        is_stored: bool,
        window: Option<WindowId>,
        cx: &mut App,
    ) -> Option<Arc<Sheet>> {
        let key = PictureCache::key(recipe, size);
        if let Some(kept) = cx.default_global::<Self>().kept.get(&key) {
            if !kept.sheet.is_there(window) {
                cx.default_global::<Self>().kept.remove(&key);
                return None;
            }
            let sheet = kept.sheet.clone();
            Self::hold(key, &sheet, None, cx);
            return Some(sheet);
        }
        let sheet = Sheet::new(&cache.known_key(&key)?)?;
        Some(Self::keep(key, sheet, cache, is_stored, cx))
    }

    /// `key` is what `PictureCache` calls the drawing, and `is_stored` whether it is on disk too. Another place may have been
    /// quicker with the same picture: then it is that one from here on.
    pub(super) fn keep(key: String, sheet: Arc<Sheet>, cache: &Arc<PictureCache>, is_stored: bool, cx: &mut App) -> Arc<Sheet> {
        cache.hand_over(&key);
        let there = cx.default_global::<Self>().kept.get(&key).filter(|kept| kept.sheet.wake()).map(|kept| kept.sheet.clone());
        let sheet = there.unwrap_or(sheet);
        if cx.default_global::<Self>().emptying.is_none() {
            let emptied = cache.emptied();
            let emptying = cx.spawn(async move |cx| {
                while emptied.recv().await.is_ok() {
                    cx.update(Self::let_go);
                }
            });
            cx.default_global::<Self>().emptying = Some(emptying);
        }
        Self::hold(key, &sheet, is_stored.then(|| cache.clone()), cx);
        sheet
    }

    /// Keeps an image for whoever comes back for it.
    pub(super) fn hold(name: String, sheet: &Arc<Sheet>, cache: Option<Arc<PictureCache>>, cx: &mut App) {
        let images = cx.default_global::<Self>();
        images.turn += 1;
        let used = images.turn;
        match images.kept.values_mut().find(|kept| Arc::ptr_eq(&kept.sheet, sheet)) {
            Some(kept) => (kept.used, kept.is_uploaded) = (used, true),
            None => _ = images.kept.insert(name, Kept { sheet: sheet.clone(), used, was_seen: false, is_uploaded: true, cache }),
        }
        Self::stir(cx);
    }

    /// For a view that can't paint it any more: the next one who asks gets another.
    pub(super) fn forget(sheet: &Arc<Sheet>, cx: &mut App) {
        cx.default_global::<Self>().kept.retain(|_, kept| !Arc::ptr_eq(&kept.sheet, sheet));
    }

    /// Counts one that only its view holds.
    pub(super) fn pass(sheet: &Arc<Sheet>, cx: &mut App) {
        cx.default_global::<Self>().passing.push(Arc::downgrade(sheet));
        Self::stir(cx);
    }

    /// `keep` for one that was drawn ahead: the pages you saw matter more.
    pub(super) fn ahead(key: String, sheet: Arc<Sheet>, cache: &Arc<PictureCache>, cx: &mut App) {
        Self::keep(key.clone(), sheet, cache, true, cx);
        if let Some(kept) = cx.default_global::<Self>().kept.get_mut(&key) {
            kept.used = 0;
        }
    }

    /// Lets go of what nobody shows. `PictureCache::empty_memory` does it too.
    pub fn let_go(cx: &mut App) {
        Self::trim(0, 0, cx);
        cx.default_global::<super::wash::Made>().clear();
    }

    /// Something is on its way or was painted anew.
    pub(super) fn stir(cx: &mut App) {
        let images = cx.default_global::<Self>();
        images.is_stirred = true;
        if images.tidying.is_some() {
            return;
        }
        let tidying = cx.spawn(async move |cx| {
            loop {
                cx.background_executor().timer(TIDY).await;
                let goes_on = cx.update(|cx| {
                    let goes_on = std::mem::take(&mut cx.default_global::<Self>().is_stirred);
                    Self::trim(LEAST, SPARE, cx);
                    if !goes_on && let Some(done) = cx.default_global::<Self>().tidying.take() {
                        done.detach();
                    }
                    goes_on
                });
                if !goes_on {
                    return;
                }
            }
        });
        cx.default_global::<Self>().tidying = Some(tidying);
    }

    /// What nobody shows leaves graphics memory, and what is more than `limit` of it goes for good, the oldest first. At
    /// least `own` bytes of it aren't lent.
    fn trim(own: usize, limit: usize, cx: &mut App) {
        let images = cx.default_global::<Self>();
        images.passing.retain(|sheet| sheet.strong_count() > 0);
        let passing = images.passing.iter().filter_map(Weak::upgrade).map(|sheet| sheet.pixels().len());
        let (mut spare, mut shown, mut is_missing) = (Vec::new(), passing.sum(), false);
        for (name, kept) in &mut images.kept {
            let bytes = kept.sheet.pixels().len();
            if kept.is_shown() {
                shown += bytes;
                (kept.used, kept.was_seen, kept.is_uploaded) = (images.turn, kept.sheet.is_painted(), true);
                if !kept.was_seen {
                    is_missing |= !kept.sheet.wake();
                } else if kept.cache.is_some() {
                    kept.sheet.lend();
                }
            } else {
                spare.push(((kept.used, kept.was_seen), name.clone(), bytes));
            }
        }
        spare.sort_unstable_by_key(|(used, ..)| std::cmp::Reverse(*used));
        let own = if own > 0 { own.max(ROOM.saturating_sub(shown)) } else { 0 };
        let (mut total, mut unseen, mut lost) = (0, Vec::new(), Vec::new());
        for (_, name, bytes) in spare {
            total += bytes;
            if total > limit {
                images.kept.remove(&name);
                continue;
            }
            let Some(kept) = images.kept.get_mut(&name) else { continue };
            if std::mem::take(&mut kept.is_uploaded) {
                unseen.push(kept.sheet.clone());
            }
            if total > own {
                kept.sheet.lend();
            } else if !kept.sheet.wake() {
                match &kept.cache {
                    Some(cache) => lost.push((name, cache.clone())),
                    None => _ = images.kept.remove(&name),
                }
            }
        }
        for sheet in unseen {
            sheet.unload(None, cx);
        }
        Self::read(lost, cx);
        // Somebody holds one that only the page before could paint. The next frame finds out.
        if is_missing {
            cx.refresh_windows();
        }
    }

    fn read(lost: Vec<(String, Arc<PictureCache>)>, cx: &mut App) {
        if lost.is_empty() || cx.default_global::<Self>().reading.is_some() {
            return;
        }
        let reading = cx.spawn(async move |cx| {
            // Meanwhile somebody may have come back, or gone on.
            let is_wanted = |name: &str, cx: &mut App| {
                let kept = cx.default_global::<Self>().kept.get(name);
                kept.is_some_and(|kept| !kept.is_shown() && !kept.sheet.wake())
            };
            for (name, cache) in lost {
                if !cx.update(|cx| is_wanted(&name, cx)) {
                    continue;
                }
                let key = name.clone();
                let read = async move { cache.read_again(&key).as_ref().and_then(Sheet::new) };
                let read = cx.background_executor().spawn(read).await;
                cx.update(|cx| {
                    if !is_wanted(&name, cx) {
                        return;
                    }
                    let kept = &mut cx.default_global::<Self>().kept;
                    match (read, kept.get_mut(&name)) {
                        (Some(sheet), Some(kept)) => kept.sheet = sheet,
                        _ => _ = kept.remove(&name),
                    }
                });
            }
            cx.update(|cx| {
                if let Some(done) = cx.default_global::<Self>().reading.take() {
                    done.detach();
                }
                Self::stir(cx);
            });
        });
        cx.default_global::<Self>().reading = Some(reading);
    }

    /// How many are held, and their bytes. In graphics memory each that is shown takes as much again.
    pub fn held(cx: &App) -> (usize, usize) {
        let Some(images) = cx.try_global::<Self>() else { return (0, 0) };
        let shared = images.shared.values().filter_map(Weak::upgrade).map(|image| image.as_bytes(0).map_or(0, <[u8]>::len));
        let held: Vec<_> = shared.chain(images.kept.values().map(|kept| kept.sheet.pixels().len())).collect();
        (held.len(), held.iter().sum())
    }
}

/// How an image lies in the place it is shown in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Fit {
    pub radius: f32,
    /// The part of the picture that is shown, in shares. The rest is cut off, and what still doesn't fit in the place's shape.
    pub part: Rect,
    /// 0 is the picture, 1 is one that waits: pale and grey.
    pub waits: f32,
}

impl Default for Fit {
    fn default() -> Self {
        Self { radius: 0.0, part: Rect::new(0.0, 0.0, 1.0, 1.0), waits: 0.0 }
    }
}

impl Fit {
    /// Where the whole image goes so that `part` of it covers `room`.
    pub fn cover(&self, room: Bounds<Pixels>, aspect: f32) -> Bounds<Pixels> {
        let (width, height) = (f32::from(room.size.width), f32::from(room.size.height));
        let (part_width, part_height) = (self.part.width.max(0.01) as f32, self.part.height.max(0.01) as f32);
        let whole = (height / part_height).max(width / part_width / aspect);
        let full = size(px(whole * aspect), px(whole));
        let middle = point(full.width * self.part.mid_x() as f32, full.height * self.part.mid_y() as f32);
        Bounds::new(room.center() - middle, full)
    }

    /// How high the whole image is, in points, when it covers `room`.
    pub fn height(&self, room: gpui::Size<Pixels>, aspect: f32) -> f32 {
        f32::from(self.cover(Bounds::new(point(px(0.0), px(0.0)), room), aspect).size.height)
    }

    pub fn paint(&self, room: Bounds<Pixels>, sheet: &Sheet, is_grey: bool, window: &mut Window) {
        // Painting is what brings an image to graphics memory, also where the page is cut off. One that just was on screen
        // stays there for a moment.
        let (seen, beside) = (window.content_mask().bounds, window.viewport_size().map(|side| side * BESIDE));
        let near = Edges { top: beside.height, bottom: beside.height, left: beside.width, right: beside.width };
        let is_seen = seen.intersects(&room);
        if !is_seen && !seen.extend(near).intersects(&room) {
            return;
        }
        let Some(image) = sheet.painted(is_seen, window) else { return };
        let drawn = image.size(0);
        let aspect = drawn.width.0 as f32 / drawn.height.0.max(1) as f32;
        let corners = Corners::all(px(self.radius)).clamp_radii_for_quad_size(room.size);
        window.paint_image(room, self.cover(room, aspect), corners, image, 0, is_grey).ok();
    }
}

struct Layer {
    sheet: Arc<Sheet>,
    shown: Follow,
}

/// Images over each other: the newest fades in over the ones before, and those go once it is there.
pub(super) struct Layers {
    stack: Vec<Layer>,
    pub motion: Motion,
}

impl Layers {
    const MOST: usize = 4;

    pub fn new(motion: Motion) -> Self {
        Self { stack: Vec::new(), motion }
    }

    pub fn is_empty(&self) -> bool {
        self.stack.is_empty()
    }

    pub fn top(&self) -> Option<&Arc<Sheet>> {
        self.stack.last().map(|layer| &layer.sheet)
    }

    pub fn clear(&mut self) {
        self.stack.clear();
    }

    /// The top one if this window can't paint it any more. Then nothing is left here.
    pub fn lost(&mut self, window: &Window) -> Option<Arc<Sheet>> {
        let lost = self.top().filter(|top| !top.is_there(Some(window.window_handle().window_id()))).cloned();
        if lost.is_some() {
            self.clear();
        }
        lost
    }

    pub fn put(&mut self, sheet: Arc<Sheet>, fades: bool) {
        if self.top().is_some_and(|top| Arc::ptr_eq(top, &sheet)) {
            return;
        }
        let mut shown = Follow::new(1.0, self.motion);
        if fades {
            shown.snap(0.0);
            shown.to(1.0);
            let extra = (self.stack.len() + 1).saturating_sub(Self::MOST);
            self.stack.drain(..extra);
        } else if self.stack.last().is_some_and(|top| top.shown.is_moving()) {
            // The steps of a drag while a jump still fades in: it goes on fading, with the newest picture.
            if let Some(top) = self.stack.last_mut() {
                top.sheet = sheet;
            }
            return;
        } else {
            self.stack.clear();
        }
        self.stack.push(Layer { sheet, shown });
    }

    /// The images and how much each is there, the lowest first.
    pub fn shown(&mut self, window: &Window) -> Vec<(Arc<Sheet>, f32)> {
        let shown: Vec<f32> = self.stack.iter_mut().map(|layer| layer.shown.now(window)).collect();
        let covered = shown.iter().rposition(|shown| *shown >= 1.0).unwrap_or(0);
        self.stack.drain(..covered);
        self.stack.iter().map(|layer| layer.sheet.clone()).zip(shown[covered..].iter().copied()).collect()
    }

    pub fn elements(&mut self, fit: Fit, window: &Window) -> Vec<AnyElement> {
        let pale = 1.0 - 0.8 * fit.waits;
        self.shown(window).iter().flat_map(|(image, shown)| layer_elements(image, fit, shown * pale)).collect()
    }
}

fn layer_elements(image: &Arc<Sheet>, fit: Fit, opacity: f32) -> impl Iterator<Item = AnyElement> + use<> {
    let sheet = |is_grey: bool, opacity: f32| {
        let image = image.clone();
        let paint = canvas(|_, window, _| begins(window), move |room, (), window, _| fit.paint(room, &image, is_grey, window)).size_full();
        div().absolute().inset_0().opacity(opacity).child(paint).into_any_element()
    };
    // A grey copy at 60 % leaves 40 % of the colour.
    let grey = (fit.waits > 0.0).then(|| sheet(true, opacity * 0.6 * fit.waits));
    [Some(sheet(false, opacity)), grey].into_iter().flatten()
}
