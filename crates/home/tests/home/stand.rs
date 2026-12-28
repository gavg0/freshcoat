use std::time::{Duration, Instant};

use freshcoat_home::{HomePage, Tool};
use freshcoat_kit::{Recipe, Showing};
use freshcoat_model::{Navigator, Route, WallpaperModel, fixtures::Fixture};
use freshcoat_shuffle::ShuffleWall;
use gpui::{AnyView, AnyWindowHandle, App, AppContext, AsyncApp, Context, Entity, Window, WindowHandle, WindowOptions};

/// Home in a window nobody sees, on a library of its own.
pub struct Stand {
    pub model: Entity<WallpaperModel>,
    pub navigator: Entity<Navigator>,
    pub page: Entity<HomePage>,
    window: WindowHandle<HomePage>,
    cx: AsyncApp,
}

impl Drop for Stand {
    fn drop(&mut self) {
        self.window.update(&mut self.cx, |_, window, _| window.remove_window()).ok();
    }
}

impl Stand {
    pub async fn new(cx: AsyncApp) -> Self {
        let model = cx.update(|cx| Fixture { has_mac_wallpapers: false, ..Fixture::default() }.model(cx));
        Self::on(model, cx).await
    }

    pub async fn on(model: Entity<WallpaperModel>, cx: AsyncApp) -> Self {
        let navigator = cx.update(|cx| cx.new(Navigator::new));
        let (own, way) = (model.clone(), navigator.clone());
        let options = WindowOptions { show: false, focus: false, ..Default::default() };
        let made = cx.update(|cx| cx.open_window(options, |window, cx| cx.new(|cx| HomePage::new(own, way, window, cx))));
        let window = made.await.expect("a window");
        let page = window.entity(&cx).expect("still open");
        let stand = Self { model, navigator, page, window, cx };
        stand.draw();
        stand
    }

    pub fn draw(&self) {
        let draw = |_: AnyView, window: &mut Window, cx: &mut App| {
            window.refresh();
            window.draw(cx).clear(cx);
        };
        AnyWindowHandle::from(self.window).update(&mut self.cx.clone(), draw).expect("still open");
    }

    pub fn page<T>(&self, f: impl FnOnce(&mut HomePage, &mut Context<HomePage>) -> T) -> T {
        self.cx.clone().update_entity(&self.page, f)
    }

    pub fn go<T>(&self, f: impl FnOnce(&mut WallpaperModel, &mut Context<WallpaperModel>) -> T) -> T {
        self.cx.clone().update_entity(&self.model, f)
    }

    pub fn dice<T>(&self, f: impl FnOnce(&ShuffleWall) -> T) -> T {
        self.page(|page, cx| f(page.dice().read(cx)))
    }

    /// The picture of the dice.
    pub fn one(&self) -> Recipe {
        self.dice(|dice| dice.one().expect("a picture").recipe.clone())
    }

    /// The picture the Shuffle tool shows, or that comes.
    pub fn shown(&self) -> Recipe {
        self.page(|page, _| (**page.tools().shuffle.look().expect("a picture")).clone())
    }

    pub fn open(&self) -> Tool {
        self.page(|page, _| page.tools().open)
    }

    pub fn route(&self) -> Route {
        self.cx.clone().update(|cx| self.navigator.read(cx).current().clone())
    }

    pub fn back(&self) {
        self.cx.clone().update(|cx| self.navigator.update(cx, |navigator, cx| navigator.back(cx)));
        self.draw();
    }

    pub fn count(&self) -> usize {
        self.go(|model, _| model.pictures().len())
    }

    pub fn is_on(&self, id: &str) -> bool {
        self.go(|model, _| model.is_showing(&Showing::Picture(id.to_owned())))
    }

    /// Draws until it is so.
    pub async fn until(&self, what: &str, so: impl Fn(&Self) -> bool) {
        let began = Instant::now();
        while !so(self) {
            assert!(began.elapsed() < Duration::from_secs(20), "waited too long for {what}");
            self.draw();
            self.cx.background_executor().timer(Duration::from_millis(16)).await;
        }
    }
}
