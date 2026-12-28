//! The page in a window of gpui's own, with whatever lies under it. Pictures are drawn for real, on a thread the clock for tests
//! doesn't know, so these wait for as long as it takes.

use std::{cell::Cell, path::PathBuf, rc::Rc, sync::Arc, thread::sleep, time::Duration};

use freshcoat_desktop::LoginItemStatus;
use freshcoat_film::Film;
use freshcoat_kit::{PhotoBaseSource, PixelSize};
use freshcoat_model::fixtures::Fixture;
use freshcoat_render::{Face, Passage, PhotoSource, Shot, WallpaperRenderer, Way};
use gpui::{
    AppContext, Bounds, Context, Entity, Focusable, InteractiveElement, IntoElement, MouseMoveEvent, ParentElement, Render, ScrollDelta,
    ScrollEvent, Styled, TestAppContext, TouchPhase, VisualTestContext, Window, div, point, px, size,
};

use crate::{LoginSwitch, Welcome, WelcomeDid, place::PAUSE, scene::LAST};

const FRAME: Duration = Duration::from_millis(8);

struct Bench {
    welcome: Entity<Welcome>,
    scrolled: Rc<Cell<usize>>,
    has_left: bool,
    is_gone: bool,
}

impl Render for Bench {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let scrolled = self.scrolled.clone();
        let home = div().absolute().inset_0().on_scroll(move |_, _, _| scrolled.set(scrolled.get() + 1));
        let welcome = (!self.is_gone).then(|| div().absolute().inset_0().child(self.welcome.clone()));
        div().size_full().child(home).children(welcome)
    }
}

struct Hand<'a> {
    bench: Entity<Bench>,
    welcome: Entity<Welcome>,
    scrolled: Rc<Cell<usize>>,
    cx: &'a mut VisualTestContext,
}

impl<'a> Hand<'a> {
    fn new(cx: &'a mut TestAppContext) -> Self {
        cx.executor().allow_parking();
        cx.update(|cx| {
            freshcoat_ui::init(cx);
            freshcoat_model::init(cx);
        });
        let scrolled = Rc::<Cell<usize>>::default();
        let counts = scrolled.clone();
        let (bench, cx) = cx.add_window_view(|window, cx| {
            let model = Fixture { has_mac_wallpapers: false, ..Fixture::default() }.model(cx);
            let login = LoginSwitch { status: Rc::new(|| LoginItemStatus::Off), set: Rc::new(|_| Ok(())) };
            let welcome = cx.new(|cx| Welcome::new(model, login, window, cx));
            cx.subscribe(&welcome, |own: &mut Bench, _, did, cx| {
                own.has_left |= *did == WelcomeDid::Leaving;
                own.is_gone |= *did == WelcomeDid::Gone;
                cx.notify();
            })
            .detach();
            Bench { welcome, scrolled: counts, has_left: false, is_gone: false }
        });
        let welcome = bench.read_with(cx, |bench, _| bench.welcome.clone());
        Self { bench, welcome, scrolled, cx }
    }

    fn frame(&mut self) {
        sleep(FRAME);
        self.cx.update(|window, _| window.refresh());
        self.cx.run_until_parked();
    }

    /// The shaders are ready, and nothing was drawn yet.
    fn wait_for_shaders(&mut self) {
        for _ in 0..2000 {
            if self.welcome.read_with(self.cx, |welcome, _| welcome.film.is_there()) {
                return;
            }
            sleep(FRAME);
        }
        panic!("no shaders");
    }

    fn leave(&mut self) {
        self.welcome.update(self.cx, |welcome, cx| welcome.leave(cx));
    }

    fn has_left(&mut self) -> bool {
        self.bench.read_with(self.cx, |bench, _| bench.has_left)
    }

    /// Of the frame that is held for the window.
    fn light(&mut self) -> [f32; 2] {
        self.welcome.read_with(self.cx, |welcome, _| welcome.film.light(Bounds::new(point(0.0, 0.0), size(1.0, 1.0))))
    }

    fn is_gone(&mut self) -> bool {
        self.bench.read_with(self.cx, |bench, _| bench.is_gone)
    }

    fn scroll(&mut self, touch_phase: TouchPhase, by: f32) {
        let delta = ScrollDelta::Pixels(point(px(0.0), px(by)));
        self.cx.simulate_event(ScrollEvent { position: point(px(300.0), px(300.0)), delta, touch_phase, ..Default::default() });
    }
}

struct NoPhotos;

impl PhotoSource for NoPhotos {
    fn file(&self, _: &PhotoBaseSource) -> Option<PathBuf> {
        None
    }
}

#[gpui::test]
fn what_is_held_before_the_first_picture_is_the_black(cx: &mut TestAppContext) {
    let cx = cx.add_empty_window();
    cx.update(|window, cx| {
        let mut film = Film::new(WallpaperRenderer::shared(), Arc::new(NoPhotos));
        for (done, to) in [(0.0, Face::Clear), (0.3, Face::Clear), (0.6, Face::Strips(Box::new(Face::Held), Vec::new()))] {
            let passage = Passage { to, way: Way::Glass, done, at: [0.5, 0.5] };
            let shot = Shot { passage: Some(passage), ..Shot::of(Face::Held) };
            film.step(shot, 1.0, PixelSize::new(320, 200), 0.01, window, cx);
            let asked = film.asked().expect("a shot");
            assert_eq!(asked.face, Face::Black, "a hole at {done}");
            assert!(asked.passage.as_ref().is_some_and(|passage| passage.to != Face::Strips(Box::new(Face::Held), Vec::new())));
        }
    });
}

#[gpui::test]
fn without_a_graphics_chip_the_ground_fades(cx: &mut TestAppContext) {
    let mut hand = Hand::new(cx);
    hand.wait_for_shaders();
    hand.welcome.read_with(hand.cx, |welcome, _| welcome.film.fail());
    (0..5).for_each(|_| hand.frame());
    hand.leave();
    let mut grounds = Vec::new();
    while !hand.is_gone() {
        hand.frame();
        grounds.push(hand.welcome.read_with(hand.cx, |welcome, _| welcome.ground()));
        assert!(grounds.len() < 200, "it hangs about");
    }
    assert!(grounds.is_sorted_by(|a, b| a >= b) && grounds.last() == Some(&0.0), "{grounds:?}");
    assert!(grounds.iter().filter(|ground| (0.05..0.95).contains(*ground)).count() > 5, "a hard cut: {grounds:?}");
}

#[gpui::test]
fn what_lies_under_it_scrolls_as_soon_as_it_leaves(cx: &mut TestAppContext) {
    let mut hand = Hand::new(cx);
    hand.wait_for_shaders();
    (0..3).for_each(|_| hand.frame());
    hand.scroll(TouchPhase::Started, 0.0);
    hand.scroll(TouchPhase::Moved, -20.0);
    hand.leave();
    hand.scroll(TouchPhase::Moved, -20.0);
    hand.scroll(TouchPhase::Ended, 0.0);
    hand.scroll(TouchPhase::Moved, -15.0);
    assert_eq!(hand.scrolled.get(), 0, "that gesture was for the introduction");
    hand.scroll(TouchPhase::Started, 0.0);
    hand.scroll(TouchPhase::Moved, -20.0);
    assert_eq!(hand.scrolled.get(), 2);
}

#[gpui::test]
fn a_pull_without_an_end_is_looked_after(cx: &mut TestAppContext) {
    let mut hand = Hand::new(cx);
    hand.wait_for_shaders();
    (0..3).for_each(|_| hand.frame());
    hand.scroll(TouchPhase::Started, 0.0);
    hand.scroll(TouchPhase::Moved, -80.0);
    let is_held = |hand: &mut Hand| hand.welcome.read_with(hand.cx, |welcome, _| welcome.place.is_held());
    assert!(is_held(&mut hand));
    let pause = Duration::from_secs_f64(PAUSE);
    sleep(pause);
    hand.cx.executor().advance_clock(pause);
    hand.cx.run_until_parked();
    assert!(!is_held(&mut hand));
}

#[gpui::test]
fn a_pull_let_go_by_the_mouse_is_drawn_to_its_end(cx: &mut TestAppContext) {
    let mut hand = Hand::new(cx);
    hand.wait_for_shaders();
    hand.welcome.read_with(hand.cx, |welcome, _| welcome.film.fail());
    (0..3).for_each(|_| hand.frame());
    hand.scroll(TouchPhase::Started, 0.0);
    hand.scroll(TouchPhase::Moved, -80.0);
    hand.cx.run_until_parked();
    let asked = Rc::<Cell<bool>>::default();
    let asks = asked.clone();
    let _watch = hand.cx.update(|_, cx| cx.observe(&hand.welcome, move |_, _| asks.set(true)));
    hand.cx.simulate_event(MouseMoveEvent { position: point(px(310.0), px(300.0)), ..Default::default() });
    assert!(!hand.welcome.read_with(hand.cx, |welcome, _| welcome.place.is_held()));
    assert!(asked.get(), "nobody asks for the next frame");
}

#[gpui::test]
fn a_key_in_the_middle_of_the_last_pull_finishes_it(cx: &mut TestAppContext) {
    let mut hand = Hand::new(cx);
    hand.wait_for_shaders();
    (0..3).for_each(|_| hand.frame());
    let welcome = hand.welcome.clone();
    hand.cx.update(|window, cx| window.focus(&welcome.focus_handle(cx), cx));
    for key in ["right", "down", "enter", "space"] {
        hand.welcome.update(hand.cx, |welcome, _| {
            welcome.place.go(LAST - 1);
            (0..400).for_each(|_| welcome.place.step(0.01));
        });
        hand.frame();
        let high = hand.cx.update(|window, _| f32::from(window.viewport_size().height));
        hand.scroll(TouchPhase::Started, 0.0);
        hand.scroll(TouchPhase::Moved, -0.3 * high);
        let place = |hand: &mut Hand| hand.welcome.read_with(hand.cx, |welcome, _| (welcome.place.is_held(), welcome.place.going()));
        assert_eq!(place(&mut hand), (true, LAST));
        hand.cx.simulate_keystrokes(key);
        assert_eq!(place(&mut hand), (false, LAST), "{key}");
        assert!(!hand.has_left(), "{key} is for getting there");
        hand.scroll(TouchPhase::Ended, 0.0);
    }
}

#[gpui::test]
fn gone_while_nobody_sees_it_it_holds_no_frame(cx: &mut TestAppContext) {
    let mut hand = Hand::new(cx);
    let nothing = [freshcoat_ui::ground().l; 2];
    hand.wait_for_shaders();
    let is_there = (0..500).any(|_| {
        hand.frame();
        hand.light() != nothing
    });
    assert!(is_there);
    hand.leave();
    // Hidden, the window draws nothing more, and only the clock ends it.
    hand.cx.executor().advance_clock(Duration::from_secs(3));
    hand.cx.run_until_parked();
    assert!(hand.is_gone());
    assert_eq!(hand.light(), nothing);
}
