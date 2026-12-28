use std::{path::PathBuf, rc::Rc, sync::Arc};

use freshcoat_kit::{
    CollectionID, Dice, PhotoBase, PhotoBaseSource, Picture as Kept, Recipe, ShuffleOptions, Shuffler, WallpaperCollection,
};
use freshcoat_model::{PhotoInHand, WallpaperModel, fixtures::Fixture};
use freshcoat_shuffle::{Key, Picture, ShuffleWall, Verdict, WallPainter, WallTile};
use gpui::{App, AppContext, AsyncApp, Context, Entity, RenderImage};
use image::{Frame, RgbaImage};

pub const POSTERS: &str = "starter-posters";
pub const GLASS: &str = "starter-glass-works";

/// A picture of one pixel.
pub fn pixel() -> Picture {
    Arc::new(RenderImage::new([Frame::new(RgbaImage::new(1, 1))]))
}

pub fn photo(file: &str, name: &str) -> PhotoInHand {
    PhotoInHand::new(PhotoBase::new(PhotoBaseSource::File(file.into())), name)
}

pub fn lone_tree() -> PhotoInHand {
    photo("a.jpg", "Lone Tree")
}

/// A model and a wall over it.
pub struct Desk {
    pub model: Entity<WallpaperModel>,
    pub wall: Entity<ShuffleWall>,
    pub cx: AsyncApp,
    folder: PathBuf,
}

impl Drop for Desk {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.folder).ok();
    }
}

impl Desk {
    pub fn new(cx: AsyncApp) -> Self {
        Self::with(WallPainter::new(Rc::new(|_, _, _, _| Box::pin(async { Ok(pixel()) }))), cx)
    }

    /// One picture after the other.
    pub fn single(cx: AsyncApp) -> Self {
        let mut desk = Self::new(cx);
        desk.wall = desk.cx.update(|cx| {
            let painter = cx.new(|_| WallPainter::new(Rc::new(|_, _, _, _| Box::pin(async { Ok(pixel()) }))));
            cx.new(|cx| ShuffleWall::new(painter, cx).single())
        });
        desk.go(|wall, _| wall.dice = Dice::new(3));
        desk
    }

    pub fn with(painter: WallPainter, cx: AsyncApp) -> Self {
        let fixture = Fixture { displays: Rc::new(Vec::new), showing: None, place: None, has_mac_wallpapers: false, ..Fixture::default() };
        let model = cx.update(|cx| fixture.model(cx));
        let wall = cx.update(|cx| {
            let painter = cx.new(|_| painter);
            cx.new(|cx| ShuffleWall::new(painter, cx))
        });
        let folder = cx.read_entity(&model, |model, _| model.folder.root.clone());
        let desk = Self { model, wall, cx, folder };
        desk.go(|wall, _| wall.dice = Dice::new(3));
        desk
    }

    pub fn go<T>(&self, f: impl FnOnce(&mut ShuffleWall, &mut Context<ShuffleWall>) -> T) -> T {
        self.cx.clone().update_entity(&self.wall, f)
    }

    pub fn read<T>(&self, f: impl FnOnce(&ShuffleWall) -> T) -> T {
        self.go(|wall, _| f(wall))
    }

    pub fn model<T>(&self, f: impl FnOnce(&mut WallpaperModel, &mut Context<WallpaperModel>) -> T) -> T {
        self.cx.clone().update_entity(&self.model, f)
    }

    pub fn both<T>(&self, f: impl FnOnce(&mut ShuffleWall, &Entity<WallpaperModel>, &mut App) -> T) -> T {
        self.go(|wall, cx| f(wall, &self.model, cx))
    }

    pub fn arrive(&self, photo: Option<PhotoInHand>) {
        self.go(|wall, _| wall.arrive(photo));
    }

    pub fn shuffle(&self) {
        self.go(|wall, _| wall.shuffle());
    }

    pub fn change(&self, edit: impl FnOnce(&mut ShuffleOptions)) {
        self.go(|wall, _| wall.change(edit));
    }

    pub fn press(&self, key: Key) -> bool {
        self.both(|wall, model, cx| wall.press(key, model, cx))
    }

    pub fn answer(&self, verdict: Verdict) -> bool {
        self.both(|wall, model, cx| wall.answer(verdict, model, cx))
    }

    pub fn take_back(&self) -> Option<Verdict> {
        self.both(|wall, model, cx| wall.take_back(model, cx))
    }

    /// What "Try on" lets somebody go through.
    pub fn others(&self) -> Vec<Recipe> {
        let one = self.read(|wall| wall.one().cloned()).expect("a picture");
        self.both(|wall, model, cx| wall.to_try(&one, model.read(cx)).others.into_iter().map(|(_, recipe)| recipe).collect())
    }

    pub fn tile(&self, index: usize) -> WallTile {
        self.read(|wall| wall.tiles()[index].clone())
    }

    pub fn keep(&self, index: usize) -> WallTile {
        let tile = self.tile(index);
        self.both(|wall, model, cx| wall.keep(&tile, model, cx));
        tile
    }

    pub fn keep_into(&self, id: &str) {
        self.cx.update(|cx| ShuffleWall::keep_into(&self.wall, Some(id.into()), &self.model, cx));
    }

    pub fn keep_nowhere_else(&self) {
        self.cx.update(|cx| ShuffleWall::keep_into(&self.wall, None, &self.model, cx));
    }

    /// What is said, and what its button would do.
    pub fn said(&self) -> Option<(String, String)> {
        let notice = self.model(|model, _| model.notice().cloned())?;
        Some((notice.text.to_string(), notice.action.map(|action| action.to_string()).unwrap_or_default()))
    }

    pub fn press_notice(&self) {
        self.model(|model, cx| model.perform_notice(cx));
    }

    pub fn take_out(&self, id: &str) {
        self.both(|wall, model, cx| wall.take_out(id, model, cx));
    }

    pub fn kept(&self) -> Vec<Kept> {
        self.both(|wall, model, cx| wall.kept(model.read(cx)).into_iter().cloned().collect())
    }

    pub fn kept_ids(&self) -> Vec<String> {
        self.kept().into_iter().map(|kept| kept.id).collect()
    }

    /// The library picture a tile was kept as.
    pub fn picture(&self, tile: &WallTile) -> Option<Kept> {
        self.both(|wall, model, cx| wall.picture(tile, model.read(cx)).cloned())
    }

    /// The library has this tile's picture without the wall's doing.
    pub fn has_already(&self, tile: &WallTile) -> String {
        self.model(|model, cx| model.keep(&tile.recipe, None, None, cx).id)
    }

    pub fn has_picture(&self, id: &str) -> bool {
        self.model(|model, _| model.picture(id).is_some())
    }

    pub fn collection(&self, id: &str) -> WallpaperCollection {
        self.model(|model, _| model.collection(id).cloned()).unwrap_or_else(|| panic!("no collection {id}"))
    }

    pub fn members(&self, id: &str) -> Vec<CollectionID> {
        self.collection(id).pictures
    }

    pub fn fresh(&self, count: usize) -> Vec<WallTile> {
        self.go(|wall, _| Shuffler::recipes(count, &ShuffleOptions::default(), &mut wall.dice).into_iter().map(WallTile::new).collect())
    }
}
