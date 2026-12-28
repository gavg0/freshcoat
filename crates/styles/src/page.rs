//! What somebody has done so far, how the page begins, and where things are on it.

use std::{collections::HashSet, sync::Arc, time::Instant};

use freshcoat_kit::{
    Dice, Style,
    styles::{Hue, Wish},
};
use freshcoat_model::{Like, Navigator, Route, WallpaperModel};
use freshcoat_ui::{FADE, Follow, HOVER, Many, Paint};
use gpui::{Bounds, Context, Entity, FocusHandle, Pixels, Point, Task, Window, point, px};

use crate::{
    band::Entrance,
    desk::Desk,
    fly::Flight,
    keeping::Keeping,
    look::Look,
    opening::Opening,
    roll::{At, Roll},
    sizes::Sizes,
    strips::{Strips, even},
    takes::Pull,
    tray::{Naming, Tray},
    yours::Own,
};

/// What the pointer is on. gpui says it, so nothing lies over it.
#[derive(Default)]
pub(crate) struct Over {
    pub strips: bool,
    pub wall: bool,
    pub row: bool,
    pub own: Option<usize>,
    pub hue: Option<Hue>,
}

pub struct StylesPage {
    pub(crate) model: Entity<WallpaperModel>,
    pub(crate) navigator: Entity<Navigator>,
    pub(crate) focus: FocusHandle,
    /// By the navigator.
    page: u64,
    pub(crate) begins: Like,
    pub(crate) sizes: Sizes,
    pub(crate) strips: Strips,
    pub(crate) entrance: Entrance,
    pub(crate) opening: Opening,
    /// "Change what it is made of" on the band.
    pub(crate) parts_seen: Follow,
    pub(crate) roll: Roll,
    pub(crate) keeping: Keeping,
    /// What the next pictures are made in.
    pub(crate) style: Option<Arc<Style>>,
    pub(crate) wish: Wish,
    /// 0 while a style is picked, 1 on the wall.
    pub(crate) stage: Follow,
    /// How far the own mix pushes the wall down.
    pub(crate) lower: Follow,
    pub(crate) desk: Desk,
    pub(crate) yours: Vec<Own>,
    pub(crate) look: Option<Look>,
    pub(crate) flights: Vec<Flight>,
    pub(crate) naming: Option<Naming>,
    pub(crate) over: Over,
    pub(crate) tile_hover: Many<u64>,
    pub(crate) tray: Tray,
    pub(crate) pull: Option<Pull>,
    /// The slider moves: pictures change at once, without fading.
    pub(crate) is_live: bool,
    /// What the slider fills with.
    pub(crate) paint: Paint,
    /// Only the window changed: everything is at its place at once.
    pub(crate) is_resized: bool,
    pub(crate) lived: Option<Instant>,
    pub(crate) next_round: Option<Task<()>>,
    pub(crate) warm: Option<(u64, Task<()>)>,
    pub(crate) catch_up: Option<Task<()>>,
}

impl StylesPage {
    pub fn new(model: Entity<WallpaperModel>, navigator: Entity<Navigator>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let own = Self::build(model, navigator, Sizes::of(window), cx);
        window.focus(&own.focus, cx);
        cx.observe_window_activation(window, |own, window, cx| {
            if !window.is_window_active() {
                own.end_pull(cx);
            }
        })
        .detach();
        own
    }

    /// Without a window, for tests.
    #[doc(hidden)]
    pub fn for_window(model: Entity<WallpaperModel>, navigator: Entity<Navigator>, size: (f32, f32), cx: &mut Context<Self>) -> Self {
        Self::build(model, navigator, Sizes::new(size.0, size.1), cx)
    }

    fn build(model: Entity<WallpaperModel>, navigator: Entity<Navigator>, sizes: Sizes, cx: &mut Context<Self>) -> Self {
        let (page, begins) = match navigator.read(cx).pages().last() {
            Some(page) => (page.id, if let Route::Styles(like) = &page.route { like.clone() } else { Like::Nothing }),
            None => (0, Like::Nothing),
        };
        cx.observe(&model, |own, model, cx| {
            own.keeping.renew(model.read(cx));
            own.renew_names(cx);
            own.yours = Own::all(model.read(cx));
            cx.notify();
        })
        .detach();
        cx.observe(&navigator, |own, navigator, cx| {
            // Another page on top never tells this one that the mouse was let go.
            own.end_pull(cx);
            // The way back led out of the wall.
            if own.begins == Like::Nothing && !own.strips.is_open() && !navigator.read(cx).is_inside(own.page) {
                own.begin_again(cx);
            }
            cx.notify();
        })
        .detach();
        // The page can go while the mouse is still down.
        cx.on_release(|own, cx| {
            if own.pull.take().is_some() {
                own.model.update(cx, |model, cx| model.end_pull(cx));
            }
        })
        .detach();
        let mut own = Self {
            focus: cx.focus_handle(),
            page,
            begins: Like::Nothing,
            sizes,
            strips: Strips::new(sizes.width),
            entrance: Entrance::default(),
            opening: Opening::default(),
            parts_seen: Follow::new(0.0, FADE),
            roll: Roll::new(Dice::fresh()),
            keeping: Keeping::default(),
            style: None,
            wish: Wish::default(),
            stage: Follow::new(0.0, even(0.62)),
            lower: Follow::new(0.0, even(0.45)),
            desk: Desk::default(),
            yours: Own::all(model.read(cx)),
            look: None,
            flights: Vec::new(),
            naming: None,
            over: Over::default(),
            tile_hover: Many::new(HOVER),
            tray: Tray::default(),
            pull: None,
            is_live: false,
            paint: Paint::quiet(),
            is_resized: false,
            lived: None,
            next_round: None,
            warm: None,
            catch_up: None,
            model,
            navigator,
        };
        own.begin_with(&begins, cx);
        own.begins = begins;
        own
    }

    /// "More in this style" and "More like this" begin on the wall: the strip of what they are about comes first.
    fn begin_with(&mut self, like: &Like, cx: &mut Context<Self>) {
        let Some(own) = Own::of(like, self.model.read(cx)) else { return };
        let Some(style) = own.style(self.model.read(cx)) else { return };
        if let Like::Collection(id) = like {
            self.keeping = Keeping::of(id, self.model.read(cx));
        }
        let key = self.strips.insert(0, style, own.faces[0].clone(), self.sizes.width);
        self.strips.picked = vec![key];
        self.stage.snap(1.0);
        self.opening.gone();
        self.is_resized = true;
        self.pick_done(cx);
    }

    /// Back to the paint card. What was made is in the library.
    fn begin_again(&mut self, cx: &mut Context<Self>) {
        self.end_pull(cx);
        let model = self.model.read(cx);
        let name = self.keeping.collection.as_ref().and_then(|id| model.collection(id)).map(|own| own.name.clone());
        if let Some(name) = name.filter(|_| !self.keeping.is_empty()) {
            self.model.update(cx, |model, cx| model.show(format!("{name} is in your library"), cx));
        }
        self.strips.begin_again();
        self.roll.clear();
        (self.keeping, self.tray) = (Keeping::default(), Tray::default());
        (self.style, self.wish) = (None, Wish::default());
        self.desk.is_open = false;
        (self.look, self.naming) = (None, None);
        self.flights.clear();
        (self.next_round, self.catch_up, self.warm) = (None, None, None);
        self.stage.to(0.0);
        cx.notify();
    }

    pub(crate) fn is_open(&self) -> bool {
        self.strips.is_open()
    }

    /// A collection can be called something else while its strip is here.
    fn renew_names(&mut self, cx: &Context<Self>) {
        let model = self.model.read(cx);
        for strip in &mut self.strips.all {
            let own = strip.style.id.strip_prefix("collection/").and_then(|id| model.collection(id));
            if let Some(own) = own.filter(|own| own.name != strip.style.name) {
                Arc::make_mut(&mut strip.style).name.clone_from(&own.name);
            }
        }
    }

    pub(crate) fn taken_names(&self, cx: &Context<Self>) -> HashSet<String> {
        self.model.read(cx).names_given().map(str::to_owned).collect()
    }

    // Where things are ------------------------------------------------------------------------------------------------

    /// Where the wall begins in the window, before it is scrolled.
    pub(crate) fn wall_top(&self) -> f32 {
        self.sheet_top() + self.lower.at() + self.sizes.tools
    }

    pub(crate) fn sheet_top(&self) -> f32 {
        self.sizes.band + (self.sizes.height - self.sizes.band + 8.0) * (1.0 - self.stage.at())
    }

    pub(crate) fn on_screen(&self, at: At) -> Bounds<Pixels> {
        let place = self.roll.place(at, &self.sizes);
        Bounds::new(place.origin + point(px(0.0), px(self.wall_top() - self.roll.scroll.y() as f32)), place.size)
    }

    pub(crate) fn tile_at(&self, at: Point<Pixels>) -> Option<At> {
        self.roll.hit(at - point(px(0.0), px(self.wall_top() - self.roll.scroll.y() as f32)), &self.sizes)
    }
}
