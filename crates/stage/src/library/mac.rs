//! macOS's own wallpapers: which there are, their previews, and downloads from Apple that can be removed again.

use std::{collections::HashSet, path::PathBuf, sync::Arc};

use freshcoat_desktop::{DefaultWallpaper, DownloadState, WallpaperCatalogAsset};
use freshcoat_kit::{CollectionID, Mode};
use freshcoat_model::{Images, RingItem, WallpaperModel};
use freshcoat_ui::{FADE, Follow};
use gpui::{App, Context, Entity, Global, RenderImage, Task, WeakEntity, Window};

use super::{Library, Model};
use crate::page::StagePage;

/// A small picture of one, read in the background.
pub(crate) enum Preview {
    Loading(#[allow(dead_code)] Task<()>),
    There(Arc<RenderImage>, Follow),
    Missing,
}

impl Preview {
    pub fn image(&self) -> Option<Arc<RenderImage>> {
        if let Self::There(image, _) = self { Some(image.clone()) } else { None }
    }
}

impl Library {
    /// Finds out which there are. Known from before, that is there at once.
    pub fn look(&mut self, model: &Model, cx: &mut Context<StagePage>) {
        let mac = model.read(cx).mac.clone();
        if let Some(known) = mac.known() {
            self.scan = Some(known);
            return;
        }
        if self.looking.is_some() {
            return;
        }
        let looked = cx.background_executor().spawn(async move { mac.scan(false) });
        self.looking = Some(cx.spawn(async move |this, cx| {
            let scan = looked.await;
            this.update(cx, |own, cx| {
                own.library.scan = Some(scan);
                if let Some(task) = own.library.looking.take() {
                    task.detach();
                }
                cx.notify();
            })
            .ok();
        }));
    }

    /// A download came in or was removed, here or on a page that is gone: the scan the app has is a newer one.
    pub fn follow(&mut self, model: &WallpaperModel) {
        let arrivals = model.photo_arrivals();
        if self.scan.is_some() && self.arrivals != arrivals {
            self.scan = model.mac.known();
        }
        self.arrivals = arrivals;
    }
}

impl StagePage {
    pub(super) fn preview(&mut self, mac: &DefaultWallpaper, window: &Window, cx: &mut Context<Self>) -> Option<(Arc<RenderImage>, f32)> {
        if !self.library.previews.contains_key(&mac.id) {
            let preview = self.load_preview(mac, cx);
            self.library.previews.insert(mac.id.clone(), preview);
        }
        match self.library.previews.get_mut(&mac.id)? {
            Preview::There(image, shown) => Some((image.clone(), shown.now(window))),
            _ => None,
        }
    }

    fn load_preview(&self, mac: &DefaultWallpaper, cx: &mut Context<Self>) -> Preview {
        let Some(file): Option<PathBuf> = self.library.scan.as_ref().and_then(|scan| scan.previews.get(&mac.id).cloned()) else {
            return Preview::Missing;
        };
        let shelf = self.model.read(cx).mac.clone();
        if let Some(image) = shelf.known_preview(&file).and_then(|drawn| Images::of(&drawn, cx)) {
            return Preview::There(image, Follow::new(1.0, FADE));
        }
        let id = mac.id.clone();
        let read = cx.background_executor().spawn(async move { shelf.preview(&file) });
        Preview::Loading(cx.spawn(async move |this, cx| {
            let drawn = read.await;
            this.update(cx, |own, cx| {
                let image = drawn.and_then(|drawn| Images::of(&drawn, cx));
                let made = image.map_or(Preview::Missing, |image| {
                    let mut shown = Follow::new(0.0, FADE);
                    shown.to(1.0);
                    Preview::There(image, shown)
                });
                if let Some(Preview::Loading(task)) = own.library.previews.insert(id, made) {
                    task.detach();
                }
                cx.notify();
            })
            .ok();
        }))
    }

    /// From Apple's servers. When it is there it goes into the collection, but never into a day by itself.
    pub(super) fn download(&mut self, mac: &DefaultWallpaper, cx: &mut Context<Self>) {
        let Some(mut asset) = mac.download.clone() else { return };
        if let Some(url) = &self.loads_from {
            asset.url.clone_from(url);
        }
        load_mac(&self.model, &asset, &self.id, cx);
        cx.notify();
    }

    pub(crate) fn remove_download(&mut self, id: &str, cx: &mut Context<Self>) {
        let mac = self.model.read(cx).mac.clone();
        let name = self.library.scan.as_ref().and_then(|scan| scan.items.iter().find(|mac| mac.id == id)).map(|mac| mac.title.clone());
        let (id, name) = (id.to_owned(), name.unwrap_or_default());
        let removed = cx.background_executor().spawn({
            let id = id.clone();
            async move { mac.remove_download(&id) }
        });
        // The model's: it goes on when the page is left.
        self.model.update(cx, |_, cx| {
            cx.spawn(async move |model, cx| {
                let removed = removed.await;
                model.update(cx, |model, cx| told_of_removal(model, &id, &name, removed, cx)).ok();
            })
            .detach();
        });
    }
}

fn told_of_removal(model: &mut WallpaperModel, id: &str, name: &str, removed: std::io::Result<u64>, cx: &mut Context<WallpaperModel>) {
    let is_used = model.pictures().values().any(|picture| {
        let is_it = |photo: &freshcoat_kit::PhotoBase| photo.source == freshcoat_kit::PhotoBaseSource::Mac(id.to_owned());
        picture.deleted_at.is_none() && picture.recipe.photo().is_some_and(is_it)
    });
    match removed {
        Ok(freed) if is_used => {
            model.show(format!("Removed {name}, {} MB. Pictures of it are back when you download it again.", megabytes(freed)), cx)
        }
        Ok(freed) => model.show(format!("Removed {name}, {} MB", megabytes(freed)), cx),
        Err(error) => model.show_problem(format!("{name} couldn't be removed: {error}"), cx),
    }
    model.photos_changed(cx);
}

/// Files that came from Apple and aren't in the scan yet. The download itself is through then, so for as long as it takes
/// to look again only this knows of them.
#[derive(Default)]
struct Arriving(HashSet<String>);

impl Global for Arriving {}

/// What its badge says.
pub fn mac_state(model: &WallpaperModel, id: &str, cx: &App) -> Option<DownloadState> {
    let is_arriving = cx.try_global::<Arriving>().is_some_and(|arriving| arriving.0.contains(id));
    if is_arriving { Some(DownloadState::Loading(1.0)) } else { model.downloads.state(id) }
}

/// Downloads one of macOS's wallpapers from where `asset` says and puts it into the collection, whether or not its page is
/// still open then.
pub fn load_mac(model: &Entity<WallpaperModel>, asset: &WallpaperCatalogAsset, collection: &CollectionID, cx: &mut App) {
    let read = model.read(cx);
    if matches!(mac_state(read, &asset.id, cx), Some(DownloadState::Loading(_))) {
        return;
    }
    let (downloads, storage) = (read.downloads.clone(), read.folder.root.clone());
    let (model, id, collection, app) = (model.downgrade(), asset.id.clone(), collection.clone(), cx.to_async());
    downloads.start(asset, &storage, move |_| app.update(|cx| arrived(model, id, collection, cx)));
}

fn arrived(model: WeakEntity<WallpaperModel>, id: String, collection: CollectionID, cx: &mut App) {
    let Some(mac) = model.upgrade().map(|model| model.read(cx).mac.clone()) else { return };
    cx.default_global::<Arriving>().0.insert(id.clone());
    let looked = cx.background_executor().spawn(async move { drop(mac.scan(true)) });
    cx.spawn(async move |cx| {
        looked.await;
        cx.update(|cx| {
            cx.default_global::<Arriving>().0.remove(&id);
            model.update(cx, |model, cx| {
                model.photos_changed(cx);
                let picture = model.kept(&RingItem::Mac(id), cx);
                // Never into a day by itself: nobody said which light.
                if model.collection(&collection).is_some_and(|stored| stored.mode != Mode::Sun) {
                    model.add(&[picture], &collection, None, cx);
                }
            })
        })
        .ok();
    })
    .detach();
}

pub(super) fn megabytes(bytes: u64) -> u64 {
    (bytes / 1_000_000).max(1)
}
