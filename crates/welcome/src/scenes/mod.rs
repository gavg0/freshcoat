//! The six of them, and how the page talks to each without knowing which one it is.

pub mod alive;
pub mod day;
pub mod endless;
pub mod lock_screen;
pub(crate) mod reel;
pub mod start;
pub mod yours;

use std::sync::Arc;

use freshcoat_kit::{Recipe, Starters};
use freshcoat_model::WallpaperModel;
use freshcoat_render::{Card, Face, Shot};
use gpui::{AnyElement, AnyView, App, AppContext, Entity, Pixels, Point, SharedString, Window};

use crate::{
    LoginSwitch,
    mine::Mine,
    page::Welcome,
    scene::{Room, SCENES, Said, Scene, Tick},
};

/// The picture of the library with this id, as Freshcoat brought it.
pub(crate) fn starter(id: &str) -> Option<Arc<Recipe>> {
    Starters::pictures().iter().find(|picture| picture.id == id).map(|picture| Arc::new(picture.recipe.clone()))
}

pub(crate) trait AnyScene {
    fn view(&self) -> AnyView;
    fn enter(&self, back: bool, window: &mut Window, cx: &mut App);
    fn leave(&self, cx: &mut App);
    fn step(&self, tick: &Tick, window: &mut Window, cx: &mut App) -> Said;
    fn arrive(&self, before: &Face, done: f32, cx: &App) -> Option<Shot>;
    fn beside(&self, window: &mut Window, cx: &mut App) -> Option<AnyElement>;
    fn first_words(&self, cx: &App) -> (Vec<SharedString>, SharedString);
    fn note(&self, cx: &App) -> Option<SharedString>;
    fn rooms(&self, cx: &App) -> Vec<Room>;
    fn cards(&self, cx: &App) -> Vec<Card>;
    fn strips(&self, cx: &App) -> Vec<(f32, f32)>;
    fn point(&self, at: Option<Point<Pixels>>, cx: &mut App);
    fn is_held(&self, cx: &App) -> bool;
    fn is_quiet(&self, cx: &App) -> bool;
    fn key(&self, key: &str, cx: &mut App) -> bool;
    fn key_up(&self, key: &str, cx: &mut App);
}

impl<T: Scene> AnyScene for Entity<T> {
    fn view(&self) -> AnyView {
        self.clone().into()
    }
    fn enter(&self, back: bool, window: &mut Window, cx: &mut App) {
        self.update(cx, |own, cx| own.enter(back, window, cx));
    }
    fn leave(&self, cx: &mut App) {
        self.update(cx, |own, cx| own.leave(cx));
    }
    fn step(&self, tick: &Tick, window: &mut Window, cx: &mut App) -> Said {
        self.update(cx, |own, cx| own.step(tick, window, cx))
    }
    fn arrive(&self, before: &Face, done: f32, cx: &App) -> Option<Shot> {
        self.read(cx).arrive(before, done)
    }
    fn beside(&self, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
        self.update(cx, |own, cx| own.beside(window, cx))
    }
    fn first_words(&self, cx: &App) -> (Vec<SharedString>, SharedString) {
        self.read(cx).first_words()
    }
    fn note(&self, cx: &App) -> Option<SharedString> {
        self.read(cx).note()
    }
    fn rooms(&self, cx: &App) -> Vec<Room> {
        self.read(cx).rooms()
    }
    fn cards(&self, cx: &App) -> Vec<Card> {
        self.read(cx).cards()
    }
    fn strips(&self, cx: &App) -> Vec<(f32, f32)> {
        self.read(cx).strips()
    }
    fn point(&self, at: Option<Point<Pixels>>, cx: &mut App) {
        self.update(cx, |own, cx| own.point(at, cx));
    }
    fn is_held(&self, cx: &App) -> bool {
        self.read(cx).is_held()
    }
    fn is_quiet(&self, cx: &App) -> bool {
        self.read(cx).is_quiet()
    }
    fn key(&self, key: &str, cx: &mut App) -> bool {
        self.update(cx, |own, cx| own.key(key, cx))
    }
    fn key_up(&self, key: &str, cx: &mut App) {
        self.update(cx, |own, cx| own.key_up(key, cx));
    }
}

/// All of them, heard by the page.
pub(crate) fn all(
    model: &Entity<WallpaperModel>,
    mine: &Entity<Mine>,
    login: &LoginSwitch,
    window: &mut Window,
    cx: &mut gpui::Context<Welcome>,
) -> [Box<dyn AnyScene>; SCENES] {
    macro_rules! scene {
        ($kind:ty) => {
            scene!($kind, login)
        };
        ($kind:ty, $with:expr) => {{
            let scene = cx.new(|cx| <$kind>::new(model.clone(), $with.clone(), window, cx));
            cx.subscribe(&scene, |page, _, ask, cx| page.answer(*ask, cx)).detach();
            cx.observe(&scene, |_, _, cx| cx.notify()).detach();
            Box::new(scene) as Box<dyn AnyScene>
        }};
    }
    [
        scene!(alive::Alive, mine),
        scene!(endless::Endless, mine),
        scene!(yours::Yours, mine),
        scene!(lock_screen::LockScreen, mine),
        scene!(day::Day, mine),
        scene!(start::Start),
    ]
}
