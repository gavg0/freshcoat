use std::{cell::Cell, collections::BTreeMap, rc::Rc};

use freshcoat_desktop::LoginItemStatus;
use freshcoat_kit::{DesktopState, DesktopStatus, DesktopStatusDisplay, PhotoBase, Recipe, Showing};
use freshcoat_model::{RecordingDriver, WallpaperModel, fixtures::Fixture};
use freshcoat_welcome::{
    LoginSwitch,
    scene::{Said, Scene, Tick},
    scenes::start::Start,
};
use gpui::{
    AppContext, AsyncApp, Context, Entity, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, PlatformInput, Point, Size, Window,
    WindowHandle, WindowOptions, point,
};

pub const METAL: &str = "starter-liquid-metal";
pub const COATS: &str = "starter-coats";
pub const GLASS: &str = "starter-glass-works";

/// What macOS says about opening at login.
#[derive(Clone)]
pub struct Login {
    pub status: Rc<Cell<LoginItemStatus>>,
    pub refuses: Rc<Cell<bool>>,
}

/// The last scene with three displays, and nothing drawn: the window is never shown.
pub struct Stand {
    pub model: Entity<WallpaperModel>,
    pub driver: Rc<RecordingDriver>,
    pub desk: Entity<Start>,
    pub login: Login,
    window: WindowHandle<Start>,
    cx: AsyncApp,
}

impl Drop for Stand {
    fn drop(&mut self) {
        self.window.update(&mut self.cx, |_, window, _| window.remove_window()).ok();
        std::fs::remove_dir_all(self.read(|model| model.folder.root.clone())).ok();
    }
}

impl Stand {
    pub async fn new(showing: Option<Showing>, cx: AsyncApp) -> Self {
        let fixture = Fixture { showing, has_mac_wallpapers: false, has_samples: false, ..Fixture::default() };
        let model = cx.update(|cx| fixture.model(cx));
        Self::on(model, fixture.driver, cx).await
    }

    /// `driver` is only looked at when it is the model's.
    pub async fn on(model: Entity<WallpaperModel>, driver: Rc<RecordingDriver>, cx: AsyncApp) -> Self {
        let login = Login { status: Rc::new(Cell::new(LoginItemStatus::Off)), refuses: Rc::default() };
        let (now, set, refuses) = (login.status.clone(), login.status.clone(), login.refuses.clone());
        let switch = LoginSwitch {
            status: Rc::new(move || now.get()),
            set: Rc::new(move |on| {
                if refuses.get() {
                    return Err("Operation not permitted".to_owned());
                }
                set.set(if on { LoginItemStatus::On } else { LoginItemStatus::Off });
                Ok(())
            }),
        };
        let made = cx.update(|cx| {
            let options = WindowOptions { show: false, focus: false, ..Default::default() };
            let made = model.clone();
            cx.open_window(options, |window, cx| cx.new(|cx| Start::new(made, switch, window, cx)))
        });
        let window = made.await.expect("a window");
        let desk = window.entity(&cx).expect("still open");
        Self { model, driver, desk, login, window, cx }
    }

    pub fn go<T>(&self, f: impl FnOnce(&mut WallpaperModel, &mut Context<WallpaperModel>) -> T) -> T {
        self.cx.clone().update_entity(&self.model, f)
    }

    pub fn read<T>(&self, f: impl FnOnce(&WallpaperModel) -> T) -> T {
        self.go(|model, _| f(model))
    }

    pub fn desk<T>(&self, f: impl FnOnce(&mut Start, &mut Context<Start>) -> T) -> T {
        self.cx.clone().update_entity(&self.desk, f)
    }

    /// Whether it says that it is on, and whether Undo is there.
    pub fn says(&self) -> (bool, bool) {
        self.desk(|desk, cx| (desk.is_set(), desk.can_undo(cx)))
    }

    /// What a click on that strip does.
    pub fn choose(&self, id: &str) {
        self.desk(|desk, cx| desk.choose(id, cx));
    }

    /// A click on Undo, which is only there while the window rests on the scene.
    pub fn undo(&self) {
        self.frames(0.0, 0.0);
        self.desk(|desk, cx| desk.undo(cx));
    }

    /// So many seconds on the last scene, or on the way to it, frame by frame. What it says in the end.
    pub fn frames(&self, seconds: f32, off: f32) -> Said {
        const FRAME: f32 = 1.0 / 60.0;
        let step = |desk: &mut Start, window: &mut Window, cx: &mut Context<Start>| {
            let is_on = off == 0.0;
            let tick = Tick { dt: FRAME, view: window.viewport_size(), off, is_told: is_on, is_on, is_leaving: false };
            desk.step(&tick, window, cx)
        };
        let count = (seconds / FRAME).round().max(1.0) as usize;
        let frame = || self.window.update(&mut self.cx.clone(), step).expect("still open");
        (1..count).for_each(|_| _ = frame());
        let said = frame();
        self.draw();
        said
    }

    fn draw(&self) {
        let draw = |_: gpui::AnyView, window: &mut Window, cx: &mut gpui::App| {
            window.refresh();
            window.draw(cx).clear(cx);
        };
        gpui::AnyWindowHandle::from(self.window).update(&mut self.cx.clone(), draw).expect("still open");
    }

    fn hand(&self, event: PlatformInput) {
        let send = |_: gpui::AnyView, window: &mut Window, cx: &mut gpui::App| _ = window.dispatch_event(event, cx);
        gpui::AnyWindowHandle::from(self.window).update(&mut self.cx.clone(), send).expect("still open");
    }

    fn view(&self) -> Size<Pixels> {
        self.window.update(&mut self.cx.clone(), |_, window, _| window.viewport_size()).expect("still open")
    }

    /// Of a collection's column, a little above the floor.
    pub fn middle(&self, id: &str) -> [f32; 2] {
        let [left, right, top] = self.desk(|desk, _| desk.column(id)).expect("it has a column");
        [f32::midpoint(left, right), top.max(0.9)]
    }

    /// In shares of the window.
    fn at(&self, [x, y]: [f32; 2]) -> Point<Pixels> {
        let view = self.view();
        point(view.width * x, view.height * y)
    }

    pub fn moves(&self, to: [f32; 2]) {
        let position = self.at(to);
        self.hand(PlatformInput::MouseMove(MouseMoveEvent { position, ..Default::default() }));
        // The page does this.
        self.desk(|desk, cx| desk.point(Some(position), cx));
    }

    pub fn clicks(&self, at: [f32; 2]) {
        self.presses(at, false);
    }

    /// `is_first`: until then another app was in front.
    pub fn presses(&self, at: [f32; 2], is_first: bool) {
        let position = self.at(at);
        self.draw();
        self.hand(PlatformInput::MouseDown(MouseDownEvent { position, click_count: 1, first_mouse: is_first, ..Default::default() }));
        self.hand(PlatformInput::MouseUp(MouseUpEvent { position, click_count: 1, ..Default::default() }));
    }

    pub fn state(&self) -> DesktopState {
        let kept = self.read(|model| model.folder.read_state());
        assert_eq!(kept, self.read(|model| model.state().clone()), "what is kept is what is shown");
        kept
    }

    /// What each connected display shows.
    pub fn shows(&self) -> Vec<Option<String>> {
        let shown = |showing: &Showing| match showing {
            Showing::Collection(id) | Showing::Picture(id) => id.clone(),
        };
        self.read(|model| model.displays().iter().map(|display| model.running(Some(&display.id)).map(|now| shown(&now.showing))).collect())
    }

    /// Every picture of the collection waits for a photo that isn't on this Mac.
    pub fn loses_photos(&self, id: &str) {
        self.go(|model, cx| {
            for slot in model.collection(id).expect("it is there").shows() {
                let mut picture = model.picture(&slot.picture).expect("it is there").clone();
                picture.recipe = Recipe::plain(PhotoBase::file("gone.jpg"));
                assert!(model.save_picture(&picture, cx));
            }
        });
    }

    /// The small line under the title.
    pub fn note(&self) -> Option<String> {
        self.desk(|desk, _| desk.note().map(|note| note.to_string()))
    }

    pub fn notice(&self) -> Option<(String, bool)> {
        self.read(|model| model.notice().map(|notice| (notice.text.to_string(), notice.is_problem)))
    }

    /// What the engine says about the main display, which has a picture of Freshcoat's.
    pub fn status(&self, problem: Option<&str>) {
        let shown = DesktopStatusDisplay { file: Some("drawn.heic".into()), problem: problem.map(str::to_owned), ..Default::default() };
        self.go(|model, cx| {
            let status = DesktopStatus::new(BTreeMap::from([(model.main_display().id, shown)]), model.now());
            model.folder.save_status(&status).expect("a status");
            model.refresh(cx);
        });
    }
}

pub fn collection(id: &str) -> Showing {
    Showing::Collection(id.into())
}
