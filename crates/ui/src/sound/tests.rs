use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, Modifiers, MouseButton, ParentElement, Render, Styled, TestAppContext,
    VisualTestContext, Window, div, point, px,
};

use super::{recipe::Piece, *};
use crate::controls::{button, die, toggle, touch, wire, wire_silent};

type Heard = Rc<RefCell<Vec<Sound>>>;

struct Page(fn(&mut Window, &mut App) -> AnyElement);

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().flex().flex_col().items_start().child((self.0)(window, cx))
    }
}

fn open(cx: &mut TestAppContext, build: fn(&mut Window, &mut App) -> AnyElement) -> (Heard, &mut VisualTestContext) {
    cx.update(crate::init);
    let heard = cx.update(listen);
    let (_, cx) = cx.add_window_view(|_, _| Page(build));
    cx.run_until_parked();
    (heard, cx)
}

fn down(cx: &mut VisualTestContext) {
    cx.simulate_mouse_move(point(px(10.0), px(10.0)), None, Modifiers::default());
    cx.simulate_mouse_down(point(px(10.0), px(10.0)), MouseButton::Left, Modifiers::default());
}

fn up(cx: &mut VisualTestContext, x: f32) {
    cx.simulate_mouse_up(point(px(x), px(10.0)), MouseButton::Left, Modifiers::default());
}

#[gpui::test]
fn a_button_clicks_down_and_up_and_deeper_when_it_is_large(cx: &mut TestAppContext) {
    let (heard, cx) = open(cx, |window, cx| {
        let (own, _) = touch("large", false, false, window, cx);
        wire(div().id("large").w(px(90.0)).h(px(50.0)), &own, false).into_any_element()
    });
    cx.simulate_mouse_move(point(px(10.0), px(10.0)), None, Modifiers::default());
    assert_eq!(heard.take(), [], "a mouse that goes over it");
    down(cx);
    assert_eq!(heard.take(), [Sound::Press(0.5)], "with the press, not when it is let go");
    up(cx, 10.0);
    assert_eq!(heard.take(), [Sound::Release(0.5)]);
    down(cx);
    up(cx, 400.0);
    assert_eq!(heard.take(), [Sound::Press(0.5), Sound::Release(0.5)], "let go beside it");
    up(cx, 10.0);
    assert_eq!(heard.take(), [], "nothing was pressed");
}

#[gpui::test]
fn one_finger_is_one_click(cx: &mut TestAppContext) {
    let (heard, cx) = open(cx, |window, cx| {
        let ((outer, _), (inner, _)) = (touch("outer", false, false, window, cx), touch("inner", false, false, window, cx));
        let inner = wire(div().id("inner").size(px(20.0)), &inner, false);
        wire(div().id("outer").size(px(200.0)), &outer, false).child(inner).into_any_element()
    });
    down(cx);
    up(cx, 10.0);
    assert!(matches!(heard.take()[..], [Sound::Press(size), Sound::Release(lift)] if size == lift && size < 0.1), "the one on top");
}

#[gpui::test]
fn a_press_nobody_else_is_to_hear_of_clicks_too(cx: &mut TestAppContext) {
    let (heard, cx) = open(cx, |window, cx| {
        let (own, _) = touch("tile", false, false, window, cx);
        let tile = div().id("tile").size(px(20.0)).on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        wire(tile, &own, false).into_any_element()
    });
    down(cx);
    assert!(matches!(heard.take()[..], [Sound::Press(_)]));
}

#[gpui::test]
fn what_cant_be_pressed_is_silent(cx: &mut TestAppContext) {
    let (heard, cx) = open(cx, |window, cx| {
        let (own, _) = touch("row", false, false, window, cx);
        let row = wire_silent(div().id("row").size(px(20.0)), &own, false);
        div().relative().child(button("off", "Off").disabled(true)).child(div().absolute().top(px(60.0)).child(row)).into_any_element()
    });
    down(cx);
    up(cx, 10.0);
    cx.simulate_click(point(px(10.0), px(70.0)), Modifiers::default());
    assert_eq!(heard.take(), []);
}

#[gpui::test]
fn dice_rattle_when_they_are_thrown(cx: &mut TestAppContext) {
    let (heard, cx) = open(cx, |_, _| die("die", |_, _| ()).into_any_element());
    down(cx);
    assert_eq!(heard.take(), []);
    up(cx, 10.0);
    assert_eq!(heard.take(), [Sound::Die]);
}

#[gpui::test]
fn switched_off_and_never_started_are_silent(cx: &mut TestAppContext) {
    let (heard, cx) = open(cx, |_, _| toggle("toggle", false).into_any_element());
    cx.update(|_, cx| switch(false, cx));
    down(cx);
    up(cx, 10.0);
    assert_eq!(heard.take(), []);
    cx.update(|_, cx| {
        cx.remove_global::<Sounds>();
        switch(true, cx);
        assert!(!play(Sound::End, cx), "only the app itself starts them");
    });
}

/// What a dial lets hear that goes from `from` to `to` in so many seconds, with a frame every 8.3 ms.
fn turned(from: f32, to: f32, seconds: f32) -> Vec<(f32, f32)> {
    let (heard, began) = (Heard::default(), Instant::now());
    let sounds = Sounds::new(To::List(heard.clone()), true);
    let mut dial = Dial::default();
    dial.rest(from * MARKS);
    let frames = (seconds * 120.0) as usize;
    for frame in 1..=frames {
        let (share, now) = (from + (to - from) * frame as f32 / frames as f32, began + Duration::from_secs_f32(frame as f32 / 120.0));
        if let Some(speed) = dial.passes(share * MARKS, now)
            && sounds.play(Sound::Tick { share, speed }, now)
        {
            dial.mark = (share * MARKS).round();
        }
    }
    let tick = |sound: &Sound| if let Sound::Tick { share, speed } = sound { (*share, *speed) } else { panic!("{sound:?}") };
    heard.borrow().iter().map(tick).collect()
}

#[test]
fn a_slider_ticks_at_every_mark() {
    let slow = turned(0.0, 1.0, 2.0);
    assert_eq!(slow.len(), 40);
    assert!(slow.windows(2).all(|two| two[1].0 > two[0].0), "higher and higher");
    assert!(slow[5..].iter().all(|(_, speed)| (speed - 0.5).abs() < 0.05), "{slow:?}");
    assert_eq!(turned(0.5, 0.25, 0.5).len(), 10, "to the left as well");
    assert_eq!(turned(0.5, 0.505, 0.5), [], "between two marks");
}

#[test]
fn a_fast_hand_makes_no_buzz() {
    let fast = turned(0.0, 1.0, 0.25);
    assert!((9..=12).contains(&fast.len()), "{} ticks in a quarter of a second", fast.len());
    assert!(fast[4].1 > 3.0, "and they are the loud ones: {fast:?}");
}

#[gpui::test]
fn the_end_is_heard_once_until_it_comes_back(cx: &mut TestAppContext) {
    let heard = cx.update(listen);
    let push = |dial: &mut Dial, share: f32, past: f32| {
        cx.update(|cx| dial.push(share, past, cx));
        heard.take().len()
    };
    let mut dial = Dial::default();
    let way = [(0.99, 0.0), (1.0, 4.0), (1.0, 90.0), (1.0, 0.0), (1.0, 3.0), (0.9, 0.0), (1.0, 1.0), (0.0, -20.0)];
    let ends: Vec<usize> = way.into_iter().map(|(share, past)| push(&mut dial, share, past)).collect();
    assert_eq!(ends, [0, 1, 0, 0, 0, 0, 1, 0]);
}

#[test]
fn after_a_long_pause_the_first_one_only_wakes_the_speaker() {
    let (tell, asked) = std::sync::mpsc::channel();
    let (player, began) = (Player::telling(tell, None), Instant::now());
    let told = |seconds: u64, wakes: bool, piece: Piece| {
        let now = began + Duration::from_secs(seconds);
        if wakes {
            player.wake(now);
        }
        player.play(piece, now);
        asked.try_iter().map(|(piece, _)| piece).collect::<Vec<_>>()
    };
    assert_eq!(told(0, false, Piece::End), [Piece::Nothing]);
    assert_eq!(told(1, true, Piece::End), [Piece::End]);
    assert_eq!(told(200, true, Piece::Die), [Piece::Die]);
    assert_eq!(told(900, true, Piece::Land), [Piece::Nothing, Piece::Land], "a mouse that came by before");
    assert_eq!(told(1800, false, Piece::Land), [Piece::Nothing]);
}

#[test]
fn they_are_small_and_the_same_every_time() {
    let all = Piece::all();
    let waves: Vec<Vec<u8>> = all.iter().map(|piece| piece.wave()).collect();
    let bytes: usize = waves.iter().map(Vec::len).sum();
    assert!(bytes < 100_000, "{bytes} bytes");
    for (i, (piece, wave)) in all.iter().zip(&waves).enumerate() {
        assert_eq!(&piece.wave(), wave, "{piece:?}");
        assert!(all[..i].iter().all(|other| other.name() != piece.name()), "{piece:?} has a file of its own");
        let samples = piece.samples();
        let loudest = samples.iter().fold(0.0_f32, |loudest, v| loudest.max(v.abs()));
        assert_eq!(*piece == Piece::Nothing, loudest == 0.0);
        assert!(loudest < 0.6 && (loudest > 0.004 || *piece == Piece::Nothing), "{piece:?}: {loudest}");
        let (first, last) = (samples[0].abs(), samples[samples.len() - 1].abs());
        assert!(first < 0.02 && last < 0.002, "{piece:?} begins and ends without a crack: {first} {last}");
    }
}

#[test]
fn a_sound_finds_its_piece() {
    let known = Piece::all();
    let mut all = vec![Sound::End, Sound::Land, Sound::Die, Sound::Drums];
    for step in -1..=11 {
        let share = step as f32 / 10.0;
        all.extend([Sound::Press(share), Sound::Release(share), Sound::Tick { share, speed: share * 6.0 }]);
    }
    for (count, sound) in all.into_iter().cycle().take(400).enumerate() {
        assert!(known.contains(&Piece::of(sound, count)), "{sound:?}");
    }
    let one = Piece::of(Sound::Press(0.4), 7);
    assert!(one != Piece::of(Sound::Press(0.4), 8), "ten in a row are no machine");
}
