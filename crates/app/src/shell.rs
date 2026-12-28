//! The app around the window: one window that hides instead of closing, the menu bar item that stays, and everything that is
//! asked from outside.

use std::{
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

use freshcoat_agent::Agents;
use freshcoat_desktop::{MacDownloads, RealMac, is_visiting, offload};
use freshcoat_kit::WallpaperFolder;
use freshcoat_model::{Navigator, Route, WallpaperModel};
use freshcoat_ui::{lab, lights, sound};
use freshcoat_update::{Came, alive, came_up};
use gpui::{
    ActivationPolicy, App, AppContext, BorrowAppContext, Entity, FutureExt, Global, Task, TitlebarOptions, Window, WindowBounds,
    WindowHandle, WindowOptions, point, px,
};

use crate::{
    actions,
    ask::{Ask, Asks, files},
    mac,
    menu_bar::MenuBar,
    menus,
    only_one::{Door, OnlyOne},
    pages,
    place::{LEAST, WindowPlace},
    root::Root,
    settings::{Outside, library},
    updates::Updates,
};

/// How long a hidden window is kept as it was left. Then it is closed for real, unless a page is open that would be lost.
const KEPT: Duration = Duration::from_secs(60);

/// Longer than it takes to leave full screen. After that macOS refused, and the window stays.
const LEAVES: Duration = Duration::from_secs(5);

pub struct Shell {
    pub model: Entity<WallpaperModel>,
    pub navigator: Entity<Navigator>,
    pub asks: Asks,
    pub updates: Entity<Updates>,
    /// None: this Freshcoat may not let any in, because its library or its place isn't its own.
    pub agents: Option<Entity<Agents>>,
    window: Option<WindowHandle<Root>>,
    is_open: bool,
    /// A window opens a moment after it was asked for. What came for it meanwhile waits here.
    opening: Option<Vec<PathBuf>>,
    letting_go: Option<Task<()>>,
    /// Closes the window once it is out of full screen.
    closing: Option<Task<()>>,
    saving: Option<Task<()>>,
    /// As long as these live, this is the Freshcoat of its library.
    _own: (Option<Entity<MenuBar>>, Option<OnlyOne>, Option<Door>),
}

impl Global for Shell {}

/// A build under another name keeps a library of its own, or it and the official Freshcoat would share one.
fn keep_apart() {
    if RealMac::NAME == "Freshcoat" || std::env::var_os("FRESHCOAT_SUPPORT_DIR").is_some() {
        return;
    }
    let Some(home) = std::env::home_dir() else { return };
    // SAFETY: the first thing the program does, so nobody else reads the environment.
    unsafe { std::env::set_var("FRESHCOAT_SUPPORT_DIR", home.join("Library/Application Support").join(RealMac::NAME)) };
}

pub fn run() {
    if freshcoat_render::answer_try() || freshcoat_update::answer() {
        return;
    }
    keep_apart();
    let library = WallpaperFolder::live().root;
    if freshcoat_agent::answer(&library) {
        return;
    }
    let is_visiting = is_visiting();
    let only = match OnlyOne::claim_or_knock(&library, is_visiting) {
        Ok(Some(only)) => Some(only),
        Ok(None) => {
            println!("Freshcoat is already running with this library, and was asked to show its window.");
            return;
        }
        Err(error) => {
            // The page says what is wrong with the library.
            eprintln!("the library can't be claimed: {error}");
            None
        }
    };
    let came = came_up(&library);
    if only.is_some() {
        let library = library.clone();
        // The thread goes on without anybody waiting for it.
        drop(offload(move || MacDownloads::sweep(&library)));
    }
    let (asks, heard) = Asks::new();
    let app = gpui_platform::application();
    app.on_open_urls({
        let asks = asks.clone();
        move |urls| asks.tell(Ask::Files(files(&urls)))
    });
    app.on_reopen({
        let asks = asks.clone();
        move |_| asks.tell(Ask::Open)
    });
    app.run(move |cx| {
        mac::on_quit_in_the_dock({
            let asks = asks.clone();
            move || asks.tell(Ask::Leave)
        });
        let quietly = mac::launched_at_login();
        if quietly {
            cx.set_activation_policy(ActivationPolicy::Accessory);
        }
        freshcoat_ui::init(cx);
        freshcoat_model::init(cx);
        let model = cx.new(WallpaperModel::live);
        let is_newer = matches!(came, Some(Came::Newer { .. }));
        model.update(cx, |model, cx| {
            if is_newer {
                model.begin_trial();
            }
            model.start(cx);
        });
        let door = Door::new(&library, {
            let asks = asks.clone();
            move || asks.tell(if is_visiting { Ask::Quit } else { Ask::Open })
        });
        if is_visiting {
            model.update(cx, |model, cx| model.show("This Freshcoat runs from the disk image. Drag it to Applications to keep it.", cx));
        }
        if is_newer {
            say_alive(&library, !quietly, model.clone(), cx);
        }
        let bar = MenuBar::new(model.clone(), asks.clone(), cx);
        let agents = (only.is_some() && !is_visiting).then(|| cx.new(|cx| Agents::new(model.clone(), cx)));
        cx.default_global::<Outside>().with_sounds();
        install(model, agents, asks, heard, (Some(bar), only, Some(door)), cx);
        if let Some(came) = came {
            let updates = cx.global::<Shell>().updates.clone();
            updates.update(cx, |updates, cx| updates.arrive(came, cx));
        }
        if !quietly {
            open(cx);
        }
    });
}

/// So long it has to go well.
const IS_UP: Duration = Duration::from_secs(3);

/// After an update somebody stands by to put the old version back. This one works once it has had its window for a while, or
/// when it is quit with one.
fn say_alive(library: &Path, has_window: bool, model: Entity<WallpaperModel>, cx: &mut App) {
    let is_there = move |cx: &App| !has_window || cx.try_global::<Shell>().is_some_and(|shell| shell.window.is_some());
    let own = library.to_owned();
    cx.spawn(async move |cx| {
        while !cx.update(|cx| is_there(cx)) {
            cx.background_executor().timer(Duration::from_millis(100)).await;
        }
        cx.background_executor().timer(IS_UP).await;
        offload(move || alive(&own)).await;
        model.update(cx, WallpaperModel::end_trial);
    })
    .detach();
    let own = library.to_owned();
    cx.on_app_quit(move |cx| {
        if is_there(cx) {
            alive(&own);
        }
        async {}
    })
    .detach();
}

/// What the lab and the app share.
pub fn install(
    model: Entity<WallpaperModel>,
    agents: Option<Entity<Agents>>,
    asks: Asks,
    heard: async_channel::Receiver<Ask>,
    own: (Option<Entity<MenuBar>>, Option<OnlyOne>, Option<Door>),
    cx: &mut App,
) {
    let navigator = cx.new(Navigator::new);
    menus::install(cx);
    pages::introduce(cx);
    let outside = cx.default_global::<Outside>();
    let (updater, sounds) = (outside.updates.clone(), outside.sounds.clone());
    if let Some(folder) = sounds {
        sound::start(folder, model.read(cx).has_sounds(), cx);
    }
    let updates = cx.new(|cx| Updates::new(model.clone(), updater, cx));
    cx.set_global(Shell {
        updates,
        agents,
        model,
        navigator,
        asks: asks.clone(),
        window: None,
        is_open: false,
        opening: None,
        letting_go: None,
        closing: None,
        saving: None,
        _own: own,
    });
    cx.spawn(async move |cx| {
        while let Ok(ask) = heard.recv().await {
            cx.update(|cx| answer(ask, cx));
        }
    })
    .detach();
    // Also reached while no window is there to hear them.
    let tell = |ask: Ask| {
        let asks = asks.clone();
        move |_: &mut App| asks.tell(ask.clone())
    };
    let (open, settings, about, quit) = (tell(Ask::Open), tell(Ask::ToggleSettings), tell(Ask::Go(Route::Settings)), tell(Ask::Leave));
    let end = tell(Ask::Quit);
    let look = tell(Ask::LookForUpdates);
    let (skip, export, import) = (tell(Ask::Skip), tell(Ask::ExportAll), tell(Ask::PickFiles));
    cx.on_action(move |_: &actions::ShowWindow, cx| open(cx));
    cx.on_action(move |_: &actions::ToggleSettings, cx| settings(cx));
    cx.on_action(move |_: &actions::About, cx| about(cx));
    cx.on_action(move |_: &actions::LookForUpdates, cx| look(cx));
    cx.on_action(move |_: &actions::Quit, cx| quit(cx));
    cx.on_action(move |_: &actions::QuitCompletely, cx| end(cx));
    cx.on_action(move |_: &actions::Skip, cx| skip(cx));
    cx.on_action(move |_: &actions::ExportAll, cx| export(cx));
    cx.on_action(move |_: &actions::Import, cx| import(cx));
    cx.on_action(|_: &actions::HideFreshcoat, cx| cx.hide());
    cx.on_action(|_: &actions::HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &actions::ShowAll, cx| cx.unhide_other_apps());
}

pub fn answer(ask: Ask, cx: &mut App) {
    let shell = cx.global::<Shell>();
    let (model, navigator, asks) = (shell.model.clone(), shell.navigator.clone(), shell.asks.clone());
    match ask {
        Ask::Open => open(cx),
        Ask::Go(route) => {
            open(cx);
            navigator.update(cx, |navigator, cx| navigator.open(route, cx));
        }
        Ask::ToggleSettings => {
            let was_open = cx.global::<Shell>().is_open;
            open(cx);
            navigator
                .update(cx, |navigator, cx| if was_open { navigator.toggle_settings(cx) } else { navigator.open(Route::Settings, cx) });
        }
        Ask::LookForUpdates => {
            open(cx);
            navigator.update(cx, |navigator, cx| navigator.open(Route::Settings, cx));
            let updates = cx.global::<Shell>().updates.clone();
            // The page has to be there to hear it.
            cx.defer(move |cx| updates.update(cx, |updates, cx| updates.call(cx)));
        }
        Ask::Set(showing) => model.update(cx, |model, cx| {
            let on = model.home_display();
            model.put_on(showing, on.as_deref(), cx);
        }),
        Ask::Stay => model.update(cx, |model, cx| model.stay(model.home_display().as_deref(), cx)),
        Ask::GoOn => model.update(cx, |model, cx| {
            let on = model.home_display();
            if model.stays(on.as_deref()) { model.go_on(on.as_deref(), cx) } else { model.go_on_again(cx) }
        }),
        Ask::BackToNow => model.update(cx, |model, cx| model.back_to_day(model.home_display().as_deref(), cx)),
        Ask::GoBack(to) => model.update(cx, |model, cx| _ = model.go_back(&to, cx)),
        Ask::Skip => model.update(cx, |model, cx| {
            let on = model.home_display();
            model.skip(on.as_deref(), cx);
        }),
        Ask::ExportAll => library::export_all(&model, cx),
        Ask::PickFiles => library::pick_files(Rc::new(move |ask, _| asks.tell(ask)), &model, cx),
        Ask::Files(files) if files.is_empty() => {}
        Ask::Files(files) => {
            open(cx);
            let shell = cx.global_mut::<Shell>();
            if let Some(waiting) = &mut shell.opening {
                waiting.extend(files);
            } else if let Some(window) = shell.window {
                window.update(cx, |root, _, cx| root.bring_in(files, cx)).ok();
            }
        }
        Ask::Leave => leave(cx),
        Ask::Quit => quit(cx),
    }
}

/// Shows the window as it was left, or a new one.
pub fn open(cx: &mut App) {
    if lab::is_driven() {
        return;
    }
    let shell = cx.global_mut::<Shell>();
    (shell.letting_go, shell.closing) = (None, None);
    let (window, was_open, model) = (shell.window, std::mem::replace(&mut shell.is_open, true), shell.model.clone());
    cx.set_activation_policy(ActivationPolicy::Regular);
    let there = window.is_some_and(|window| window.update(cx, |_, window, _| window.activate_window()).is_ok());
    if !there && cx.global::<Shell>().opening.is_none() {
        cx.global_mut::<Shell>().opening = Some(Vec::new());
        open_new(cx);
    }
    cx.activate(true);
    if !was_open {
        model.update(cx, |model, cx| {
            model.page_opened(cx);
            model.refresh(cx);
        });
    }
}

fn open_new(cx: &mut App) {
    let shell = cx.global::<Shell>();
    let (model, navigator) = (shell.model.clone(), shell.navigator.clone());
    let (display, bounds) = WindowPlace::open(WindowPlace::read(&model.read(cx).folder), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(RealMac::NAME.into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(lights::PLACE.0), px(lights::PLACE.1))),
        }),
        app_owns_titlebar_drag: true,
        window_min_size: Some(LEAST),
        display_id: display.map(|display| display.id()),
        // gpui would drop to 30 frames a second behind other windows, and to 60 on a hot Mac.
        inactive_frame_interval: None,
        low_power_frame_interval: None,
        thermal_frame_interval: None,
        ..Default::default()
    };
    let opened = cx.open_window(options, move |window, cx| {
        window.on_window_should_close(cx, |window, cx| {
            close(window, cx);
            false
        });
        cx.new(|cx| Root::new(model, navigator, window, cx))
    });
    cx.spawn(async move |cx| {
        let opened = opened.await;
        cx.update(|cx| {
            let shell = cx.global_mut::<Shell>();
            let files = shell.opening.take().unwrap_or_default();
            match opened {
                Ok(window) => {
                    shell.window = Some(window);
                    let show = |root: &mut Root, window: &mut Window, cx: &mut gpui::Context<Root>| {
                        mac::leave_window_menu(window);
                        window.activate_window();
                        if !files.is_empty() {
                            root.bring_in(files, cx);
                        }
                    };
                    window.update(cx, show).ok();
                    if !cx.global::<Shell>().is_open {
                        leave(cx);
                    }
                }
                Err(error) => eprintln!("the window did not open: {error:#}"),
            }
        });
    })
    .detach();
}

/// ⌘Q. Without a window there is nothing to leave behind but an app nobody can see.
fn leave(cx: &mut App) {
    let shell = cx.global_mut::<Shell>();
    if let Some(window) = shell.window {
        window.update(cx, |_, window, cx| close(window, cx)).ok();
    } else if shell.opening.is_some() {
        // It goes as soon as it is there.
        shell.is_open = false;
    } else {
        quit(cx);
    }
}

fn quit(cx: &mut App) {
    save_place(cx);
    cx.quit();
}

/// The red button, cmd-W and cmd-Q: the window goes, Freshcoat stays in the menu bar. A copy on the disk image goes altogether,
/// or the image could never be ejected.
pub fn close(window: &mut Window, cx: &mut App) {
    if window.is_fullscreen() {
        return close_after_full_screen(window, cx);
    }
    let place = WindowPlace::of(window, cx);
    let model = cx.global::<Shell>().model.clone();
    place.save(&model.read(cx).folder);
    if let Some(root) = window.root::<Root>().flatten() {
        // It may be the root itself that asks for this.
        cx.defer(move |cx| root.update(cx, |root, cx| root.closes(cx)));
    }
    if lab::is_driven() {
        return;
    }
    if is_visiting() {
        return cx.quit();
    }
    mac::hide(window);
    cx.set_activation_policy(ActivationPolicy::Accessory);
    model.update(cx, |model, cx| {
        model.page_closed(cx);
        // What plays stops.
        cx.notify();
    });
    let letting_go = cx.spawn(async move |cx| {
        cx.background_executor().timer(KEPT).await;
        cx.update(let_go);
    });
    cx.update_global(|shell: &mut Shell, _| (shell.is_open, shell.letting_go) = (false, Some(letting_go)));
}

/// Hidden in full screen, the window would leave an empty Space behind. Asking for Freshcoat meanwhile keeps it open.
fn close_after_full_screen(window: &mut Window, cx: &mut App) {
    if cx.global::<Shell>().closing.is_some() {
        return;
    }
    let left = mac::left_full_screen(window).with_timeout(LEAVES, cx.background_executor());
    window.toggle_fullscreen();
    let closing = window.spawn(cx, async move |cx| {
        let is_out = left.await.is_ok();
        cx.update(|window, cx| {
            cx.global_mut::<Shell>().closing = None;
            if is_out && !window.is_fullscreen() {
                close(window, cx);
            }
        })
        .ok();
    });
    cx.global_mut::<Shell>().closing = Some(closing);
}

fn let_go(cx: &mut App) {
    let shell = cx.global::<Shell>();
    // The other pages are made anew as they were. These have something in hand: Shuffle begins a new wall with every visit.
    let has_work = |route: &Route| matches!(route, Route::Studio | Route::Shuffle | Route::Photo);
    let has_work = shell.navigator.read(cx).pages().iter().any(|page| has_work(&page.route));
    if shell.is_open || has_work {
        return;
    }
    let Some(window) = shell.window else { return };
    let is_asked = window.read_with(cx, |root, cx| root.asking(cx).is_some()).unwrap_or(false);
    if !is_asked {
        cx.global_mut::<Shell>().window = None;
        window.update(cx, |_, window, _| window.remove_window()).ok();
    }
}

/// The window was moved or resized. Written once it rests.
pub fn remember_place(window: &Window, cx: &mut App) {
    if lab::is_driven() || !cx.has_global::<Shell>() {
        return;
    }
    let place = WindowPlace::of(window, cx);
    let folder = cx.global::<Shell>().model.read(cx).folder.clone();
    let saving = cx.background_executor().spawn({
        let timer = cx.background_executor().timer(Duration::from_millis(600));
        async move {
            timer.await;
            place.save(&folder);
        }
    });
    cx.global_mut::<Shell>().saving = Some(saving);
}

fn save_place(cx: &mut App) {
    let shell = cx.global::<Shell>();
    let (window, folder) = (shell.window.filter(|_| shell.is_open), shell.model.read(cx).folder.clone());
    if let Some(window) = window {
        window.update(cx, |_, window, cx| WindowPlace::of(window, cx).save(&folder)).ok();
    }
}

#[cfg(test)]
mod tests;
