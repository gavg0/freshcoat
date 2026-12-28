use std::{cell::RefCell, collections::BTreeMap, path::PathBuf, rc::Rc, time::Duration};

use freshcoat_kit::{
    DesktopState, Dice, DisplayInfo, Mode, Picture, PictureID, Recipe, Showing, ShuffleOptions, Shuffler, WallpaperCollection,
};
use freshcoat_library::{LibraryPage, What};
use freshcoat_model::{Navigator, RecordingDriver, Route, WallpaperModel, fixtures, fixtures::Fixture};
use gpui::{AppContext, AsyncApp, Context, Entity};

/// The page on a library with eight pictures of your own, the first four of them in "Desk", which is on.
pub struct Stand {
    pub model: Entity<WallpaperModel>,
    pub page: Entity<LibraryPage>,
    pub navigator: Entity<Navigator>,
    pub driver: Rc<RecordingDriver>,
    pub displays: Rc<RefCell<Vec<DisplayInfo>>>,
    pub ids: Vec<PictureID>,
    pub desk: String,
    pub cx: AsyncApp,
}

/// Everything that must be as it was after an Undo. When something was saved last isn't part of it.
#[derive(Debug, PartialEq)]
pub struct Whole {
    pub pictures: BTreeMap<PictureID, (String, Recipe)>,
    pub collections: BTreeMap<String, WallpaperCollection>,
    pub state: DesktopState,
}

impl Drop for Stand {
    fn drop(&mut self) {
        std::fs::remove_dir_all(self.read(|model| model.folder.root.clone())).ok();
    }
}

impl Stand {
    /// `displays`: how many of the three are connected.
    pub fn new(displays: usize, cx: AsyncApp) -> Self {
        let mut all = fixtures::displays();
        all.truncate(displays);
        let displays = Rc::new(RefCell::new(all));
        let shown = displays.clone();
        let fixture = Fixture { displays: Rc::new(move || shown.borrow().clone()), has_mac_wallpapers: false, ..Fixture::default() };
        let (model, navigator, page, ids, desk) = cx.update(|cx| {
            let model = fixture.model(cx);
            let (ids, desk) = model.update(cx, |model, cx| {
                let fresh = Shuffler::recipes(8, &ShuffleOptions::default(), &mut Dice::new(7));
                let ids: Vec<_> = fresh.iter().map(|recipe| model.keep(recipe, None, None, cx).id).collect();
                let desk = model.new_collection("Desk", ids[..4].to_vec(), Mode::Interval, cx).id;
                model.set(Showing::Collection(desk.clone()), None, cx);
                model.dismiss_notice(cx);
                (ids, desk)
            });
            let navigator = cx.new(Navigator::new);
            navigator.update(cx, |navigator, cx| navigator.open(Route::LIBRARY, cx));
            let page = cx.new(|cx| LibraryPage::build(model.clone(), navigator.clone(), cx));
            (model, navigator, page, ids, desk)
        });
        Self { model, page, navigator, driver: fixture.driver, displays, ids, desk, cx }
    }

    pub fn go<T>(&self, f: impl FnOnce(&mut WallpaperModel, &mut Context<WallpaperModel>) -> T) -> T {
        self.cx.clone().update_entity(&self.model, f)
    }

    pub fn read<T>(&self, f: impl FnOnce(&WallpaperModel) -> T) -> T {
        self.go(|model, _| f(model))
    }

    pub fn page<T>(&self, f: impl FnOnce(&mut LibraryPage, &mut Context<LibraryPage>) -> T) -> T {
        self.cx.clone().update_entity(&self.page, f)
    }

    pub fn pick(&self, showing: &Showing) {
        self.page(|page, cx| page.pick(Some(showing.clone()), cx));
    }

    pub fn picture(&self, at: usize) -> Showing {
        Showing::Picture(self.ids[at].clone())
    }

    pub fn desk(&self) -> Showing {
        Showing::Collection(self.desk.clone())
    }

    pub fn what(&self) -> (What, Option<Showing>) {
        self.page(|page, _| (page.shown().what, page.shown().showing.clone()))
    }

    pub fn on(&self, display: Option<&str>) -> Option<Showing> {
        self.read(|model| model.running(display).map(|running| running.showing.clone()))
    }

    pub fn whole(&self) -> Whole {
        self.read(|model| {
            let plain = |one: &WallpaperCollection| WallpaperCollection { updated_at: one.created_at, ..one.clone() };
            let picture = |(id, one): (&PictureID, &Picture)| (id.clone(), (one.name.clone(), one.recipe.clone()));
            Whole {
                pictures: model.pictures().iter().map(picture).collect(),
                collections: model.collections().iter().map(|one| (one.id.clone(), plain(one))).collect(),
                state: model.state().clone(),
            }
        })
    }

    pub fn own(&self, id: &str) -> WallpaperCollection {
        self.read(|model| model.collection(id).expect("it is there").clone())
    }

    pub fn undo(&self) {
        let has_way_back = self.read(|model| model.notice().is_some_and(|notice| notice.action.is_some()));
        assert!(has_way_back, "there is no Undo: {:?}", self.notice());
        self.go(|model, cx| model.perform_notice(cx));
    }

    pub fn notice(&self) -> Option<String> {
        self.read(|model| model.notice().map(|notice| notice.text.to_string()))
    }

    pub fn plug(&self, displays: usize) {
        let mut all = fixtures::displays();
        all.truncate(displays);
        *self.displays.borrow_mut() = all;
        self.go(|model, cx| model.refresh(cx));
    }

    /// A photo as it would come from Finder.
    pub fn photo(&self, name: &str, starter: &str) -> PathBuf {
        self.read(|model| {
            let to = std::env::temp_dir().join("freshcoat-library-drops").join(model.folder.root.file_name().expect("a name")).join(name);
            fixtures::photo_file(model, starter, &to).expect("a photo");
            to
        })
    }

    pub async fn until(&self, mut is_done: impl FnMut() -> bool) {
        for _ in 0..2000 {
            if is_done() {
                return;
            }
            self.cx.background_executor().timer(Duration::from_millis(5)).await;
        }
        panic!("it never happened");
    }

    /// Long enough for everything that is done in the background.
    pub async fn settle(&self) {
        self.cx.background_executor().timer(Duration::from_millis(400)).await;
    }
}
