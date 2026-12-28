//! The introduction on a fixture library of a new Mac: nothing is set, and what is set is only written down. A stand-in for Home
//! lies under it.
//!
//! `to <1-6>` plays to a scene, `next` and `back` as the keys do, `pull <share>` puts the window so far on the way to the next one
//! and holds it there, `pull` lets go. `swipe <dx> <dy> <seconds> [still|flick]` are two fingers on the trackpad: `still` rests
//! before it lets go, `flick` has macOS's momentum after it. `leave` is what a menu does that asks for a page. `again` begins anew.
//! `film` says how evenly the pictures came since it was asked last, and when the first other one was there.
//!
//! `running <collection>|none` is what Freshcoat shows already, `apart on|off` lets each display have its own, `delete <collection>`,
//! `library <counts>` takes away all collections and makes one of so many pictures for each number,
//! `login off|on|approval|unknown|refuse`, `lock-state off|not-installed|not-started|on|picked [<app>]|
//! refused <why>`, `problem <words>`.
//! `state` says what would lie on the desktop.

use std::{cell::Cell, rc::Rc, time::Duration};

use freshcoat_desktop::LoginItemStatus;
use freshcoat_kit::{Showing, WallpaperCollection};
use freshcoat_model::{LockScreenNow, LockScreenRefusal, LockScreenState, WallpaperModel, fixtures::Fixture};
use freshcoat_ui::{lab, page, poster, theme};
use freshcoat_welcome::{LoginSwitch, Welcome, WelcomeDid};
use gpui::{
    App, AppContext, Context, Entity, Focusable, IntoElement, ParentElement, PlatformInput, Render, ScrollDelta, ScrollEvent, Styled,
    TouchPhase, Window, div, point, prelude::FluentBuilder, px,
};

struct Bench {
    welcome: Option<Entity<Welcome>>,
    shows_home: bool,
    login: LoginSwitch,
    model: Entity<WallpaperModel>,
}

impl Bench {
    fn begin(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (model, login) = (self.model.clone(), self.login.clone());
        let welcome = cx.new(|cx| Welcome::new(model, login, window, cx));
        window.focus(&welcome.focus_handle(cx), cx);
        cx.subscribe(&welcome, |own, _, did: &WelcomeDid, cx| {
            eprintln!("{did:?}");
            own.shows_home = true;
            if *did == WelcomeDid::Gone {
                own.welcome = None;
            }
            cx.notify();
        })
        .detach();
        (self.welcome, self.shows_home) = (Some(welcome), false);
        cx.notify();
    }
}

impl Render for Bench {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let tile = |i: u32| div().w(px(300.0)).h(px(188.0)).rounded(px(14.0)).bg(gpui::hsla(0.06 * i as f32, 0.45, 0.42, 1.0));
        let home = div()
            .absolute()
            .inset_0()
            .bg(theme::ground())
            .child(div().p(px(48.0)).pt(px(90.0)).child(poster("Home", 90.0, 118.0)))
            .child(div().px(px(48.0)).flex().flex_wrap().gap(px(20.0)).children((0..12).map(tile)));
        page()
            .when(self.shows_home, |el| el.child(home))
            .children(self.welcome.clone().map(|welcome| div().absolute().inset_0().child(welcome)))
    }
}

/// As gpui hands on what a trackpad sends: a beginning, many small steps, an end, and momentum that looks like more steps.
fn swipe(words: &str, window: &mut Window, cx: &mut App) {
    const EVERY: Duration = Duration::from_millis(8);
    let numbers: Vec<f32> = words.split_whitespace().filter_map(|word| word.parse().ok()).collect();
    let [dx, dy, seconds] = numbers[..] else { return eprintln!("swipe <dx> <dy> <seconds> [still|flick]") };
    let (is_still, has_momentum) = (words.ends_with("still"), words.ends_with("flick"));
    let count = (seconds / EVERY.as_secs_f32()).ceil().max(1.0);
    let send = move |touch_phase, part: f32, cx: &mut gpui::AsyncWindowContext| {
        let delta = ScrollDelta::Pixels(point(px(dx * part / count), px(dy * part / count)));
        let event = ScrollEvent { position: point(px(700.0), px(450.0)), delta, touch_phase, ..Default::default() };
        cx.update(|window, cx| _ = window.dispatch_event(PlatformInput::Scroll(event), cx)).ok();
    };
    let steps = async move |cx: &mut gpui::AsyncWindowContext| {
        send(TouchPhase::Started, 0.0, cx);
        for _ in 0..count as usize {
            cx.background_executor().timer(EVERY).await;
            send(TouchPhase::Moved, 1.0, cx);
        }
        if is_still {
            cx.background_executor().timer(Duration::from_millis(200)).await;
        }
        send(TouchPhase::Ended, 0.0, cx);
        for step in 0..if has_momentum { 90 } else { 0 } {
            cx.background_executor().timer(EVERY).await;
            send(TouchPhase::Moved, 0.96_f32.powi(step), cx);
        }
    };
    window.spawn(cx, steps).detach();
}

fn main() {
    lab::run("Welcome", (1440.0, 900.0), |window, cx| {
        freshcoat_model::init(cx);
        let fixture = Fixture { showing: None, place: None, ..Fixture::default() };
        let (model, driver) = (fixture.model(cx), fixture.driver);
        let status = Rc::new(Cell::new(LoginItemStatus::Off));
        let refuses = Rc::new(Cell::new(false));
        let (now, set, refused) = (status.clone(), status.clone(), refuses.clone());
        let login = LoginSwitch {
            status: Rc::new(move || now.get()),
            set: Rc::new(move |on| {
                if refused.get() {
                    return Err("Operation not permitted".to_owned());
                }
                set.set(if on { LoginItemStatus::On } else { LoginItemStatus::Off });
                Ok(())
            }),
        };
        let bench = cx.new(|cx| {
            let mut bench = Bench { welcome: None, shows_home: false, login, model: model.clone() };
            bench.begin(window, cx);
            bench
        });
        let on = |name, cx: &mut App, act: fn(&mut Welcome, &str, &mut Context<Welcome>)| {
            let bench = bench.clone();
            lab::command(name, cx, move |rest, _, cx| {
                if let Some(welcome) = bench.read(cx).welcome.clone() {
                    welcome.update(cx, |welcome, cx| act(welcome, rest.trim(), cx));
                }
            });
        };
        on("to", cx, |welcome, rest, cx| welcome.go_to(rest.parse().unwrap_or(1), cx));
        on("next", cx, |welcome, _, cx| welcome.on(true, cx));
        on("back", cx, |welcome, _, cx| welcome.on(false, cx));
        on("pull", cx, |welcome, rest, cx| welcome.pull(rest.parse().ok(), cx));
        on("film", cx, |welcome, _, _| eprintln!("{}", welcome.report()));
        on("leave", cx, |welcome, _, cx| welcome.leave(cx));
        lab::command("swipe", cx, swipe);
        let again = bench.clone();
        lab::command("again", cx, move |_, window, cx| again.update(cx, |bench, cx| bench.begin(window, cx)));

        let with = |name, cx: &mut App, act: fn(&mut WallpaperModel, &str, &mut Context<WallpaperModel>)| {
            let model = model.clone();
            lab::command(name, cx, move |rest, _, cx| model.update(cx, |model, cx| act(model, rest.trim(), cx)));
        };
        with("running", cx, |model, id, cx| match id {
            "none" => model.stop(cx),
            id => model.set(Showing::Collection(id.to_owned()), None, cx),
        });
        with("apart", cx, |model, to, cx| model.set_separate(to == "on", cx));
        with("delete", cx, |model, id, cx| model.delete_collection(id, cx));
        with("library", cx, |model, counts, cx| {
            let mut pictures: Vec<_> = model.pictures().keys().cloned().collect();
            pictures.sort();
            model.collections().to_vec().iter().for_each(|collection| model.delete_collection(&collection.id, cx));
            for (index, count) in counts.split_whitespace().filter_map(|count| count.parse::<usize>().ok()).enumerate() {
                let own: Vec<_> = pictures.iter().cycle().skip(index * 7).take(count).cloned().collect();
                model.save_collection(&WallpaperCollection::new(format!("Collection {}", index + 1), own), cx);
            }
            model.dismiss_notice(cx);
        });
        with("problem", cx, |model, words, cx| model.show_problem(words.to_owned(), cx));
        with("state", cx, |model, _, _| {
            let shown = model.running(None).map(|running| running.showing.clone());
            eprintln!("on the desktop: {shown:?}, moves on the lock screen: {}", model.moves_on_lock_screen());
        });
        lab::command("lock-state", cx, move |state, _, cx| {
            let state = match state.split_once(' ').unwrap_or((state, "")) {
                ("not-installed", _) => LockScreenState::NotInstalled,
                ("not-started", _) => LockScreenState::NotStarted,
                ("on", _) => LockScreenState::On { playing: false },
                ("picked", app) => LockScreenState::Refused(LockScreenRefusal::Picked((!app.is_empty()).then(|| app.to_owned()))),
                ("refused", why) => LockScreenState::Refused(why.into()),
                _ => LockScreenState::Off,
            };
            driver.say_lock_screen(LockScreenNow { state, pictures: Vec::new(), ..Default::default() });
            model.update(cx, |model, cx| model.refresh(cx));
        });
        lab::command("login", cx, move |to, _, _| {
            refuses.set(to == "refuse");
            status.set(match to {
                "on" => LoginItemStatus::On,
                "approval" => LoginItemStatus::NeedsApproval,
                "unknown" => LoginItemStatus::Unknown,
                _ => LoginItemStatus::Off,
            });
        });
        bench
    });
}
