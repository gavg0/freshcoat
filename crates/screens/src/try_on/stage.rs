//! The windows around a try-on: Freshcoat's own goes away and comes back, other apps hide, the panel floats.
//!
//! However it ends (a button, a key, the time, the screen locking, Freshcoat's window coming back), the session ends with it,
//! and that puts the old wallpaper back. If Freshcoat crashes, the engine does it when the try-on's time is up.

use std::{any::Any, rc::Rc, time::Duration};

use freshcoat_desktop::TryOnProblem;
use freshcoat_kit::{DisplayInfo, Showing};
use freshcoat_model::{TryThis, WallpaperModel};
use gpui::{App, AppContext, AsyncApp, BorrowAppContext, Entity, Global, Subscription, Window, WindowHandle};

use super::{
    backstage::{Backstage, Moment, Shell},
    session::{End, TryOnSession},
    view::PanelRoot,
};

/// Longer than it takes to leave full screen.
const LEAVES: Duration = Duration::from_secs(3);
/// The panel fades and the window comes back meanwhile.
const PARTS: Duration = Duration::from_millis(260);

/// Who hides windows here, and the try-on that is up.
struct Stages {
    backstage: Rc<dyn Backstage>,
    stage: Option<Stage>,
    /// Counts try-ons, so what comes late for one doesn't touch the next.
    number: usize,
}

impl Global for Stages {}

struct Stage {
    /// None while the window still leaves full screen.
    session: Option<Entity<TryOnSession>>,
    panel: Option<WindowHandle<PanelRoot>>,
    home: Shell,
    was_full_screen: bool,
    is_closing: bool,
    _hears: Option<Box<dyn Any>>,
    _ends: Option<Subscription>,
}

/// Like `init`, with another backstage: a recording one that you keep a hold of.
pub fn init_with(backstage: Rc<dyn Backstage>, cx: &mut App) {
    let known = cx.try_global::<Stages>().map(|stages| stages.number);
    let first = known.is_none();
    cx.set_global(Stages { backstage, stage: None, number: known.unwrap_or(0) });
    freshcoat_model::set_try_on(cx, super::try_on);
    if first {
        cx.on_app_quit(|cx| {
            // The wallpaper is put back by the model. One that closes may not have got to its apps yet.
            cx.global::<Stages>().backstage.bring_others_back();
            std::future::ready(())
        })
        .detach();
    }
}

/// The session that is up, for whoever shows it where no panel is opened.
pub fn current(cx: &App) -> Option<Entity<TryOnSession>> {
    cx.try_global::<Stages>()?.stage.as_ref()?.session.clone()
}

fn display_of(window: &Window, model: &WallpaperModel, cx: &App) -> String {
    // gpui writes a UUID in small letters, macOS in large ones.
    let uuid = window.display(cx).and_then(|display| display.uuid().ok()).map(|uuid| uuid.to_string());
    let is_it = |display: &&DisplayInfo| uuid.as_ref().is_some_and(|uuid| uuid.eq_ignore_ascii_case(&display.id));
    model.displays().iter().find(is_it).map_or_else(|| model.main_display().id, |display| display.id.clone())
}

pub fn open(this: TryThis, model: &Entity<WallpaperModel>, window: &mut Window, cx: &mut App) {
    if !cx.has_global::<Stages>() {
        super::init(cx);
    }
    let stages = cx.global::<Stages>();
    let up = stages.stage.as_ref().filter(|stage| !stage.is_closing);
    if let Some(stage) = up {
        // One that still leaves full screen goes on with what it began with.
        if let Some(session) = stage.session.clone() {
            replace(this, session, model, cx);
        }
        return;
    }
    let (home, backstage, display) = (Shell::of(window), stages.backstage.clone(), display_of(window, model.read(cx), cx));
    let problem = model.read(cx).try_on_problem(Some(&display));
    let was_full_screen = backstage.is_full_screen(&home);
    // Its own full screen is one it can leave.
    if let Some(problem) = problem.filter(|problem| !(was_full_screen && *problem == TryOnProblem::FullScreen)) {
        return offer(this, problem, model, cx);
    }
    let (number, before) = cx.update_global(|stages: &mut Stages, _| {
        stages.number += 1;
        let before = stages.stage.replace(Stage {
            session: None,
            panel: None,
            home: home.clone(),
            was_full_screen,
            is_closing: false,
            _hears: None,
            _ends: None,
        });
        (stages.number, before)
    });
    // The one before was still closing.
    if let Some(panel) = before.and_then(|before| before.panel) {
        remove(panel, cx);
    }
    let model = model.clone();
    // Outside of this event: macOS answers some of this at once, with events of its own.
    cx.spawn(async move |cx| {
        let (tell, heard) = async_channel::unbounded();
        let hears = backstage.watch(&home, tell);
        cx.update(|cx| with(number, cx, |stage| stage._hears = Some(hears)));
        if was_full_screen && !leaves_full_screen(&this, &display, &home, &backstage, &heard, &model, cx).await {
            cx.update(|cx| drop_stage(number, cx));
            return;
        }
        let session = cx.update(|cx| begin(this, &model, &display, number, cx));
        // It ends at once when the state can't be written.
        let is_up = |cx: &mut AsyncApp| cx.update(|cx| session.read(cx).end().is_none());
        if !is_up(cx) {
            return;
        }
        backstage.hide_others();
        if backstage.has_panel() {
            show_panel(&session, number, &backstage, cx).await;
        }
        if !is_up(cx) {
            return;
        }
        backstage.take_off(&home);
        while let Ok(moment) = heard.recv().await {
            if cx.update(|cx| hear(moment, number, cx)) {
                return;
            }
        }
    })
    .detach();
}

/// Whether it is out and the picture can be tried on now.
async fn leaves_full_screen(
    this: &TryThis,
    display: &str,
    home: &Shell,
    backstage: &Rc<dyn Backstage>,
    heard: &async_channel::Receiver<Moment>,
    model: &Entity<WallpaperModel>,
    cx: &mut AsyncApp,
) -> bool {
    // A full-screen window can't be taken off the screen: its Space would stay, empty.
    backstage.toggle_full_screen(home);
    let executor = cx.background_executor().clone();
    let mut waited = Duration::ZERO;
    while backstage.is_full_screen(home) || heard.is_empty() {
        const TICK: Duration = Duration::from_millis(30);
        if waited > LEAVES {
            let words = "The window didn't leave full screen. Leave it yourself, then try the picture on.";
            cx.update(|cx| model.update(cx, |model, cx| model.show_problem(words, cx)));
            return false;
        }
        executor.timer(TICK).await;
        waited += TICK;
    }
    // The Space behind it may need another moment to be the one in front.
    let mut problem = cx.update(|cx| model.read(cx).try_on_problem(Some(display)));
    for _ in 0..4 {
        if problem != Some(TryOnProblem::FullScreen) {
            break;
        }
        executor.timer(Duration::from_millis(200)).await;
        problem = cx.update(|cx| model.read(cx).try_on_problem(Some(display)));
    }
    let Some(problem) = problem else { return true };
    backstage.toggle_full_screen(home);
    cx.update(|cx| offer(this.clone(), problem, model, cx));
    false
}

/// It can't be put back: says why, and offers to set it for good where that works.
fn offer(this: TryThis, problem: TryOnProblem, model: &Entity<WallpaperModel>, cx: &mut App) {
    model.update(cx, |model, cx| {
        if !problem.can_set() {
            return model.show_problem(problem.to_string(), cx);
        }
        model.show_with(problem.to_string(), "Set it instead", cx, move |model, cx| {
            let known = this.picture.clone().filter(|id| model.picture(id).is_some());
            let known = known.or_else(|| model.picture_like(&this.recipe).map(|picture| picture.id.clone()));
            let id = known.unwrap_or_else(|| model.keep(&this.recipe, Some(&this.name), None, cx).id);
            model.put_on(Showing::Picture(id), None, cx);
        });
    });
}

fn with<T>(number: usize, cx: &mut App, change: impl FnOnce(&mut Stage) -> T) -> Option<T> {
    cx.update_global(|stages: &mut Stages, _| if stages.number == number { stages.stage.as_mut().map(change) } else { None })
}

fn drop_stage(number: usize, cx: &mut App) {
    let gone = cx.update_global(|stages: &mut Stages, _| if stages.number == number { stages.stage.take() } else { None });
    drop(gone);
}

fn begin(this: TryThis, model: &Entity<WallpaperModel>, display: &str, number: usize, cx: &mut App) -> Entity<TryOnSession> {
    let session = cx.new(|cx| TryOnSession::new(this, model.clone(), Some(display.to_owned()), cx));
    take_up(&session, number, cx);
    session.update(cx, |session, cx| session.begin(cx));
    session
}

fn take_up(session: &Entity<TryOnSession>, number: usize, cx: &mut App) {
    let ends = cx.subscribe(session, move |_, _: &End, cx| close(number, cx));
    let before = with(number, cx, |stage| (stage.session.replace(session.clone()), stage._ends.replace(ends)));
    drop(before);
}

/// Another try-on while one is up: the windows are away already, only the pictures change.
fn replace(this: TryThis, old: Entity<TryOnSession>, model: &Entity<WallpaperModel>, cx: &mut App) {
    let (number, display) = (cx.global::<Stages>().number, old.read(cx).display().to_owned());
    let session = begin(this, model, &display, number, cx);
    old.update(cx, |old, cx| old.overtake(cx));
    if let Some(panel) = with(number, cx, |stage| stage.panel).flatten() {
        panel.update(cx, |root, _, cx| root.view.update(cx, |view, cx| view.look_at(session, cx))).ok();
    }
}

/// Whether that was the end.
fn hear(moment: Moment, number: usize, cx: &mut App) -> bool {
    let Some(Some(session)) = with(number, cx, |stage| stage.session.clone().filter(|_| !stage.is_closing)) else { return true };
    match moment {
        Moment::Sleeps | Moment::WindowIsBack => session.update(cx, |session, cx| session.put_back(cx)),
        Moment::LeftFullScreen => {}
        Moment::DisplaysChanged => {
            session.read(cx).model().clone().update(cx, |model, cx| model.refresh(cx));
            let display = display_info(&session, cx);
            let panel = with(number, cx, |stage| stage.panel).flatten();
            let backstage = cx.global::<Stages>().backstage.clone();
            if let Some(shell) = panel.and_then(|panel| panel.update(cx, |_, window, _| Shell::of(window)).ok()) {
                cx.spawn(async move |_| backstage.place_panel(&shell, display.as_ref())).detach();
            }
        }
    }
    session.read(cx).end().is_some()
}

fn remove(panel: WindowHandle<PanelRoot>, cx: &mut App) {
    panel.update(cx, |_, window, _| window.remove_window()).ok();
}

fn display_info(session: &Entity<TryOnSession>, cx: &App) -> Option<DisplayInfo> {
    let session = session.read(cx);
    session.model().read(cx).displays().iter().find(|display| display.id == session.display()).cloned()
}

async fn show_panel(session: &Entity<TryOnSession>, number: usize, backstage: &Rc<dyn Backstage>, cx: &mut AsyncApp) {
    let opened = cx.update(|cx| PanelRoot::open(session, cx));
    let panel = match opened.await {
        Ok(panel) => panel,
        Err(error) => {
            eprintln!("the panel did not open: {error:#}");
            // Without it nobody could end the try-on but by asking for the window.
            cx.update(|cx| session.update(cx, |session, cx| session.put_back(cx)));
            return;
        }
    };
    let ready = cx.update(|cx| {
        if with(number, cx, |stage| stage.panel = Some(panel)).is_none() {
            remove(panel, cx);
            return None;
        }
        let shell = panel.update(cx, |_, window, _| Shell::of(window)).ok()?;
        Some((shell, display_info(session, cx)))
    });
    if let Some((shell, info)) = ready {
        backstage.show_panel(&shell, info.as_ref());
    }
}

/// Everything comes back. The panel goes last.
fn close(number: usize, cx: &mut App) {
    let backstage = cx.global::<Stages>().backstage.clone();
    let taken = with(number, cx, |stage| {
        let is_first = !std::mem::replace(&mut stage.is_closing, true);
        is_first.then(|| (stage._hears.take(), stage.home.clone(), stage.was_full_screen))
    });
    let Some(Some((hears, home, was_full_screen))) = taken else { return };
    cx.spawn(async move |cx| {
        drop(hears);
        backstage.bring_others_back();
        backstage.bring_back(&home);
        if was_full_screen {
            backstage.toggle_full_screen(&home);
        }
        cx.background_executor().timer(PARTS).await;
        cx.update(|cx| {
            let panel = with(number, cx, |stage| stage.panel.take()).flatten();
            if let Some(panel) = panel {
                remove(panel, cx);
            }
            drop_stage(number, cx);
        });
    })
    .detach();
}
