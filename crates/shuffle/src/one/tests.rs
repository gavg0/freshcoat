//! The page in a window: hands and keys, what lies where, and what is kept and taken back.

use freshcoat_kit::Recipe;
use freshcoat_model::fixtures::Fixture;
use freshcoat_ui::sound::{self, Sound};
use gpui::{Modifiers, MouseButton, TestAppContext, VisualTestContext, point, size};

use super::*;
use crate::Held;

struct Visit<'a> {
    page: Entity<ShufflePage>,
    cx: &'a mut VisualTestContext,
}

impl<'a> Visit<'a> {
    fn new(cx: &'a mut TestAppContext) -> Self {
        cx.executor().allow_parking();
        cx.update(freshcoat_ui::init);
        freshcoat_render::set_up();
        let (page, cx) = cx.add_window_view(|window, cx| {
            let model = Fixture { has_mac_wallpapers: false, ..Default::default() }.model(cx);
            let navigator = cx.new(Navigator::new);
            navigator.update(cx, |navigator, cx| navigator.open(Route::Shuffle, cx));
            ShuffleWall::of(&model, false, cx).update(cx, |wall, _| wall.dice = freshcoat_kit::Dice::new(11));
            ShufflePage::new(model, navigator, window, cx)
        });
        cx.simulate_resize(size(px(480.0), px(300.0)));
        let mut visit = Self { page, cx };
        visit.wait();
        visit
    }

    /// Until the next picture is drawn and nothing moves.
    fn wait(&mut self) {
        for _ in 0..2000 {
            std::thread::sleep(Duration::from_millis(4));
            self.cx.update(|window, _| window.refresh());
            self.cx.run_until_parked();
            let is_done = self.page.update(self.cx, |page, cx| {
                page.next(cx).is_some() && !page.table.is_moving(page.over) && !page.drums.is_moving(page.drum_unit())
            });
            if is_done {
                return;
            }
        }
        panic!("it never comes to rest");
    }

    fn now(&mut self) -> u64 {
        self.page.read_with(self.cx, |page, cx| page.around.wall.read(cx).one().expect("a picture").id)
    }

    fn kept(&mut self) -> usize {
        self.page.read_with(self.cx, |page, cx| page.around.wall.read(cx).kept(page.around.model.read(cx)).len())
    }

    fn piled(&mut self) -> usize {
        self.page.read_with(self.cx, |page, _| page.table.wants().1.len())
    }

    fn drag(&mut self, by: f32) {
        let at = |x: f32| point(px(240.0 + x), px(120.0));
        self.cx.simulate_mouse_down(at(0.0), MouseButton::Left, Modifiers::default());
        self.cx.simulate_mouse_move(at(by / 2.0), MouseButton::Left, Modifiers::default());
        self.cx.simulate_mouse_move(at(by), MouseButton::Left, Modifiers::default());
        // A hand that rests has no speed.
        std::thread::sleep(Duration::from_millis(70));
        self.cx.simulate_mouse_up(at(by), MouseButton::Left, Modifiers::default());
    }
}

#[gpui::test]
fn a_drag_keeps_or_throws_away_and_a_short_one_does_nothing(cx: &mut TestAppContext) {
    let mut visit = Visit::new(cx);
    let first = visit.now();
    visit.drag(40.0);
    assert_eq!((visit.now(), visit.kept()), (first, 0));
    visit.wait();
    visit.drag(200.0);
    let second = visit.now();
    assert!(second != first && visit.kept() == 1);
    visit.wait();
    assert_eq!(visit.piled(), 1);
    visit.drag(-200.0);
    visit.wait();
    assert!(visit.now() != second && visit.kept() == 1 && visit.piled() == 1);
}

#[gpui::test]
fn keys_do_the_same_and_the_last_one_comes_back(cx: &mut TestAppContext) {
    let mut visit = Visit::new(cx);
    let first = visit.now();
    visit.cx.simulate_keystrokes("right");
    visit.wait();
    let second = visit.now();
    visit.cx.simulate_keystrokes("right");
    visit.wait();
    visit.cx.simulate_keystrokes("space");
    visit.wait();
    assert_eq!((visit.kept(), visit.piled()), (2, 2));
    visit.cx.simulate_keystrokes("cmd-z cmd-z");
    assert_eq!((visit.now(), visit.kept()), (second, 1));
    visit.wait();
    assert_eq!(visit.piled(), 1);
    visit.cx.simulate_keystrokes("cmd-z cmd-z cmd-z");
    visit.wait();
    assert_eq!((visit.now(), visit.kept(), visit.piled()), (first, 0, 0));
}

#[gpui::test]
fn a_kept_picture_stays_until_it_is_sent_on(cx: &mut TestAppContext) {
    let mut visit = Visit::new(cx);
    let first = visit.now();
    visit.cx.simulate_keystrokes("k");
    visit.wait();
    assert_eq!((visit.now(), visit.kept(), visit.piled()), (first, 1, 1));
    visit.page.update(visit.cx, |page, cx| {
        let tile = page.tile(cx).expect("a picture");
        let draft = ShufflePage::draft(&page.around, &tile, cx);
        assert!(draft.picture.is_some_and(|id| page.around.model.read(cx).picture(&id).is_some()), "the Studio would make another one");
    });
    visit.cx.simulate_keystrokes("k");
    visit.wait();
    let second = visit.now();
    assert!(second != first && visit.kept() == 1 && visit.piled() == 1);
    // Back it is still kept: going on wasn't what kept it.
    visit.cx.simulate_keystrokes("cmd-z");
    visit.wait();
    assert_eq!((visit.now(), visit.kept(), visit.piled()), (first, 1, 1));
}

#[gpui::test]
fn a_word_said_too_early_waits_for_the_next_picture(cx: &mut TestAppContext) {
    let mut visit = Visit::new(cx);
    let first = visit.now();
    for _ in 0..12 {
        visit.cx.simulate_keystrokes("left");
    }
    assert_ne!(visit.now(), first);
    visit.wait();
    let said = visit.page.read_with(visit.cx, |page, cx| page.around.wall.read(cx).answers.len());
    assert!((1..=12).contains(&said) && visit.page.read_with(visit.cx, |page, _| page.waits.is_none()));
}

#[gpui::test]
fn only_the_last_three_lie_on_the_pile(cx: &mut TestAppContext) {
    let mut visit = Visit::new(cx);
    for _ in 0..5 {
        visit.cx.simulate_keystrokes("right");
        visit.wait();
    }
    assert_eq!((visit.kept(), visit.piled()), (5, 3));
}

impl Visit<'_> {
    fn recipe(&mut self) -> Recipe {
        self.page.read_with(self.cx, |page, cx| page.around.wall.read(cx).one().expect("a picture").recipe.clone())
    }

    fn open(&mut self) {
        self.page.update(self.cx, |page, cx| page.open_drums(true, cx));
        self.wait();
    }

    fn is_open(&mut self) -> bool {
        self.page.read_with(self.cx, |page, cx| page.around.wall.read(cx).has_drums && page.drums.open.target() == 1.0)
    }
}

#[gpui::test]
fn the_keys_turn_one_part_and_it_comes_back_in_one_step(cx: &mut TestAppContext) {
    let mut visit = Visit::new(cx);
    visit.open();
    let first = visit.recipe();
    visit.cx.simulate_keystrokes("down");
    visit.wait();
    let turned = visit.recipe();
    assert!(turned.shape() != first.shape() && turned.colors == first.colors);
    visit.cx.simulate_keystrokes("cmd-z");
    visit.wait();
    assert_eq!(visit.recipe(), first);
    assert!(visit.is_open());
    visit.cx.simulate_keystrokes("escape");
    visit.wait();
    assert!(!visit.is_open() && visit.recipe() == first);
}

#[gpui::test]
fn a_hand_on_a_drum_turns_it_and_not_the_picture(cx: &mut TestAppContext) {
    let mut visit = Visit::new(cx);
    visit.open();
    let first = visit.recipe();
    // The third drum, at a third of the size: a tile is 43 points there.
    let at = |y: f32| point(px(198.0), px(145.0 + y));
    visit.cx.simulate_mouse_down(at(0.0), MouseButton::Left, Modifiers::default());
    for step in 1..=10 {
        std::thread::sleep(Duration::from_millis(12));
        visit.cx.simulate_mouse_move(at(-4.4 * step as f32), MouseButton::Left, Modifiers::default());
    }
    std::thread::sleep(Duration::from_millis(80));
    visit.cx.simulate_mouse_up(at(-44.0), MouseButton::Left, Modifiers::default());
    visit.wait();
    let turned = visit.recipe();
    assert!(turned.colors != first.colors && turned.shape() == first.shape() && visit.kept() == 0);
    visit.cx.simulate_keystrokes("cmd-z");
    visit.wait();
    assert_eq!(visit.recipe(), first);
}

#[gpui::test]
fn a_drum_ticks_for_every_tile_that_goes_by(cx: &mut TestAppContext) {
    let mut visit = Visit::new(cx);
    let heard = visit.cx.update(|_, cx| sound::listen(cx));
    let ticks = |visit: &mut Visit, keys: &str| {
        visit.cx.simulate_keystrokes(keys);
        visit.wait();
        let heard = heard.take();
        assert!(heard.iter().all(|sound| matches!(sound, Sound::Tick { .. })), "{heard:?}");
        heard.len()
    };
    assert_eq!(ticks(&mut visit, "left"), 0, "closed, nothing turns");
    visit.open();
    assert!(ticks(&mut visit, "") > 0, "they roll in");
    assert_eq!((ticks(&mut visit, ""), ticks(&mut visit, "down")), (0, 1));
    assert!(ticks(&mut visit, "space") > 5, "and spin");
    assert_eq!(ticks(&mut visit, "escape"), 0);
}

#[gpui::test]
fn space_leaves_what_is_held(cx: &mut TestAppContext) {
    let mut visit = Visit::new(cx);
    visit.open();
    let first = visit.recipe();
    visit.page.update(visit.cx, |page, cx| page.around.go(cx, |wall, _| wall.hold(Held::Shape, true)));
    for _ in 0..4 {
        visit.cx.simulate_keystrokes("space");
        visit.wait();
        assert_eq!(visit.recipe().shape(), first.shape());
    }
}

#[test]
fn the_drums_leave_room_for_the_buttons_beside_them() {
    for (wide, high) in [(900.0, 600.0), (1440.0, 900.0), (1728.0, 1080.0), (2560.0, 1080.0)] {
        let room = Room { has_drums: true, ..Room::new(wide, high) };
        let unit = drums::unit(room);
        assert!(900.0 * unit <= high);
        let [left, top, across, down] = pile_place(room);
        assert!(drums::PANEL * unit + 340.0 < wide && left > drums::PANEL * unit, "{wide}");
        assert!(left + across <= wide && top > 60.0 && top + down < high * 0.4, "{wide}");
    }
}

#[test]
fn nothing_lies_on_what_somebody_presses() {
    for (wide, high) in [(900.0, 600.0), (1440.0, 900.0), (1728.0, 1080.0), (2560.0, 1080.0)] {
        let room = Room::new(wide, high);
        let ([left, top, across, down], [edge, ..]) = (pile_place(room), edge_place(room));
        assert!(left > 0.0 && top + down < high && edge < wide);
        for rank in 0..leaf::SHOWN {
            let [x, y, width, height, _] = leaf::spot(leaf::Home::Pile(rank), 0.0, room);
            let (x, y, width, height) = (x * wide, y * high, width * high, height * high);
            assert!(x - width / 2.0 >= left && x + width / 2.0 <= left + across, "{wide}: {rank}");
            assert!(y - height / 2.0 >= top && y + height / 2.0 <= top + down, "{wide}: {rank}");
        }
    }
}

impl Visit<'_> {
    fn press_mouse(&mut self, x: f32) {
        self.cx.simulate_mouse_down(point(px(x), px(120.0)), MouseButton::Left, Modifiers::default());
    }

    fn move_mouse(&mut self, x: f32) {
        self.cx.simulate_mouse_move(point(px(x), px(120.0)), MouseButton::Left, Modifiers::default());
    }

    fn lift_mouse(&mut self, x: f32) {
        self.cx.simulate_mouse_up(point(px(x), px(120.0)), MouseButton::Left, Modifiers::default());
    }

    fn go_to(&mut self, route: Route) {
        let navigator = self.page.read_with(self.cx, |page, _| page.around.navigator.clone());
        navigator.update(self.cx, |navigator, cx| navigator.open(route, cx));
        self.cx.run_until_parked();
    }
}

#[gpui::test]
fn a_key_takes_the_picture_out_of_the_hand_that_pulls_it(cx: &mut TestAppContext) {
    let mut visit = Visit::new(cx);
    let first = visit.now();
    visit.press_mouse(240.0);
    visit.move_mouse(300.0);
    visit.cx.simulate_keystrokes("left");
    let second = visit.now();
    assert!(second != first && visit.kept() == 0);
    // The hand goes on far enough to keep one, and lets go.
    visit.move_mouse(460.0);
    assert_eq!(visit.page.read_with(visit.cx, |page, _| (page.swipe.is_held(), page.table.off())), (false, 0.0));
    visit.lift_mouse(460.0);
    visit.wait();
    assert_eq!((visit.now(), visit.kept()), (second, 0));
    // The same with a step back, and with the drums.
    visit.press_mouse(240.0);
    visit.move_mouse(300.0);
    visit.cx.simulate_keystrokes("cmd-z");
    visit.move_mouse(460.0);
    visit.lift_mouse(460.0);
    visit.wait();
    assert_eq!((visit.now(), visit.kept()), (first, 0));
    visit.press_mouse(240.0);
    visit.move_mouse(300.0);
    visit.open();
    visit.lift_mouse(460.0);
    visit.wait();
    assert_eq!((visit.now(), visit.kept(), visit.page.read_with(visit.cx, |page, _| page.table.off())), (first, 0, 0.0));
}

#[gpui::test]
fn another_page_lets_go_of_what_was_held(cx: &mut TestAppContext) {
    let mut visit = Visit::new(cx);
    let first = visit.now();
    visit.press_mouse(240.0);
    visit.move_mouse(400.0);
    visit.page.update(visit.cx, |page, cx| {
        assert!(page.swipe.is_held());
        page.waits = page.tile(cx).map(|tile| (tile.id, Verdict::Keep, 0.0));
    });
    visit.go_to(Route::Home);
    visit.go_to(Route::Shuffle);
    visit.wait();
    assert!(visit.page.read_with(visit.cx, |page, _| !page.swipe.is_held() && page.waits.is_none() && page.table.off() == 0.0));
    assert_eq!((visit.now(), visit.kept()), (first, 0));
}

#[gpui::test]
fn what_was_said_about_one_picture_never_meets_another(cx: &mut TestAppContext) {
    let mut visit = Visit::new(cx);
    visit.page.update(visit.cx, |page, cx| {
        page.waits = page.tile(cx).map(|tile| (tile.id, Verdict::Keep, 0.0));
        page.around.go(cx, |wall, _| wall.change(|options| options.wild = 0.9));
    });
    let now = visit.now();
    visit.wait();
    assert_eq!((visit.now(), visit.kept()), (now, 0));
}

#[gpui::test]
fn back_from_the_studio_only_this_visit_goes_on(cx: &mut TestAppContext) {
    let mut visit = Visit::new(cx);
    visit.cx.simulate_keystrokes("right");
    visit.wait();
    let stays = |visit: &mut Visit| visit.page.read_with(visit.cx, |page, cx| page.around.wall.read(cx).stays_put);
    visit.page.update(visit.cx, |page, cx| page.around.wall.update(cx, |wall, _| wall.stays_put = true));
    visit.go_to(Route::Home);
    assert!(stays(&mut visit) && visit.kept() == 1);
    visit.go_to(Route::Shuffle);
    visit.wait();
    assert!(!stays(&mut visit) && visit.kept() == 1);
}
