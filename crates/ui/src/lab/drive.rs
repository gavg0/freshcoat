use std::{
    fs,
    time::{Duration, Instant},
};

use gpui::{
    App, AsyncWindowContext, KeyUpEvent, Keystroke, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput,
    Point, ScrollDelta, ScrollEvent, Window, point, px, size,
};

use super::{Bench, folder, unseen};
use crate::sound;

/// A hand moves about this often.
const TICK: Duration = Duration::from_micros(8300);
/// Long enough for a frame in between, so what a press changes is there before the next thing happens.
const BEAT: Duration = Duration::from_millis(30);

/// Does what every new line of the command file says, one after the other:
///
/// `move x y`, `down [right]`, `up [right]`, `click x y [right|twice]`, `drag x1 y1 x2 y2 seconds`, `glide x1 y1 x2 y2 seconds`
/// (without pressing), `scroll x y dx dy`, `key cmd-z`, `type text`, `mark text`, `size w h`, `full on|off`, `wait seconds`, `stats`,
/// `heard`, `aloud`, and the commands a page added with `command`, which come first when they have the name of one of these.
///
/// What the mouse does takes `shift`, `cmd`, `alt` and `ctrl` behind its numbers: `click x y shift`. `mark` is half-typed
/// input as a Japanese keyboard or a dead key has it: another `mark` replaces it, `type` puts in what it became, and
/// without a text it is gone.
///
/// A lab is silent. The first `heard` has it write down what would be heard, every other one prints that. After `aloud` it is played.
pub fn drive(window: &mut Window, cx: &mut App) {
    let Some(path) = folder().map(|folder| folder.join("commands")) else { return };
    window
        .spawn(cx, async move |cx| {
            let mut read = 0;
            let mut hand = Hand::default();
            loop {
                cx.background_executor().timer(Duration::from_millis(30)).await;
                let text = fs::read_to_string(&path).unwrap_or_default();
                // Only whole lines: one may be half written.
                let lines: Vec<String> =
                    text.split_inclusive('\n').filter(|line| line.ends_with('\n')).map(|line| line.trim_end().into()).collect();
                for line in lines.iter().skip(read) {
                    if run(line, &mut hand, cx).await.is_err() {
                        return;
                    }
                }
                read = lines.len();
            }
        })
        .detach();
}

#[derive(Default)]
struct Hand {
    at: Point<gpui::Pixels>,
    held: Option<MouseButton>,
    modifiers: Modifiers,
}

/// The keys held down with the mouse, from the words of a command.
pub(crate) fn modifiers(words: &str) -> Modifiers {
    let has = |key: &str| words.split_whitespace().any(|word| word == key);
    Modifiers { shift: has("shift"), platform: has("cmd"), alt: has("alt"), control: has("ctrl"), ..Default::default() }
}

type Gone = gpui::Result<()>;

impl Hand {
    fn send(&self, event: PlatformInput, cx: &mut AsyncWindowContext) -> Gone {
        cx.update(|window, cx| _ = window.dispatch_event(event, cx))
    }

    fn go(&mut self, x: f32, y: f32, cx: &mut AsyncWindowContext) -> Gone {
        self.at = point(px(x), px(y));
        cx.update(|_, cx| cx.default_global::<Bench>().meter.borrow_mut().ask())?;
        self.send(PlatformInput::MouseMove(MouseMoveEvent { position: self.at, pressed_button: self.held, modifiers: self.modifiers }), cx)
    }

    fn down(&mut self, button: MouseButton, click_count: usize, cx: &mut AsyncWindowContext) -> Gone {
        self.held = Some(button);
        let event = MouseDownEvent { button, position: self.at, modifiers: self.modifiers, click_count, first_mouse: false };
        self.send(PlatformInput::MouseDown(event), cx)
    }

    fn up(&mut self, button: MouseButton, click_count: usize, cx: &mut AsyncWindowContext) -> Gone {
        self.held = None;
        self.send(PlatformInput::MouseUp(MouseUpEvent { button, position: self.at, modifiers: self.modifiers, click_count }), cx)
    }

    async fn pull(&mut self, from: [f32; 2], to: [f32; 2], seconds: f32, cx: &mut AsyncWindowContext) -> Gone {
        let began = Instant::now();
        loop {
            let part = (began.elapsed().as_secs_f32() / seconds.max(0.001)).min(1.0);
            self.go(from[0] + (to[0] - from[0]) * part, from[1] + (to[1] - from[1]) * part, cx)?;
            if part == 1.0 {
                return Ok(());
            }
            cx.background_executor().timer(TICK).await;
        }
    }
}

async fn beat(cx: &AsyncWindowContext) {
    cx.background_executor().timer(BEAT).await;
}

async fn run(line: &str, hand: &mut Hand, cx: &mut AsyncWindowContext) -> Gone {
    let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
    let numbers: Vec<f32> = rest.split_whitespace().filter_map(|number| number.parse().ok()).collect();
    let button = if rest.contains("right") { MouseButton::Right } else { MouseButton::Left };
    let own = cx.update(|_, cx| cx.default_global::<Bench>().commands.iter().find(|(name, _)| *name == word).map(|(_, f)| f.clone()))?;
    if let Some(f) = own {
        return cx.update(|window, cx| f(rest, window, cx));
    }
    if word != "mark" && word != "type" {
        hand.modifiers = modifiers(rest);
    }
    match (word, numbers.as_slice()) {
        ("", _) => Ok(()),
        ("move", [x, y]) => hand.go(*x, *y, cx),
        ("down", _) => hand.down(button, 1, cx),
        ("up", _) => hand.up(button, 1, cx),
        ("click", [x, y]) => {
            hand.go(*x, *y, cx)?;
            beat(cx).await;
            for count in 1..=if rest.contains("twice") { 2 } else { 1 } {
                hand.down(button, count, cx)?;
                beat(cx).await;
                hand.up(button, count, cx)?;
                beat(cx).await;
            }
            Ok(())
        }
        ("drag", [x1, y1, x2, y2, seconds]) => {
            hand.go(*x1, *y1, cx)?;
            beat(cx).await;
            hand.down(MouseButton::Left, 1, cx)?;
            hand.pull([*x1, *y1], [*x2, *y2], *seconds, cx).await?;
            hand.up(MouseButton::Left, 1, cx)
        }
        ("glide", [x1, y1, x2, y2, seconds]) => hand.pull([*x1, *y1], [*x2, *y2], *seconds, cx).await,
        ("scroll", [x, y, dx, dy]) => {
            hand.go(*x, *y, cx)?;
            let event = ScrollEvent {
                position: hand.at,
                delta: ScrollDelta::Pixels(point(px(*dx), px(*dy))),
                modifiers: hand.modifiers,
                ..Default::default()
            };
            hand.send(PlatformInput::Scroll(event), cx)
        }
        ("key", _) => {
            for key in rest.split_whitespace() {
                match Keystroke::parse(String::leak(key.to_owned())) {
                    Ok(keystroke) => strike(keystroke, cx).await?,
                    Err(error) => eprintln!("lab: {line}? {error}"),
                }
            }
            Ok(())
        }
        ("type", _) => {
            for letter in rest.chars().map(String::from) {
                strike(Keystroke { key: letter.to_lowercase(), key_char: Some(letter), modifiers: Modifiers::default() }, cx).await?;
            }
            Ok(())
        }
        ("mark", _) => {
            // Outside of `update`: the view hands it to the focused field by itself, as it does with a real keyboard.
            if let Some(view) = cx.update(|window, _| unseen::view(window))? {
                unseen::mark(&view, rest);
            }
            Ok(())
        }
        ("size", [wide, tall]) => cx.update(|window, _| window.resize(size(px(*wide), px(*tall)))),
        ("full", _) => {
            super::FULL.set(rest.trim() == "on");
            cx.update(|window, _| window.refresh())
        }
        ("wait", [seconds]) => {
            cx.background_executor().timer(Duration::from_secs_f32(seconds.max(0.0))).await;
            Ok(())
        }
        ("stats", _) => cx.update(|window, cx| {
            let refresh = window.refresh_interval(cx);
            let meter = cx.default_global::<Bench>().meter.clone();
            eprintln!("{}", meter.borrow_mut().report(refresh));
        }),
        ("heard", _) => cx.update(|_, cx| {
            let heard = cx.default_global::<Bench>().heard.clone().unwrap_or_else(|| sound::listen(cx));
            eprintln!("heard {:?}", heard.take());
            cx.default_global::<Bench>().heard = Some(heard);
        }),
        ("aloud", _) => cx.update(|_, cx| {
            if let Some(folder) = folder() {
                sound::start(folder.join("sounds"), true, cx);
            }
        }),
        _ => {
            eprintln!("lab: {line}?");
            Ok(())
        }
    }
}

/// A key goes down, and up once everything its press led to is done.
async fn strike(keystroke: Keystroke, cx: &mut AsyncWindowContext) -> Gone {
    cx.update(|window, cx| _ = window.dispatch_keystroke(keystroke.clone(), cx))?;
    cx.background_executor().timer(Duration::from_millis(8)).await;
    cx.update(|window, cx| _ = window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke, layout: None }), cx))
}
