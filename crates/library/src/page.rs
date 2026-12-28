//! The page: what is picked, what every control on it does, and where it is scrolled to.

use std::{
    rc::Rc,
    time::{Duration, Instant},
};

use freshcoat_kit::{Mode, PictureKind, Showing};
use freshcoat_model::{Arrived, FilmTile, Navigator, Route, Section, Setting, WallpaperModel};
use freshcoat_ui::{Follow, Motion, SNAPPY};
use freshcoat_wall::{Crowd, Did, Face, Filter, Wall, parts::Scroll};
use gpui::{AppContext, Context, Entity, FocusHandle, Window};

use crate::{
    arrived::Lit,
    files::Held,
    heads::Heads,
    sections::{Mark, Plan},
    shown::{Shown, is_each},
    top::Top,
};

/// Your library, with what is on or what you picked on top.
pub struct LibraryPage {
    pub(crate) model: Entity<WallpaperModel>,
    pub(crate) navigator: Entity<Navigator>,
    pub(crate) focus: FocusHandle,
    pub(crate) wall: Entity<Wall>,
    /// The display you look at while each has its own.
    chosen: Option<String>,
    pub(crate) shown: Shown,
    pub(crate) top: Top,
    pub(crate) heads: Heads,
    pub(crate) held: Held,
    /// Counts up when the library changes, so what hangs is only counted out again then.
    pub(crate) epoch: usize,
    pub(crate) plan: Option<(usize, Filter, u64, Rc<Plan>)>,
    pub(crate) marks: Crowd<Mark, ()>,
    pub(crate) scroll: Scroll,
    /// Where the top ends and the sections begin.
    pub(crate) foot: Follow,
    pub(crate) room: (f64, f64),
    /// Where to go once it is known where that is, and whether to glide there.
    pub(crate) goes: Option<(Section, bool)>,
    asked: u64,
    /// By the navigator.
    page: Option<u64>,
    last: Option<(Showing, Instant)>,
    /// The picked picture that became a collection: with Undo it is the picture again.
    turned: Option<(Showing, Showing)>,
    /// The row with the displays is pointed out.
    pub(crate) points: Follow,
    /// What came in a moment ago.
    pub(crate) lit: Option<Lit>,
}

/// Two clicks within this time open what is under them.
const TWICE: Duration = Duration::from_millis(450);

impl LibraryPage {
    pub fn new(model: Entity<WallpaperModel>, navigator: Entity<Navigator>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let own = Self::build(model, navigator, cx);
        window.focus(&own.focus, cx);
        own
    }

    /// Without a window, for tests.
    #[doc(hidden)]
    pub fn build(model: Entity<WallpaperModel>, navigator: Entity<Navigator>, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        let wall = cx.new(|cx| Wall::new(Face::Library, &model, &navigator, &focus, cx));
        cx.observe(&model, |own, _, cx| {
            own.epoch += 1;
            own.renew(cx);
        })
        .detach();
        cx.subscribe(&model, |own, _, what: &Arrived, cx| {
            if let Arrived::Pictures(ids) = what {
                own.show_new(ids.clone(), true, cx);
            }
        })
        .detach();
        cx.observe(&wall, |_, _, cx| cx.notify()).detach();
        cx.subscribe(&wall, |own, _, did, cx| own.hear(did, cx)).detach();
        cx.observe(&navigator, |own, navigator, cx| {
            let navigator = navigator.read(cx);
            let is_on_top = navigator.pages().last().map(|page| page.id) == own.page;
            if std::mem::replace(&mut own.asked, navigator.asked()) != navigator.asked()
                && let Route::Library(section) = *navigator.current()
            {
                own.go(section, true, cx);
                // Another Library may lie over this one, and it is for that one.
                if is_on_top {
                    own.hear_announced(cx);
                }
            }
        })
        .detach();
        let (asked, route) = (navigator.read(cx).asked(), navigator.read(cx).current().clone());
        let page = navigator.read(cx).pages().last().map(|page| page.id);
        let goes = match route {
            Route::Library(section) if section != Section::Top => Some((section, false)),
            _ => None,
        };
        let shown = Shown::of(model.read(cx), None, None);
        let mut own = Self {
            top: Top::new(&shown),
            model,
            navigator,
            focus,
            wall,
            chosen: None,
            shown,
            heads: Heads::default(),
            held: Held::default(),
            epoch: 0,
            plan: None,
            marks: Crowd::default(),
            scroll: Scroll::default(),
            foot: Follow::new(0.0, SNAPPY),
            room: (0.0, 0.0),
            goes,
            asked,
            page,
            last: None,
            turned: None,
            points: Follow::new(0.0, Motion::Ease(1.6)),
            lit: None,
        };
        if let Some((section, glides)) = own.goes {
            own.go(section, glides, cx);
        }
        own.hear_announced(cx);
        own
    }

    pub fn shown(&self) -> &Shown {
        &self.shown
    }

    pub fn wall(&self) -> &Entity<Wall> {
        &self.wall
    }

    pub(crate) fn change<T>(&self, cx: &mut Context<Self>, f: impl FnOnce(&mut WallpaperModel, &mut Context<WallpaperModel>) -> T) -> T {
        self.model.update(cx, f)
    }

    pub(crate) fn open(&self, route: Route, cx: &mut Context<Self>) {
        self.navigator.update(cx, |navigator, cx| navigator.open(route, cx));
    }

    // What is on top --------------------------------------------------------------------------------------------------

    /// Reads it anew. What was picked and is gone, or on by now, isn't picked any more.
    pub(crate) fn renew(&mut self, cx: &mut Context<Self>) {
        let mut picked = self.wall.read(cx).picked.clone();
        let model = self.model.read(cx);
        if let Some((from, to)) = &self.turned
            && picked.as_ref() == Some(to)
            && model.title_of(to).is_none()
        {
            picked = Some(from.clone());
            self.turned = None;
        }
        self.shown = Shown::of(model, picked.as_ref(), self.chosen.as_deref());
        let picked = picked.filter(|_| self.shown.is_picked());
        if self.wall.read(cx).picked != picked {
            self.wall.update(cx, |wall, cx| {
                wall.picked = picked;
                cx.notify();
            });
        }
        cx.notify();
    }

    /// Shows it on top. The desktop stays as it is.
    pub fn pick(&mut self, showing: Option<Showing>, cx: &mut Context<Self>) {
        self.turned = None;
        self.wall.update(cx, |wall, _| wall.picked = showing);
        self.renew(cx);
    }

    /// The display to look at, while each has its own.
    pub fn choose_display(&mut self, display: Option<&str>, cx: &mut Context<Self>) {
        self.chosen = display.map(str::to_owned);
        self.renew(cx);
    }

    fn hear(&mut self, did: &Did, cx: &mut Context<Self>) {
        match did {
            Did::Pick(showing) => {
                let is_again = self.last.take().is_some_and(|(last, at)| last == *showing && at.elapsed() < TWICE);
                if is_again {
                    return self.wall.update(cx, |wall, cx| match showing {
                        Showing::Picture(id) => wall.open_look(id, false, cx),
                        Showing::Collection(id) => wall.open_collection(id, cx),
                    });
                }
                self.last = Some((showing.clone(), Instant::now()));
                self.pick(Some(showing.clone()), cx);
                self.change(cx, |model, cx| model.know_tip("library/pick", cx));
            }
            Did::PutOn(showing) => self.has_put_on(showing, cx),
            Did::Made(_) => cx.notify(),
        }
    }

    /// The top shows what is on, on the display that has it now.
    fn has_put_on(&mut self, showing: &Showing, cx: &mut Context<Self>) {
        let model = self.model.read(cx);
        let has = |display: &str| model.running(Some(display)).is_some_and(|running| running.showing == *showing);
        if is_each(model) && self.shown.display.as_deref().is_none_or(|display| !has(display)) {
            self.chosen = model.displays().iter().find(|display| has(&display.id)).map(|display| display.id.clone());
        }
        self.pick(None, cx);
    }

    // The buttons -----------------------------------------------------------------------------------------------------

    /// Puts on what is picked: on the chosen display while each has its own, or on all of them.
    pub fn put_on(&mut self, cx: &mut Context<Self>) {
        if self.shown.is_picked()
            && self.shown.slot.is_some()
            && !self.shown.is_missing
            && let Some(showing) = self.shown.showing.clone()
        {
            let display = self.shown.display.clone();
            self.wall.update(cx, |wall, cx| wall.put_on(&showing, display.as_deref(), cx));
        }
    }

    /// The first collection, while nothing is on.
    pub fn put_on_first(&mut self, cx: &mut Context<Self>) {
        if let Some((id, _)) = self.shown.first.clone() {
            let display = self.shown.display.clone();
            self.wall.update(cx, |wall, cx| wall.put_on(&Showing::Collection(id), display.as_deref(), cx));
        }
    }

    pub fn skip(&mut self, cx: &mut Context<Self>) {
        let display = self.shown.display.clone();
        self.change(cx, |model, cx| model.skip(display.as_deref(), cx));
    }

    /// To what was on before.
    pub fn go_back(&mut self, cx: &mut Context<Self>) {
        if let Some((to, _)) = self.shown.back.clone() {
            self.change(cx, |model, cx| _ = model.go_back(&to, cx));
        }
    }

    /// One of the next ones is put on now, with a way back. For what is only picked it is shown large.
    pub fn go_to(&mut self, tile: &FilmTile, cx: &mut Context<Self>) {
        let (display, collection) = (self.shown.display.clone(), self.shown.collection().cloned());
        self.change(cx, |model, cx| match (&tile.run, collection) {
            (Some(run), _) => model.run(run.clone(), display.as_deref(), cx),
            (None, Some(collection)) => {
                model.adjust(&collection, Setting::Mode, |one| one.single = Some(tile.slot.picture.clone()), cx);
            }
            (None, None) => {}
        });
    }

    // The settings ----------------------------------------------------------------------------------------------------

    /// A lone picture becomes a collection of its own, and the top shows that one from then on.
    pub fn set_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        let Some(showing) = self.shown.showing.clone() else { return };
        let was_picked = self.shown.is_picked();
        let next = self.change(cx, |model, cx| model.adjust_mode(&showing, mode, cx));
        if was_picked && next != showing {
            self.wall.update(cx, |wall, _| wall.picked = Some(next.clone()));
            self.turned = Some((showing, next));
            self.renew(cx);
        }
    }

    fn adjust(&mut self, setting: Setting, change: impl FnOnce(&mut freshcoat_kit::WallpaperCollection), cx: &mut Context<Self>) {
        if let Some(id) = self.shown.collection().cloned() {
            self.change(cx, |model, cx| model.adjust(&id, setting, change, cx));
        }
    }

    /// One step longer or shorter.
    pub fn step_interval(&mut self, by: i64, cx: &mut Context<Self>) {
        self.adjust(Setting::Interval, |one| one.interval = one.interval.stepped(by), cx);
    }

    pub fn set_random(&mut self, random: bool, cx: &mut Context<Self>) {
        self.adjust(Setting::Random, |one| one.interval.random = random, cx);
    }

    pub fn set_dark_only(&mut self, dark_only: bool, cx: &mut Context<Self>) {
        self.adjust(Setting::DarkOnly, |one| one.dark_only = dark_only, cx);
    }

    pub fn set_each(&mut self, each: bool, cx: &mut Context<Self>) {
        self.change(cx, |model, cx| {
            model.adjust_separate(each, cx);
            model.know_tip("library/each", cx);
        });
    }

    // Where the page is -----------------------------------------------------------------------------------------------

    pub fn go(&mut self, section: Section, glides: bool, cx: &mut Context<Self>) {
        if section == Section::Photos {
            let photos = Filter { kind: Some(PictureKind::Photo), ..Filter::default() };
            self.wall.update(cx, |wall, cx| wall.set_filter(photos, cx));
        }
        self.goes = Some((section, glides));
        cx.notify();
    }
}
