//! What macOS makes of the lock screen, pretended. `lock off|starting|on|playing|not-started|switched-off|full|
//! not-installed`, `lock picked [<app>]` (another wallpaper was set, by that app), `lock copy <path of an app>`,
//! `lock refused <words>`, `loop still|waiting|making <share>|ready|failed <words>`, `loop-of <display> …`,
//! `rest low|hot|battery|none`, `ahead <ready> <all> [full]`, `other <display> [<app>]|none` (the same on one display), `behind <picture>|none` (the desktop still shows this one), `separate <collection> <display>` (set there, nothing
//! elsewhere), `show <picture or collection> [<display>]`, `photo [<file>]` (a photo is on, or this photo or video). Until the
//! first `lock`, the switch does what the real one does: it starts, then it is on.

use std::{cell::RefCell, collections::HashMap, rc::Rc, time::Duration};

use freshcoat::settings::lock_screen::{AskRest, Goes, Open};
use freshcoat_kit::Showing;
use freshcoat_model::{
    Ahead, Limit, LockScreenNow, LockScreenPicture, LockScreenRefusal, LockScreenState, LoopState, RecordingDriver, Rest, WallpaperModel,
    fixtures,
};
use freshcoat_ui::lab;
use gpui::{App, Entity, Global, Subscription};

#[derive(Default)]
struct Pretend {
    /// None: as the switch says.
    state: Option<LockScreenState>,
    started: bool,
    movement: Option<LoopState>,
    movements: HashMap<String, LoopState>,
    /// The display, and the app that set something there.
    other: Option<(String, Option<String>)>,
    behind: Option<String>,
    rest: Option<Rest>,
    ahead: Ahead,
}

struct Kept(#[allow(dead_code)] Subscription);
impl Global for Kept {}

type Held = Rc<RefCell<Pretend>>;

pub fn install(model: &Entity<WallpaperModel>, driver: &Rc<RecordingDriver>, cx: &mut App) -> (AskRest, Open) {
    let held = Held::default();
    let say = {
        let (held, model, driver) = (held.clone(), model.clone(), driver.clone());
        move |cx: &mut App| {
            let now = now(&held.borrow(), model.read(cx));
            if now != *driver.lock_screen.borrow() {
                driver.say_lock_screen(now);
            }
        }
    };
    let watch = cx.observe(model, {
        let (held, say) = (held.clone(), say.clone());
        move |model, cx| {
            let is_on = model.read(cx).moves_on_lock_screen();
            if !is_on {
                held.borrow_mut().started = false;
            } else if !held.borrow().started {
                let (held, say, wait) = (held.clone(), say.clone(), cx.background_executor().timer(Duration::from_millis(1400)));
                cx.spawn(async move |cx| {
                    wait.await;
                    held.borrow_mut().started = true;
                    cx.update(|cx| say(cx));
                })
                .detach();
            }
            say(cx);
        }
    });
    cx.set_global(Kept(watch));

    lab::command("lock", cx, {
        let (held, say, model) = (held.clone(), say.clone(), model.clone());
        move |what, _, cx| {
            let refused = LockScreenState::Refused;
            let state = match what.split_once(' ').unwrap_or((what, "")) {
                ("off", _) => LockScreenState::Off,
                ("starting", _) => LockScreenState::Starting,
                ("on", _) => LockScreenState::On { playing: false },
                ("playing", _) => LockScreenState::On { playing: true },
                ("not-started", _) => LockScreenState::NotStarted,
                ("not-installed", _) => LockScreenState::NotInstalled,
                ("switched-off", _) => refused(LockScreenRefusal::SwitchedOff),
                ("picked", app) => refused(LockScreenRefusal::Picked(named(app))),
                ("copy", app) => refused(LockScreenRefusal::OtherCopy(app.into())),
                ("full", _) => refused(LockScreenRefusal::Full),
                ("refused", why) => refused(why.into()),
                _ => return println!("no lock {what}"),
            };
            let is_on = state != LockScreenState::Off;
            held.borrow_mut().state = Some(state);
            model.update(cx, |model, cx| model.set_moves_on_lock_screen(is_on, cx));
            say(cx);
        }
    });
    lab::command("loop", cx, {
        let (held, say) = (held.clone(), say.clone());
        move |what, _, cx| {
            held.borrow_mut().movement = movement(what);
            say(cx);
        }
    });
    lab::command("loop-of", cx, {
        let (held, say) = (held.clone(), say.clone());
        move |what, _, cx| {
            if let Some((display, movement)) = what.split_once(' ').and_then(|(display, what)| Some((display, movement(what)?))) {
                held.borrow_mut().movements.insert(display.into(), movement);
            }
            say(cx);
        }
    });
    lab::command("other", cx, {
        let (held, say) = (held.clone(), say.clone());
        move |what, _, cx| {
            let (display, app) = what.split_once(' ').unwrap_or((what, ""));
            held.borrow_mut().other = (display != "none").then(|| (display.to_owned(), named(app)));
            say(cx);
        }
    });
    lab::command("behind", cx, {
        let (held, say) = (held.clone(), say.clone());
        move |picture, _, cx| {
            held.borrow_mut().behind = (picture != "none").then(|| picture.to_owned());
            say(cx);
        }
    });
    lab::command("separate", cx, {
        let model = model.clone();
        move |what, _, cx| {
            let Some((id, display)) = what.split_once(' ') else { return };
            model.update(cx, |model, cx| {
                model.stop(cx);
                model.set(Showing::Collection(id.into()), Some(display), cx);
            });
        }
    });
    lab::command("show", cx, {
        let model = model.clone();
        move |what, _, cx| {
            let (id, display) = what.split_once(' ').map_or((what, None), |(id, display)| (id, Some(display)));
            model.update(cx, |model, cx| {
                let showing = match model.collection(id) {
                    Some(_) => Showing::Collection(id.into()),
                    None => Showing::Picture(id.into()),
                };
                model.set(showing, display, cx);
            });
        }
    });
    lab::command("photo", cx, {
        let model = model.clone();
        move |file, _, cx| {
            let harbour = model.read(cx).folder.root.join("Harbour.png");
            let file = if file.is_empty() { harbour } else { file.into() };
            if !file.exists()
                && let Err(problem) = fixtures::photo_file(model.read(cx), "starter-golden-pour", &file)
            {
                return println!("no photo: {problem}");
            }
            let (model, brought) = (model.clone(), model.update(cx, |model, cx| model.bring_in(vec![file], cx)));
            cx.spawn(async move |cx| {
                for photo in brought.await {
                    model.update(cx, |model, cx| {
                        let picture = model.keep_photo(&photo, cx);
                        model.set(Showing::Picture(picture.id), None, cx);
                    });
                }
            })
            .detach();
        }
    });
    lab::command("rest", cx, {
        let (held, say) = (held.clone(), say.clone());
        move |what, window, cx| {
            held.borrow_mut().rest = match what {
                "low" => Some(Rest::LowPower),
                "hot" => Some(Rest::Hot),
                "battery" => Some(Rest::Battery),
                _ => None,
            };
            say(cx);
            window.refresh();
        }
    });
    lab::command("ahead", cx, {
        let (held, say) = (held.clone(), say.clone());
        move |what, _, cx| {
            let count = |at| what.split(' ').nth(at).and_then(|word| word.parse().ok()).unwrap_or(0);
            held.borrow_mut().ahead = Ahead {
                ready: count(0),
                all: count(1),
                limit: what.ends_with("full").then_some(Limit::Room).or(what.ends_with("disk").then_some(Limit::Disk)),
            };
            say(cx);
        }
    });
    let rest: AskRest = Rc::new(move || held.borrow().rest.filter(|rest| *rest != Rest::Battery));
    (rest, Rc::new(|to: Goes, _: &mut App| println!("would open: {to:?}")))
}

fn named(app: &str) -> Option<String> {
    (!app.is_empty()).then(|| app.to_owned())
}

fn movement(what: &str) -> Option<LoopState> {
    Some(match what.split_once(' ').unwrap_or((what, "")) {
        ("still", _) => LoopState::Still,
        ("waiting", _) => LoopState::Waiting,
        ("making", share) => LoopState::Making(share.parse().unwrap_or(0.0)),
        ("ready", _) => LoopState::Ready("/films/loop.mov".into()),
        ("failed", "") => LoopState::Failed("There is less than 3 GB of free space on this Mac.".into()),
        ("failed", why) => LoopState::Failed(why.into()),
        _ => return None,
    })
}

fn now(held: &Pretend, model: &WallpaperModel) -> LockScreenNow {
    let state = match &held.state {
        Some(state) => state.clone(),
        None if !model.moves_on_lock_screen() => LockScreenState::Off,
        None if !held.started => LockScreenState::Starting,
        None => LockScreenState::On { playing: false },
    };
    let picture = |display: &freshcoat_kit::DisplayInfo| {
        if let Some((_, app)) = held.other.as_ref().filter(|(other, _)| *other == display.id) {
            let still = "/System/Library/Desktop Pictures/Other.heic".into();
            return Some(LockScreenPicture {
                display: display.id.clone(),
                still,
                recipe: None,
                movement: LoopState::Still,
                is_declined: true,
                other_app: app.clone(),
            });
        }
        let next = model.recipe(&model.showing(Some(&display.id))?.slot)?;
        let recipe = held.behind.as_ref().and_then(|id| Some(model.picture(id)?.recipe.clone())).unwrap_or(next);
        let movement = match held.movements.get(&display.id).or(held.movement.as_ref()) {
            _ if !model.movement(&recipe).moves() => LoopState::Still,
            Some(movement) => movement.clone(),
            None => LoopState::Ready("/films/loop.mov".into()),
        };
        let still = model.folder.desktop().join("still.heic");
        let recipe = Some(recipe);
        Some(LockScreenPicture { display: display.id.clone(), still, recipe, movement, is_declined: false, other_app: None })
    };
    LockScreenNow { state, pictures: model.displays().iter().filter_map(picture).collect(), ahead: held.ahead, rest: held.rest }
}
