//! A page of three boxes in a window, with gpui's own mouse, keys and clock.

use gpui::{
    AppContext, Context, Entity, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent, Modifiers, MouseButton, ParentElement, Pixels,
    Point, Render, Styled, TestAppContext, VisualTestContext, Window, div, point, px,
};

use super::{TIPS, Up, Walk, on::Here, tip_on};
use crate::{Navigator, Route, WallpaperModel, fixtures::Fixture, hold_tips};

const ALL: [&str; 3] = ["shuffle/new", "shuffle/keep", "shuffle/like"];

struct Boxes {
    model: Entity<WallpaperModel>,
    navigator: Entity<Navigator>,
    there: Vec<&'static str>,
    focus: FocusHandle,
    needs_escape: bool,
}

impl Render for Boxes {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_open = *self.navigator.read(cx).current() == Route::Photo;
        let boxes = self.there.iter().enumerate().filter(|_| is_open).map(|(at, tip)| {
            let place = div().absolute().left(px(200.0 + 200.0 * at as f32)).top(px(300.0)).size(px(40.0));
            tip_on(tip, (&self.model, &self.navigator), place)
        });
        div()
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|own, event: &KeyDownEvent, _, cx| {
                if own.needs_escape && event.keystroke.key == "escape" {
                    own.needs_escape = false;
                    cx.stop_propagation();
                }
            }))
            .children(boxes)
    }
}

struct Visit<'a> {
    page: Entity<Boxes>,
    model: Entity<WallpaperModel>,
    navigator: Entity<Navigator>,
    cx: &'a mut VisualTestContext,
}

impl<'a> Visit<'a> {
    fn new(there: &[&'static str], cx: &'a mut TestAppContext) -> Self {
        cx.update(freshcoat_ui::init);
        let there = there.to_vec();
        let (page, cx) = cx.add_window_view(|window, cx| {
            let model = Fixture { has_mac_wallpapers: false, ..Default::default() }.model(cx);
            model.update(cx, |model, cx| {
                model.introduce_again(cx);
                model.end_introduction(cx);
            });
            let navigator = cx.new(Navigator::new);
            navigator.update(cx, |navigator, cx| navigator.open(Route::Photo, cx));
            cx.observe(&model, |_, _, cx| cx.notify()).detach();
            cx.observe(&navigator, |_, _, cx| cx.notify()).detach();
            let focus = cx.focus_handle();
            window.focus(&focus, cx);
            Boxes { model, navigator, there, focus, needs_escape: false }
        });
        cx.simulate_resize(gpui::size(px(1200.0), px(800.0)));
        let (model, navigator) = page.read_with(cx, |page, _| (page.model.clone(), page.navigator.clone()));
        let mut own = Self { page, model, navigator, cx };
        own.draw();
        own
    }

    fn draw(&mut self) {
        self.cx.update(|window, _| window.refresh());
        self.cx.run_until_parked();
    }

    fn wait(&mut self, long: std::time::Duration) {
        self.cx.executor().advance_clock(long);
        self.cx.run_until_parked();
    }

    fn up(&mut self) -> Option<&'static str> {
        self.cx.update(|_, cx| cx.global::<Here>().0.read(cx).up).map(|up| TIPS[up.tip].id)
    }

    /// Whether a bubble is drawn, be it on its way out.
    fn is_drawn(&mut self) -> bool {
        self.cx.update(|_, cx| cx.global::<Here>().0.read(cx).is_drawn())
    }

    fn knows(&mut self, tip: &str) -> bool {
        self.model.read_with(self.cx, |model, _| model.knows_tip(tip))
    }

    fn click(&mut self, at: Point<Pixels>) {
        self.cx.simulate_mouse_move(at, None, Modifiers::default());
        self.cx.simulate_click(at, Modifiers::default());
        self.cx.run_until_parked();
    }

    fn go(&mut self, change: impl FnOnce(&mut Navigator, &mut Context<Navigator>)) {
        self.navigator.update(self.cx, change);
        self.cx.run_until_parked();
    }
}

#[gpui::test]
fn got_it_goes_on_to_the_next_after_a_breath(cx: &mut TestAppContext) {
    let mut visit = Visit::new(&ALL, cx);
    assert_eq!(visit.up(), None);
    visit.wait(Walk::SETTLES);
    assert_eq!(visit.up(), Some(ALL[0]), "nobody had to touch the window");
    std::thread::sleep(std::time::Duration::from_millis(400));
    visit.draw();
    let button = visit.cx.debug_bounds("hint-next").expect("the bubble is there");
    visit.click(button.center());
    assert!(visit.knows(ALL[0]));
    assert_eq!(visit.up(), None);
    visit.wait(Walk::BREATH);
    assert_eq!(visit.up(), Some(ALL[1]));
}

#[gpui::test]
fn a_click_on_the_dot_goes_on_and_one_on_the_control_does_not(cx: &mut TestAppContext) {
    let mut visit = Visit::new(&ALL, cx);
    visit.wait(Walk::SETTLES);
    visit.click(point(px(220.0), px(320.0)));
    assert_eq!(visit.up(), Some(ALL[0]));
    visit.click(point(px(220.0), px(300.0 - 13.0)));
    assert!(visit.knows(ALL[0]));
}

#[gpui::test]
fn doing_it_counts(cx: &mut TestAppContext) {
    let mut visit = Visit::new(&ALL, cx);
    visit.wait(Walk::SETTLES);
    visit.model.update(visit.cx, |model, cx| {
        model.know_tip(ALL[0], cx);
        model.know_tip(ALL[1], cx);
    });
    visit.cx.run_until_parked();
    assert_eq!(visit.up(), None);
    visit.wait(Walk::BREATH);
    assert_eq!(visit.up(), Some(ALL[2]));
}

#[gpui::test]
fn escape_puts_all_of_the_page_away_unless_the_page_needs_it(cx: &mut TestAppContext) {
    let mut visit = Visit::new(&ALL, cx);
    visit.wait(Walk::SETTLES);
    visit.page.update(visit.cx, |page, _| page.needs_escape = true);
    visit.cx.simulate_keystrokes("escape");
    assert_eq!(visit.up(), Some(ALL[0]), "the page took the key");
    visit.cx.simulate_keystrokes("escape");
    visit.wait(Walk::SETTLES);
    assert_eq!(visit.up(), None);
    assert!(ALL.iter().all(|tip| visit.knows(tip)));
    assert!(!visit.knows("stage/rhythm"), "another page still has something to tell");
}

#[gpui::test]
fn leaving_puts_it_away_until_you_come_back(cx: &mut TestAppContext) {
    let mut visit = Visit::new(&ALL, cx);
    visit.wait(Walk::SETTLES);
    visit.go(|navigator, cx| navigator.open(Route::Settings, cx));
    assert_eq!(visit.up(), None);
    visit.wait(Walk::SETTLES * 3);
    visit.go(|navigator, cx| navigator.back(cx));
    assert_eq!(visit.up(), None, "it settles again");
    visit.wait(Walk::SETTLES);
    assert_eq!(visit.up(), Some(ALL[0]));
    ALL.iter().for_each(|tip| visit.model.update(visit.cx, |model, cx| model.know_tip(tip, cx)));
    visit.go(|navigator, cx| navigator.open(Route::Settings, cx));
    visit.go(|navigator, cx| navigator.back(cx));
    visit.wait(Walk::SETTLES * 3);
    assert_eq!(visit.up(), None, "what is known never comes again");
}

#[gpui::test]
fn a_drag_and_a_sheet_hold_it_back(cx: &mut TestAppContext) {
    let mut visit = Visit::new(&ALL, cx);
    visit.wait(Walk::SETTLES);
    let none = Modifiers::default();
    visit.cx.simulate_mouse_down(point(px(600.0), px(600.0)), MouseButton::Left, none);
    visit.cx.simulate_mouse_move(point(px(640.0), px(600.0)), MouseButton::Left, none);
    assert_eq!(visit.up(), None);
    visit.cx.simulate_mouse_up(point(px(640.0), px(600.0)), MouseButton::Left, none);
    visit.wait(Walk::BREATH);
    assert_eq!(visit.up(), Some(ALL[0]));
    visit.cx.update(|_, cx| hold_tips(true, cx));
    visit.wait(Walk::SETTLES);
    assert_eq!(visit.up(), None);
    visit.cx.update(|_, cx| hold_tips(false, cx));
    visit.wait(Walk::BREATH);
    assert_eq!(visit.up(), Some(ALL[0]));
}

#[gpui::test]
fn only_what_is_there_is_told(cx: &mut TestAppContext) {
    let mut visit = Visit::new(&[ALL[2], ALL[0]], cx);
    visit.wait(Walk::SETTLES);
    assert_eq!(visit.up(), Some(ALL[0]), "in the page's order");
    let count = visit.cx.update(|_, cx| cx.global::<Here>().0.read(cx).up);
    assert_eq!(count, Some(Up { tip: 6, at: 1, of: 2 }));
    visit.page.update(visit.cx, |page, cx| {
        page.there = vec![ALL[2]];
        cx.notify();
    });
    visit.wait(Walk::BREATH);
    assert_eq!(visit.up(), Some(ALL[2]));
}

#[gpui::test]
fn it_does_not_fade_out_over_a_page_opened_later(cx: &mut TestAppContext) {
    let mut visit = Visit::new(&ALL, cx);
    visit.wait(Walk::SETTLES);
    std::thread::sleep(std::time::Duration::from_millis(400));
    visit.draw();
    assert!(visit.is_drawn());
    // No control with a tip there, so nothing draws the bubble: as under the introduction.
    visit.go(|navigator, cx| navigator.open(Route::Home, cx));
    visit.wait(Walk::SETTLES);
    visit.go(|navigator, cx| navigator.open(Route::Photo, cx));
    assert!(!visit.is_drawn());
}

#[gpui::test]
fn a_bubble_that_cannot_be_seen_yet_takes_no_click(cx: &mut TestAppContext) {
    let mut visit = Visit::new(&ALL, cx);
    visit.wait(Walk::SETTLES);
    let button = visit.cx.debug_bounds("hint-next").expect("it is laid out");
    visit.click(button.center());
    assert!(!visit.knows(ALL[0]));
}
