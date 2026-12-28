use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

use gpui::{
    AnyElement, App, AppContext, Context, Entity, InteractiveElement, IntoElement, Modifiers, MouseButton, ParentElement, Pixels, Point,
    Render, Styled, TestAppContext, VisualTestContext, Window, div, point, px,
};

use crate::{
    controls::{Field, FieldDid, Phase, StripHandle, context_menu_with, drag_strip, item, menu, step, text_field, touch, wire},
    icons::Icon,
    lab::drive::modifiers,
};

type Build = Box<dyn Fn(&mut Window, &mut App) -> AnyElement>;

struct Page(Build);

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().flex().flex_col().items_start().child((self.0)(window, cx))
    }
}

fn open(cx: &mut TestAppContext, build: impl Fn(&mut Window, &mut App) -> AnyElement + 'static) -> &mut VisualTestContext {
    cx.update(crate::init);
    let (_, cx) = cx.add_window_view(|_, _| Page(Box::new(build)));
    cx.run_until_parked();
    cx
}

fn at(x: f32, y: f32) -> Point<Pixels> {
    point(px(x), px(y))
}

fn click(cx: &mut VisualTestContext, to: Point<Pixels>) {
    cx.simulate_mouse_move(to, None, Modifiers::default());
    cx.simulate_click(to, Modifiers::default());
    cx.run_until_parked();
}

#[gpui::test]
fn a_menu_opens_over_a_trigger_that_keeps_the_mouse_to_itself(cx: &mut TestAppContext) {
    let (told, picked) = (Rc::<RefCell<Vec<bool>>>::default(), Rc::<Cell<bool>>::default());
    let (hears, picks) = (told.clone(), picked.clone());
    let cx = open(cx, move |_, _| {
        let (hears, picks) = (hears.clone(), picks.clone());
        menu("menu", |_| div().id("trigger").size(px(40.0)).occlude())
            .items(move |_, _| {
                let picks = picks.clone();
                vec![item("Keep").on_pick(move |_, _| picks.set(true))]
            })
            .on_open(move |is_open, _, _| hears.borrow_mut().push(is_open))
            .into_any_element()
    });
    click(cx, at(20.0, 20.0));
    assert_eq!(*told.borrow(), [true]);
    cx.simulate_keystrokes("down enter");
    cx.run_until_parked();
    assert_eq!((told.borrow().as_slice(), picked.get()), (&[true, false][..], true));
}

#[gpui::test]
fn a_context_menu_tells_what_it_belongs_to(cx: &mut TestAppContext) {
    let (told, drawn) = (Rc::<RefCell<Vec<bool>>>::default(), Rc::<Cell<bool>>::default());
    let (hears, draws) = (told.clone(), drawn.clone());
    let cx = open(cx, move |_, _| {
        let (hears, draws) = (hears.clone(), draws.clone());
        context_menu_with("menu", move |is_open| {
            draws.set(is_open);
            div().size(px(80.0))
        })
        .items(|_, _| vec![item("Keep")])
        .on_open(move |is_open, _, _| hears.borrow_mut().push(is_open))
        .into_any_element()
    });
    cx.simulate_mouse_down(at(20.0, 20.0), MouseButton::Right, Modifiers::default());
    cx.run_until_parked();
    assert_eq!((told.borrow().as_slice(), drawn.get()), (&[true][..], true));
    click(cx, at(600.0, 500.0));
    assert_eq!((told.borrow().as_slice(), drawn.get()), (&[true, false][..], false));
}

#[gpui::test]
fn a_key_does_not_take_the_mouse_off_a_button(cx: &mut TestAppContext) {
    let is_over = Rc::<Cell<bool>>::default();
    let says = is_over.clone();
    let cx = open(cx, move |window, cx| {
        let (own, _) = touch("button", false, false, window, cx);
        says.set(own.read(cx).is_over());
        wire(div().id("button").size(px(40.0)), &own, false).into_any_element()
    });
    cx.simulate_mouse_move(at(20.0, 20.0), None, Modifiers::default());
    cx.run_until_parked();
    assert!(is_over.get());
    cx.simulate_keystrokes("a");
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(is_over.get(), "still over it");
    cx.simulate_mouse_move(at(300.0, 300.0), None, Modifiers::default());
    cx.run_until_parked();
    assert!(!is_over.get());
}

#[gpui::test]
fn a_step_goes_on_while_it_is_held(cx: &mut TestAppContext) {
    let steps = Rc::<Cell<u32>>::default();
    let counts = steps.clone();
    let cx = open(cx, move |_, _| {
        let counts = counts.clone();
        step("more", Icon::Plus, false, move |_, _| counts.set(counts.get() + 1)).into_any_element()
    });
    let wait = |cx: &mut VisualTestContext, ms: u64| {
        cx.executor().advance_clock(Duration::from_millis(ms));
        cx.run_until_parked();
    };
    cx.simulate_mouse_move(at(16.0, 16.0), None, Modifiers::default());
    cx.simulate_mouse_down(at(16.0, 16.0), MouseButton::Left, Modifiers::default());
    assert_eq!(steps.get(), 1, "at once");
    wait(cx, 400);
    assert_eq!(steps.get(), 1);
    wait(cx, 30);
    assert_eq!(steps.get(), 2);
    wait(cx, 110);
    wait(cx, 110);
    assert_eq!(steps.get(), 4);
    cx.simulate_mouse_up(at(200.0, 200.0), MouseButton::Left, Modifiers::default());
    wait(cx, 1000);
    assert_eq!(steps.get(), 4, "let go beside it");
}

#[gpui::test]
fn a_tile_is_pulled_out_upwards_unless_nobody_wants_it(cx: &mut TestAppContext) {
    let heard = Rc::<RefCell<Vec<(usize, Phase)>>>::default();
    let hears = heard.clone();
    let handle = StripHandle::default();
    let strip = handle.clone();
    let cx = open(cx, move |_, _| {
        let hears = hears.clone();
        drag_strip("strip")
            .track(&strip)
            .gap(10.0)
            .w(px(400.0))
            .mt(px(200.0))
            .items(20, |_| div().w(px(100.0)).h(px(60.0)))
            .on_pull_out(move |out, _, _| {
                hears.borrow_mut().push((out.index, out.phase));
                out.index != 1
            })
            .into_any_element()
    });
    let pull = |cx: &mut VisualTestContext, from: Point<Pixels>, to: Point<Pixels>| {
        cx.simulate_mouse_move(from, None, Modifiers::default());
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
    };
    let middle = handle.tile(0).map(|tile| tile.center()).unwrap_or_default();
    pull(cx, middle, middle - at(0.0, 80.0));
    assert_eq!(*heard.borrow(), [(0, Phase::Changing), (0, Phase::Done)]);
    assert_eq!(handle.scroll.offset().x, px(0.0));

    heard.borrow_mut().clear();
    let refused = middle + at(110.0, 0.0);
    pull(cx, refused, refused - at(0.0, 80.0));
    assert_eq!(*heard.borrow(), [(1, Phase::Changing)], "nothing more after a no");

    heard.borrow_mut().clear();
    pull(cx, middle, middle - at(60.0, 4.0));
    assert!(heard.borrow().is_empty() && handle.scroll.offset().x < px(-50.0), "sideways it scrolls");
}

fn field(
    cx: &mut TestAppContext,
    make: fn(Field, &mut App) -> Field,
) -> (Entity<Field>, Rc<RefCell<Vec<FieldDid>>>, &mut VisualTestContext) {
    let (slot, did) = (Rc::<RefCell<Option<Entity<Field>>>>::default(), Rc::<RefCell<Vec<FieldDid>>>::default());
    let shown = slot.clone();
    let cx = open(cx, move |_, _| div().w(px(300.0)).children(shown.borrow().as_ref().map(text_field)).into_any_element());
    let hears = did.clone();
    let made = cx.update(|window, cx| {
        let field = cx.new(|cx| {
            let field = Field::new("one", window, cx);
            make(field, cx)
        });
        cx.subscribe(&field, move |_, event, _| hears.borrow_mut().push(event.clone())).detach();
        slot.replace(Some(field.clone()));
        window.refresh();
        field
    });
    cx.run_until_parked();
    cx.update(|window, cx| made.update(cx, |field, cx| field.take(window, cx)));
    cx.run_until_parked();
    (made, did, cx)
}

#[gpui::test]
fn a_growing_field_takes_lines_and_keeps_them(cx: &mut TestAppContext) {
    let (field, did, cx) = field(cx, |field, cx| field.growing(1, 4, cx));
    cx.simulate_input("a");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("b");
    assert_eq!(cx.update(|_, cx| field.read(cx).text(cx)), "a\nb");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(did.borrow().last(), Some(&FieldDid::Done("a\nb".into())));
}

#[gpui::test]
fn a_field_changes_while_somebody_types(cx: &mut TestAppContext) {
    let (field, did, cx) = field(cx, |field, _| field.poster(30.0, 100.0));
    cx.simulate_input("two");
    let told = did.borrow().len();
    cx.update(|_, cx| {
        field.update(cx, |field, cx| {
            field.show("left alone", cx);
            assert_eq!(field.text(cx), "two");
            field.set("three", cx);
            field.resize(43.0, cx);
        });
    });
    cx.run_until_parked();
    assert_eq!((cx.update(|_, cx| field.read(cx).text(cx)), did.borrow().len()), ("three".into(), told), "told nobody");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(cx.update(|_, cx| field.read(cx).text(cx)), "one");
    assert_eq!(did.borrow().last(), Some(&FieldDid::Cancel));
}

#[test]
fn a_mouse_command_names_the_keys_that_are_held() {
    assert_eq!(modifiers("120 40"), Modifiers::default());
    assert_eq!(modifiers("120 40 right shift"), Modifiers::shift());
    assert_eq!(modifiers("120 40 cmd alt"), Modifiers { platform: true, alt: true, ..Default::default() });
}
