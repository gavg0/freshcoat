//! A window to try a page in, driven by commands instead of a mouse and photographed by `scripts/lab.sh`.
//!
//! With `FRESHCOAT_LAB` (a folder) in the environment the window lies behind everything, ignores the mouse of whoever works
//! on this Mac, and does what new lines of `$FRESHCOAT_LAB/commands` say. Without it it is a window like any other.

pub(crate) mod drive;
#[cfg(feature = "photo")]
mod lights;
mod meter;
#[cfg(feature = "photo")]
mod photo;
mod unseen;

use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
};

pub use drive::drive;
use gpui::{
    App, AppContext, Bounds, Context, Entity, Global, IntoElement, ParentElement, Render, Styled, TitlebarOptions, Window, WindowBounds,
    WindowOptions, canvas, div, point, px, size,
};
use meter::Meter;

use crate::theme;

/// The folder of a driven run.
fn folder() -> Option<PathBuf> {
    std::env::var_os("FRESHCOAT_LAB").map(PathBuf::from)
}

pub fn is_driven() -> bool {
    folder().is_some()
}

/// A whole app with one window: what an `examples/lab.rs` is.
pub fn run<V: Render>(name: &'static str, size: (f32, f32), build: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static) {
    if is_driven() {
        unseen::draw_unseen();
    }
    gpui_platform::application().run(move |cx| {
        crate::init(cx);
        open(name, size, cx, build);
    });
}

/// Opens a page in a window of that size. `init` has run.
pub fn open<V: Render>(
    name: &str,
    (wide, tall): (f32, f32),
    cx: &mut App,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
) {
    let driven = is_driven();
    if driven {
        unseen::draw_unseen();
    }
    let mut bounds = Bounds::centered(None, size(px(wide), px(tall)), cx);
    if driven {
        bounds.origin = point(px(4.0), px(40.0));
    }
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(name.to_owned().into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(crate::lights::PLACE.0), px(crate::lights::PLACE.1))),
        }),
        app_owns_titlebar_drag: true,
        focus: !driven,
        // gpui would drop to 30 frames a second behind other windows, and to 60 on a hot Mac.
        inactive_frame_interval: None,
        low_power_frame_interval: None,
        thermal_frame_interval: None,
        ..Default::default()
    };
    cx.on_window_closed(|cx, _| {
        if cx.windows().is_empty() {
            cx.quit();
        }
    })
    .detach();
    let opened = cx.open_window(options, move |window, cx| {
        let page = build(window, cx);
        if driven {
            unseen::go_behind(window, cx);
            drive(window, cx);
            #[cfg(feature = "photo")]
            photo::photograph(window, cx);
        }
        cx.new(|_| Frame { page })
    });
    cx.spawn(async move |_| {
        if let Err(error) = opened.await {
            eprintln!("the window did not open: {error:#}");
        }
    })
    .detach();
    if !driven {
        cx.activate(true);
    }
}

thread_local! {
    static FULL: Cell<bool> = const { Cell::new(false) };
}

/// The pages are to stand as they do in full screen, which a window behind all others can't be.
pub fn is_full() -> bool {
    FULL.get()
}

type Command = Rc<dyn Fn(&str, &mut Window, &mut App)>;

#[derive(Default)]
struct Bench {
    meter: Rc<RefCell<Meter>>,
    commands: Vec<(&'static str, Command)>,
    heard: Option<Rc<RefCell<Vec<crate::sound::Sound>>>>,
}

impl Global for Bench {}

/// Adds a command of the page's own. `f` gets what stands behind its name.
pub fn command(name: &'static str, cx: &mut App, f: impl Fn(&str, &mut Window, &mut App) + 'static) {
    cx.default_global::<Bench>().commands.push((name, Rc::new(f)));
}

/// The page, and a watch on how long its frames take.
struct Frame<V> {
    page: Entity<V>,
}

impl<V: Render> Render for Frame<V> {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let meter = cx.default_global::<Bench>().meter.clone();
        meter.borrow_mut().begin();
        div()
            .size_full()
            .bg(theme::ground())
            .child(self.page.clone())
            .child(canvas(|_, _, _| (), move |_, (), _, _| meter.borrow_mut().end()).absolute().size_0())
    }
}
