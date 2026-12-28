use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    thread::sleep,
    time::Duration,
};

use gpui::{
    AnyElement, App, Context, FocusHandle, InteractiveElement, IntoElement, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent,
    ParentElement, Pixels, Point, Render, Styled, TestAppContext, VisualTestContext, Window, div, point, px,
};

use crate::{
    controls::{Phase::*, *},
    sound::{Sound, listen},
};

type Heard = Rc<RefCell<Vec<(f32, Phase)>>>;
type Row = Rc<dyn Fn(f32, &FocusHandle) -> Slider>;

const WIDE: f32 = 300.0;

/// A page with one row, and room beside it.
struct Page {
    value: f32,
    seen: Rc<Cell<usize>>,
    is_gone: bool,
    focus: FocusHandle,
    keys: Rc<Cell<usize>>,
    row: Row,
    heard: Heard,
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.seen.set(self.seen.get() + 1);
        let (own, heard, keys) = (cx.weak_entity(), self.heard.clone(), self.keys.clone());
        let row = (self.row)(self.value, &self.focus).on_change(move |value, phase, _, cx| {
            heard.borrow_mut().push((value, phase));
            _ = own.update(cx, |own, cx| {
                own.value = value;
                cx.notify();
            });
        });
        let row = (!self.is_gone).then(|| div().w(px(WIDE)).child(row));
        div().size_full().track_focus(&self.focus).on_key_down(move |_, _, _| keys.set(keys.get() + 1)).children(row)
    }
}

struct Lab<'a> {
    cx: &'a mut VisualTestContext,
    page: gpui::Entity<Page>,
    heard: Heard,
    seen: Rc<Cell<usize>>,
    keys: Rc<Cell<usize>>,
}

fn at(x: f32) -> Point<Pixels> {
    point(px(x), px(17.0))
}

fn open(cx: &mut TestAppContext, value: f32, row: impl Fn(f32, &FocusHandle) -> Slider + 'static) -> Lab<'_> {
    cx.update(crate::init);
    let (heard, seen, keys) = (Heard::default(), Rc::<Cell<usize>>::default(), Rc::<Cell<usize>>::default());
    let (page, cx) = cx.add_window_view(|window, cx| {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Page { value, seen: seen.clone(), is_gone: false, focus, keys: keys.clone(), row: Rc::new(row), heard: heard.clone() }
    });
    cx.run_until_parked();
    Lab { cx, page, heard, seen, keys }
}

/// From 0 to 1, with its value in hundredths.
fn plain(value: f32, _: &FocusHandle) -> Slider {
    slider("row", value, 0.0..=1.0).label("Swing")
}

impl Lab<'_> {
    fn down(&mut self, x: f32) {
        self.press(x, 1);
    }
    fn press(&mut self, x: f32, click_count: usize) {
        self.cx.simulate_mouse_move(at(x), None, Modifiers::default());
        self.cx.simulate_event(MouseDownEvent { position: at(x), button: MouseButton::Left, click_count, ..Default::default() });
        self.cx.run_until_parked();
    }
    fn pull(&mut self, x: f32) {
        self.cx.simulate_mouse_move(at(x), Some(MouseButton::Left), Modifiers::default());
        self.cx.run_until_parked();
    }
    fn up(&mut self, x: f32) {
        self.cx.simulate_event(MouseUpEvent { position: at(x), button: MouseButton::Left, click_count: 1, ..Default::default() });
        self.cx.run_until_parked();
    }
    fn click(&mut self, x: f32) {
        self.down(x);
        self.up(x);
    }
    fn frame(&mut self) -> usize {
        sleep(Duration::from_millis(8));
        let asked = self.cx.update(|window, cx| window.simulate_next_frame(cx));
        self.cx.run_until_parked();
        asked
    }
    /// Lets it swing out. How many frames that took.
    fn rest(&mut self) -> usize {
        (0..400).find(|_| self.frame() == 0).expect("it comes to rest")
    }
    fn value(&mut self) -> f32 {
        self.page.read_with(self.cx, |page, _| page.value)
    }
    fn all(&self) -> Vec<(f32, Phase)> {
        self.heard.take()
    }
}

/// Every value on the way is another one, and it is done once, with the last.
fn is_one_change(heard: &[(f32, Phase)], to: f32) -> bool {
    let Some(((last, Done), way)) = heard.split_last() else { return false };
    *last == to && way.iter().all(|(_, phase)| *phase == Changing) && way.windows(2).all(|two| two[0].0 != two[1].0)
}

#[gpui::test]
fn a_pull_follows_the_hand_exactly(cx: &mut TestAppContext) {
    let mut lab = open(cx, 0.5, plain);
    lab.down(210.0);
    lab.pull(212.5);
    assert_eq!(lab.all(), [], "not yet a pull");
    lab.pull(213.0);
    lab.pull(260.5);
    lab.pull(90.0);
    assert_eq!(lab.all(), [(213.0 / WIDE, Changing), (260.5 / WIDE, Changing), (0.3, Changing)]);
    lab.pull(-400.0);
    lab.pull(-900.0);
    assert_eq!(lab.all(), [(0.0, Changing)], "past its end nothing changes");
    lab.pull(30.0);
    lab.up(30.0);
    assert_eq!(lab.all(), [(0.1, Changing), (0.1, Done)]);
    lab.rest();
    assert_eq!((lab.all(), lab.value()), (vec![], 0.1));
}

#[gpui::test]
fn the_end_of_the_fill_stays_under_the_hand_that_took_it(cx: &mut TestAppContext) {
    let mut lab = open(cx, 0.5, plain);
    lab.down(156.0);
    lab.pull(186.0);
    lab.pull(156.0);
    lab.up(156.0);
    let heard = lab.all();
    assert!((heard[0].0 - 0.6).abs() < 1e-6 && (lab.value() - 0.5).abs() < 1e-6, "{heard:?}");
}

#[gpui::test]
fn a_click_swings_there_as_one_change(cx: &mut TestAppContext) {
    let mut lab = open(cx, 0.2, plain);
    lab.down(212.0);
    assert_eq!(lab.all(), [], "a press changes nothing");
    lab.pull(214.0);
    lab.up(214.0);
    assert!(lab.value() < 0.3, "not at once: {}", lab.value());
    assert!(lab.rest() > 10);
    let heard = lab.all();
    assert!(is_one_change(&heard, 0.7) && heard.len() > 10, "a tenth is meant: {heard:?}");
    assert!(heard.windows(2).filter(|two| two[1].0 < two[0].0).count() < heard.len() / 2, "{heard:?}");
    lab.click(133.0);
    lab.rest();
    assert!(is_one_change(&lab.all(), 133.0 / WIDE));
    // Where it is already.
    lab.click(134.0);
    lab.rest();
    assert_eq!(lab.all(), []);
}

#[gpui::test]
fn another_click_goes_on_from_where_it_is(cx: &mut TestAppContext) {
    let mut lab = open(cx, 0.0, plain);
    lab.click(210.0);
    (0..6).for_each(|_| _ = lab.frame());
    lab.click(60.0);
    lab.rest();
    let heard = lab.all();
    assert!(heard.windows(2).all(|two| (two[0].0 - two[1].0).abs() < 0.4), "no jump: {heard:?}");
    assert!(is_one_change(&heard, 0.2), "{heard:?}");
}

#[gpui::test]
fn a_hand_takes_a_swing_over(cx: &mut TestAppContext) {
    let mut lab = open(cx, 0.0, plain);
    lab.click(210.0);
    (0..6).for_each(|_| _ = lab.frame());
    lab.down(120.0);
    lab.pull(150.0);
    lab.pull(180.0);
    lab.up(180.0);
    lab.rest();
    assert_eq!(lab.value(), 0.6);
    assert_eq!(lab.all().last(), Some(&(0.6, Done)));
}

#[gpui::test]
fn what_is_slow_to_follow_hears_only_where_a_click_goes(cx: &mut TestAppContext) {
    let mut lab = open(cx, 0.0, |value, focus| plain(value, focus).at_once());
    lab.click(210.0);
    assert_eq!(lab.all(), [(0.7, Done)]);
    assert!(lab.rest() > 5, "the row swings");
    assert_eq!(lab.all(), []);
}

#[gpui::test]
fn a_double_click_goes_to_the_standard(cx: &mut TestAppContext) {
    let mut lab = open(cx, 0.9, |value, focus| plain(value, focus).standard(0.25));
    lab.click(180.0);
    lab.press(180.0, 2);
    lab.pull(200.0);
    lab.up(200.0);
    lab.rest();
    assert_eq!((lab.value(), lab.all().last().copied()), (0.25, Some((0.25, Done))));
}

#[gpui::test]
fn a_click_on_the_value_types_and_beside_it_sets(cx: &mut TestAppContext) {
    let angle = |value: f32, _: &FocusHandle| slider("row", value, -90.0..=90.0).step(1.0).label("Turn").format(|v| format!("{v:.0}°"));
    let mut lab = open(cx, -90.0, angle);
    lab.click(WIDE - 42.0);
    lab.cx.simulate_input("12");
    lab.cx.simulate_keystrokes("enter");
    lab.rest();
    assert_eq!(lab.value(), 12.0);
    lab.all();
    // "12°" is narrower, and so is where a click types.
    lab.click(WIDE - 44.0);
    lab.rest();
    assert!((62.0..66.0).contains(&lab.value()), "{}", lab.value());
}

#[gpui::test]
fn a_short_value_is_as_easy_to_hit(cx: &mut TestAppContext) {
    let mut lab = open(cx, 0.0, |value, _| slider("row", value, 0.0..=10.0).step(1.0).label("Rows").format(|v| format!("{v:.0}")));
    lab.click(WIDE - 34.0);
    lab.rest();
    assert_eq!(lab.all(), [], "it asks for a number");
    lab.cx.simulate_input("4");
    lab.cx.simulate_keystrokes("enter");
    lab.rest();
    assert_eq!(lab.value(), 4.0);
    lab.click(WIDE - 38.0);
    lab.rest();
    assert_eq!(lab.value(), 9.0);
}

#[gpui::test]
fn what_nobody_typed_keeps_its_decimals(cx: &mut TestAppContext) {
    let mut lab = open(cx, 0.5449, plain);
    for keys in ["enter", "escape"] {
        lab.click(WIDE - 10.0);
        lab.cx.simulate_keystrokes(keys);
        lab.rest();
        assert_eq!((lab.all(), lab.value()), (vec![], 0.5449));
    }
}

#[gpui::test]
fn a_press_that_ends_the_typing_sets_nothing(cx: &mut TestAppContext) {
    let mut lab = open(cx, 0.5, plain);
    lab.click(WIDE - 10.0);
    lab.cx.simulate_input("0.8");
    lab.click(60.0);
    lab.rest();
    assert_eq!(lab.value(), 0.8);
    lab.click(60.0);
    lab.rest();
    assert_eq!(lab.value(), 0.2, "the next one does");
}

#[gpui::test]
fn what_was_typed_is_over_before_the_next_press_does_anything(cx: &mut TestAppContext) {
    let mut lab = open(cx, 0.5, plain);
    let elsewhere = |button| MouseDownEvent { position: point(px(20.0), px(300.0)), button, click_count: 1, ..Default::default() };
    lab.click(WIDE - 10.0);
    lab.cx.simulate_input("0.8");
    lab.cx.simulate_event(elsewhere(MouseButton::Left));
    assert_eq!(lab.all(), [(0.8, Done)]);
    assert!(lab.rest() > 5, "the row swings");
    assert_eq!(lab.all(), []);
    lab.up(20.0);
    // Any button ends it, and the next click on the row counts.
    lab.click(WIDE - 10.0);
    lab.cx.simulate_input("0.4");
    lab.cx.simulate_event(elsewhere(MouseButton::Right));
    lab.rest();
    assert_eq!(lab.all(), [(0.4, Done)]);
    lab.click(60.0);
    lab.rest();
    assert_eq!(lab.value(), 0.2);
}

#[gpui::test]
fn a_window_that_steps_back_ends_a_pull(cx: &mut TestAppContext) {
    let mut lab = open(cx, 0.5, plain);
    lab.cx.update(|window, _| window.activate_window());
    lab.cx.run_until_parked();
    lab.down(210.0);
    lab.pull(240.0);
    lab.cx.deactivate_window();
    lab.cx.run_until_parked();
    assert_eq!(lab.all(), [(0.8, Changing), (0.8, Done)]);
    lab.pull(90.0);
    lab.up(90.0);
    lab.rest();
    assert_eq!((lab.all(), lab.value()), (vec![], 0.8), "it is nobody's any more");
}

#[gpui::test]
fn it_stops_at_its_steps(cx: &mut TestAppContext) {
    let mut lab = open(cx, 2.0, |value, _| slider("row", value, 0.0..=5.0).step(1.0).label("Rows"));
    lab.down(130.0);
    lab.pull(170.0);
    lab.pull(175.0);
    lab.pull(211.0);
    lab.up(211.0);
    lab.rest();
    assert_eq!(lab.all(), [(3.0, Changing), (4.0, Changing), (4.0, Done)]);
    lab.click(70.0);
    lab.rest();
    let heard = lab.all();
    assert!(is_one_change(&heard, 1.0) && heard.iter().all(|(value, _)| value.fract() == 0.0), "{heard:?}");
}

#[gpui::test]
fn a_disabled_one_hears_nothing(cx: &mut TestAppContext) {
    let mut lab = open(cx, 0.5, |value, focus| plain(value, focus).standard(0.1).arrows(Some(focus.clone())).disabled(true));
    lab.click(60.0);
    lab.press(60.0, 2);
    lab.pull(200.0);
    lab.up(200.0);
    lab.cx.simulate_keystrokes("right");
    lab.rest();
    assert_eq!((lab.all(), lab.value()), (vec![], 0.5));
}

#[gpui::test]
fn a_pull_whose_end_nobody_heard_ends_with_the_next_move(cx: &mut TestAppContext) {
    let mut lab = open(cx, 0.5, plain);
    lab.down(210.0);
    lab.pull(240.0);
    lab.cx.simulate_mouse_move(at(90.0), None, Modifiers::default());
    lab.cx.simulate_mouse_move(at(30.0), None, Modifiers::default());
    lab.rest();
    assert_eq!(lab.all(), [(0.8, Changing), (0.8, Done)]);
    // A press that never pulled is no click either.
    lab.down(60.0);
    lab.cx.simulate_mouse_move(at(61.0), None, Modifiers::default());
    lab.rest();
    assert_eq!(lab.all(), []);
}

#[gpui::test]
fn arrows_move_the_one_under_the_mouse(cx: &mut TestAppContext) {
    let mut lab = open(cx, 0.5, |value, focus| plain(value, focus).arrows(Some(focus.clone())));
    lab.cx.simulate_mouse_move(point(px(20.0), px(300.0)), None, Modifiers::default());
    lab.cx.simulate_keystrokes("right");
    lab.rest();
    assert_eq!((lab.all(), lab.keys.take()), (vec![], 1), "it is the page's");
    lab.cx.simulate_mouse_move(at(40.0), None, Modifiers::default());
    lab.cx.run_until_parked();
    lab.cx.simulate_keystrokes("right");
    lab.rest();
    assert!(is_one_change(&lab.all(), 0.51));
    lab.cx.simulate_keystrokes("shift-down");
    lab.rest();
    assert!((lab.value() - 0.41).abs() < 1e-6 && lab.keys.take() == 0, "{}", lab.value());
    // Held down they are one change, and add up.
    lab.all();
    (0..5).for_each(|_| lab.cx.simulate_keystrokes("left"));
    lab.rest();
    assert!((lab.value() - 0.36).abs() < 1e-6, "{}", lab.value());
    assert_eq!(lab.all().iter().filter(|(_, phase)| *phase == Done).count(), 1);
    lab.cx.simulate_keystrokes("cmd-left a");
    assert_eq!((lab.all(), lab.keys.take()), (vec![], 2));
}

#[gpui::test]
fn a_swing_is_done_before_anything_else_happens(cx: &mut TestAppContext) {
    let mut lab = open(cx, 0.0, plain);
    lab.click(210.0);
    lab.frame();
    lab.cx.simulate_keystrokes("a");
    assert_eq!((lab.all().last().copied(), lab.keys.take()), (Some((0.7, Done)), 1));
    lab.click(60.0);
    lab.frame();
    lab.cx.simulate_click(point(px(20.0), px(300.0)), Modifiers::default());
    assert_eq!(lab.all().last(), Some(&(0.2, Done)));
    lab.click(210.0);
    lab.frame();
    lab.page.update(lab.cx, |page, cx| {
        page.is_gone = true;
        cx.notify();
    });
    lab.cx.run_until_parked();
    lab.rest();
    assert_eq!(lab.all().last(), Some(&(0.7, Done)), "the row is gone, the change isn't");
}

#[gpui::test]
fn a_value_from_elsewhere_is_swung_to_in_silence(cx: &mut TestAppContext) {
    let mut lab = open(cx, 0.1, plain);
    lab.rest();
    lab.page.update(lab.cx, |page, cx| {
        page.value = 0.9;
        cx.notify();
    });
    lab.cx.run_until_parked();
    assert!(lab.rest() > 10);
    assert_eq!((lab.all(), lab.value()), (vec![], 0.9));
}

/// How many ticks, and what else.
fn sounds(heard: &RefCell<Vec<Sound>>) -> (usize, Vec<Sound>) {
    let (ticks, others): (Vec<_>, Vec<_>) = heard.take().into_iter().partition(|sound| matches!(sound, Sound::Tick { .. }));
    (ticks.len(), others)
}

#[gpui::test]
fn a_hand_hears_the_marks_the_end_and_where_it_latches(cx: &mut TestAppContext) {
    let heard = cx.update(listen);
    let mut lab = open(cx, 0.5, plain);
    lab.down(150.0);
    lab.pull(153.0);
    for x in [170.0, 190.0, 210.0] {
        sleep(Duration::from_millis(25));
        lab.pull(x);
    }
    let (ticks, others) = sounds(&heard);
    assert!((3..=4).contains(&ticks) && others.is_empty(), "{ticks} {others:?}");
    lab.pull(420.0);
    lab.pull(500.0);
    assert_eq!(sounds(&heard).1, [Sound::End]);
    lab.up(500.0);
    lab.rest();
    assert_eq!(sounds(&heard), (0, vec![]), "back from past its end");
    lab.click(60.0);
    lab.rest();
    let (ticks, others) = sounds(&heard);
    assert!(ticks > 5 && others == [Sound::Land], "{ticks} {others:?}");
    lab.page.update(lab.cx, |page, cx| {
        page.value = 0.9;
        cx.notify();
    });
    lab.rest();
    assert_eq!(sounds(&heard), (0, vec![]), "nobody touched it");
}

#[gpui::test]
fn what_is_slow_to_follow_ticks_all_the_same(cx: &mut TestAppContext) {
    let heard = cx.update(listen);
    let mut lab = open(cx, 0.1, |value, focus| plain(value, focus).at_once());
    lab.click(210.0);
    lab.rest();
    let (ticks, others) = sounds(&heard);
    assert!(ticks > 5 && others == [Sound::Land], "{ticks} {others:?}");
}

#[gpui::test]
fn nothing_is_drawn_while_nothing_moves(cx: &mut TestAppContext) {
    let mut lab = open(cx, 0.1, |value, focus| plain(value, focus).arrows(Some(focus.clone())));
    lab.click(210.0);
    lab.rest();
    let seen = lab.seen.get();
    (0..5).for_each(|_| assert_eq!(lab.frame(), 0));
    lab.cx.simulate_mouse_move(at(212.0), None, Modifiers::default());
    lab.cx.simulate_mouse_move(at(180.0), None, Modifiers::default());
    lab.cx.run_until_parked();
    assert_eq!(lab.seen.get(), seen, "the mouse on it is no news");
}

type Build = Box<dyn Fn(&mut Window, &mut App) -> AnyElement>;

struct Dice(Build);

impl Render for Dice {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(div().w(px(WIDE)).child((self.0)(window, cx)))
    }
}

#[gpui::test]
fn the_die_rolls_and_the_number_is_typed(cx: &mut TestAppContext) {
    cx.update(crate::init);
    let (number, rolls, typed) = (Rc::new(Cell::new(1815)), Rc::<Cell<u32>>::default(), Rc::<RefCell<Vec<u32>>>::default());
    let (shows, counts, hears) = (number.clone(), rolls.clone(), typed.clone());
    let (_, cx) = cx.add_window_view(|_, _| {
        Dice(Box::new(move |_, _| {
            let (counts, hears, now) = (counts.clone(), hears.clone(), shows.clone());
            let roll = move |_: &mut Window, _: &mut App| {
                counts.set(counts.get() + 1);
                now.set(now.get() + 111);
            };
            dice_row("pattern", "Pattern", shows.get(), roll, move |next, _, _| hears.borrow_mut().push(next)).into_any_element()
        }))
    });
    cx.run_until_parked();
    let click = |cx: &mut VisualTestContext, x: f32| {
        cx.simulate_mouse_move(at(x), None, Modifiers::default());
        cx.simulate_click(at(x), Modifiers::default());
        cx.run_until_parked();
    };
    (0..10).for_each(|_| click(cx, WIDE - 18.0));
    assert_eq!((rolls.get(), number.get()), (10, 1815 + 1110), "none waits for the one before");
    click(cx, 60.0);
    assert_eq!((rolls.get(), typed.take()), (10, vec![]), "the name does nothing");
    // As it was: that isn't a new one, since the picture may have a finer one.
    click(cx, WIDE - 60.0);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(typed.take().is_empty());
    click(cx, WIDE - 60.0);
    cx.simulate_input("415");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!((rolls.get(), typed.take()), (10, vec![415]));
}
