use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    path::Path,
    time::Duration,
};

use freshcoat_kit::{
    DesktopState, Dice, Mode, Picture, PictureID, Recipe, ShuffleOptions, Shuffler, Taste, WallpaperCollection, WallpaperFolder,
};
use freshcoat_model::{Like, Navigator, Route, WallpaperModel, fixtures, fixtures::Fixture};
use freshcoat_styles::StylesPage;
use gpui::{AppContext, AsyncApp, Context, Entity};

/// 5 across and 3 down.
pub const WINDOW: (f32, f32) = (1728.0, 1080.0);
pub const ROUND: usize = 15;

/// The page over the Library, on the samples. Nothing was done yet.
pub struct Stand {
    pub model: Entity<WallpaperModel>,
    pub navigator: Entity<Navigator>,
    page: RefCell<Option<Entity<StylesPage>>>,
    pub folder: WallpaperFolder,
    pub cx: AsyncApp,
}

/// All that somebody could find in the library, in the app or on disk, and what is on.
#[derive(Clone, Debug, PartialEq)]
pub struct Whole {
    pub pictures: BTreeMap<PictureID, (String, Recipe)>,
    pub collections: BTreeMap<String, WallpaperCollection>,
    pub deleted: BTreeSet<String>,
    pub state: DesktopState,
}

impl Drop for Stand {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.folder.root).ok();
    }
}

fn whole<'a>(
    pictures: impl Iterator<Item = &'a Picture>,
    collections: impl Iterator<Item = &'a WallpaperCollection>,
    deleted: BTreeSet<String>,
    state: DesktopState,
) -> Whole {
    let plain = |own: &WallpaperCollection| WallpaperCollection { updated_at: own.created_at, ..own.clone() };
    Whole {
        pictures: pictures.map(|own| (own.id.clone(), (own.name.clone(), own.recipe.clone()))).collect(),
        collections: collections.map(|own| (own.id.clone(), plain(own))).collect(),
        deleted,
        state,
    }
}

impl Stand {
    pub fn new(cx: AsyncApp) -> Self {
        let displays = std::rc::Rc::new(|| fixtures::displays().into_iter().take(1).collect());
        let fixture = Fixture { displays, has_mac_wallpapers: false, ..Fixture::default() };
        let (model, navigator, folder) = cx.update(|cx| {
            let model = fixture.model(cx);
            let folder = model.read(cx).folder.clone();
            (model, cx.new(Navigator::new), folder)
        });
        Self { model, navigator, page: RefCell::default(), folder, cx }
    }

    /// With the page open and these dice.
    pub fn open(like: Like, cx: AsyncApp) -> Self {
        let stand = Self::new(cx);
        stand.visit(like, WINDOW);
        stand
    }

    pub fn visit(&self, like: Like, size: (f32, f32)) {
        let page = self.cx.update(|cx| {
            self.navigator.update(cx, |navigator, cx| {
                navigator.open(Route::LIBRARY, cx);
                navigator.open(Route::Styles(like), cx);
            });
            cx.new(|cx| StylesPage::for_window(self.model.clone(), self.navigator.clone(), size, cx))
        });
        *self.page.borrow_mut() = Some(page);
        self.page(|page, _| page.seed(7));
    }

    /// Another page on top of this one, which stays.
    pub fn open_over(&self, route: Route) {
        self.cx.clone().update_entity(&self.navigator, |navigator, cx| navigator.open(route, cx));
    }

    /// The window lets go of a page that isn't open any more.
    pub fn leave(&self) {
        while matches!(self.route(), Route::Styles(_)) {
            self.back();
        }
        self.drop_page();
    }

    pub fn drop_page(&self) {
        let page = self.page.borrow_mut().take();
        self.cx.update(|_| drop(page));
    }

    pub fn page<T>(&self, f: impl FnOnce(&mut StylesPage, &mut Context<StylesPage>) -> T) -> T {
        let page = self.page.borrow().clone().expect("it is open");
        self.cx.clone().update_entity(&page, f)
    }

    pub fn go<T>(&self, f: impl FnOnce(&mut WallpaperModel, &mut Context<WallpaperModel>) -> T) -> T {
        self.cx.clone().update_entity(&self.model, f)
    }

    pub fn read<T>(&self, f: impl FnOnce(&WallpaperModel) -> T) -> T {
        self.go(|model, _| f(model))
    }

    pub async fn wait(&self, milliseconds: u64) {
        self.cx.background_executor().timer(Duration::from_millis(milliseconds)).await;
    }

    // What a hand does ------------------------------------------------------------------------------------------------

    pub fn pick(&self, style: &str) {
        assert!(self.page(|page, cx| page.pick_style(style, false, cx)), "there is a style {style}");
    }

    pub fn click(&self, round: usize, tile: usize) {
        self.page(|page, cx| page.press_tile(round, tile, cx));
    }

    pub fn more(&self) {
        self.page(|page, cx| page.press_more(cx));
    }

    pub fn take_all(&self) {
        self.page(|page, cx| page.press_all(cx));
    }

    pub fn pull(&self, tiles: &[(usize, usize)]) {
        self.page(|page, cx| page.pull(tiles, cx));
    }

    pub fn let_go(&self) {
        self.page(|page, cx| page.let_go(cx));
    }

    pub fn undo(&self) -> bool {
        self.go(|model, cx| model.undo(cx))
    }

    pub fn redo(&self) -> bool {
        self.go(|model, cx| model.redo(cx))
    }

    pub fn back(&self) {
        self.cx.clone().update_entity(&self.navigator, |navigator, cx| navigator.back(cx));
    }

    // What is there ---------------------------------------------------------------------------------------------------

    pub fn route(&self) -> Route {
        self.cx.clone().update_entity(&self.navigator, |navigator, _| navigator.current().clone())
    }

    pub fn back_title(&self) -> Option<String> {
        self.cx.update(|cx| self.navigator.read(cx).back_title(&self.model, cx)).map(|title| title.to_string())
    }

    pub fn tile(&self, round: usize, tile: usize) -> (String, Recipe, bool) {
        self.page(|page, _| page.round(round)[tile].clone())
    }

    /// Which tiles of a round are taken.
    pub fn taken(&self, round: usize) -> Vec<usize> {
        let all = self.page(|page, _| page.round(round));
        all.iter().enumerate().filter(|(_, (.., is_taken))| *is_taken).map(|(at, _)| at).collect()
    }

    /// The collection the page adds to, as it is in the library.
    pub fn made(&self) -> Option<WallpaperCollection> {
        let id = self.page(|page, _| page.collection().map(str::to_owned))?;
        self.read(|model| model.collection(&id).cloned())
    }

    pub fn own(&self, id: &str) -> WallpaperCollection {
        self.read(|model| model.collection(id).cloned()).unwrap_or_else(|| panic!("no collection {id}"))
    }

    pub fn picture(&self, id: &str) -> Option<Picture> {
        self.read(|model| model.picture(id).cloned())
    }

    /// The pictures of a collection as name and recipe, in its order.
    pub fn inside(&self, own: &WallpaperCollection) -> Vec<(String, Recipe)> {
        own.pictures.iter().map(|id| self.picture(id).map(|own| (own.name, own.recipe)).expect("it is in the library")).collect()
    }

    pub fn taste(&self) -> Taste {
        self.read(|model| model.taste().clone())
    }

    pub fn undo_title(&self) -> Option<String> {
        self.read(|model| model.undo_title()).map(|title| title.to_string())
    }

    /// What the app has. What is on disk has to say the same.
    #[track_caller]
    pub fn whole(&self) -> Whole {
        let (shown, now) = self.read(|model| {
            let deleted = model.recently_deleted().iter().map(|gone| gone.id().to_owned()).collect();
            (whole(model.pictures().values(), model.collections().iter(), deleted, model.state().clone()), model.now())
        });
        let (pictures, collections) = (self.folder.all_pictures(), self.folder.all_collections());
        let gone = pictures.iter().filter(|own| own.can_come_back(now)).map(|own| own.id.clone());
        let gone = gone.chain(collections.iter().filter(|own| own.can_come_back(now)).map(|own| own.id.clone())).collect();
        let kept = (pictures.iter().filter(|own| own.deleted_at.is_none()), collections.iter().filter(|own| own.deleted_at.is_none()));
        let stored = whole(kept.0, kept.1, gone, self.folder.read_state());
        assert!(stored == shown, "the files say something else than the app");
        shown
    }

    // What was there before -------------------------------------------------------------------------------------------

    /// Two pictures of one's own in a collection of their own.
    pub fn mine(&self) -> (String, Vec<PictureID>) {
        self.go(|model, cx| {
            let fresh = Shuffler::recipes(2, &ShuffleOptions::default(), &mut Dice::new(11));
            let ids: Vec<_> = fresh.iter().map(|recipe| model.keep(recipe, None, None, cx).id).collect();
            (model.new_collection("Mine", ids.clone(), Mode::Interval, cx).id, ids)
        })
    }
}

/// Every file of a folder, byte by byte.
pub fn files(folder: &Path) -> BTreeMap<String, Vec<u8>> {
    let all = std::fs::read_dir(folder).into_iter().flatten().flatten();
    all.filter_map(|file| Some((file.file_name().to_string_lossy().into_owned(), std::fs::read(file.path()).ok()?))).collect()
}
