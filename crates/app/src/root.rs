//! What fills the window: the page on top of the navigator's stack, and the import sheet over it.

mod answer;

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    rc::Rc,
};

use freshcoat_kit::Showing;
use freshcoat_model::{Arrived, Navigator, Route, Section, WallpaperModel, hold_tips};
use freshcoat_ui::{FADE, Follow, Motion, ground, page};
use freshcoat_wall::keep_one;
use freshcoat_welcome::{LoginSwitch, Welcome, WelcomeDid};
use gpui::{
    AnyView, App, AppContext, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement, ParentElement, Render, Styled,
    Subscription, Window, div, prelude::FluentBuilder,
};

pub(crate) use self::answer::Offers;
use crate::{
    bar::Bar,
    flight::{Flight, From},
    import::{ImportSheet, SheetDid},
    pages,
    settings::Outside,
    shell,
};

/// So many pages below the shown one stay as they were left. One further down is made anew when you come back to it.
const KEPT: usize = 5;
/// The introduction comes over a page that was there before.
const COMES: Motion = Motion::Ease(0.25);

struct Open {
    view: AnyView,
    route: Route,
    /// The picture it was opened from.
    from: Option<From>,
    /// Where the page wants the keys. None: it has no use for them.
    own: Option<FocusHandle>,
    /// Where they went when another page came over it.
    left: Option<FocusHandle>,
}

/// A page on screen. The one on top is the current one; what is under it goes once that covers it.
struct Layer {
    id: u64,
    view: AnyView,
    fade: Follow,
    flight: Option<Flight>,
}

/// A page that was closed, on its way back into the picture on the page under it.
struct Landing {
    onto: u64,
    view: AnyView,
    flight: Flight,
}

/// The introduction over the pages.
struct Intro {
    view: Entity<Welcome>,
    /// It covers everything and takes the keys. Afterwards it turns away, and the pages are drawn under it.
    leads: bool,
    fade: Follow,
    /// The page it comes over. Home, which it ends on, isn't seen before that.
    over: Option<u64>,
}

pub struct Root {
    model: Entity<WallpaperModel>,
    navigator: Entity<Navigator>,
    /// By the id the navigator gives a page.
    open: HashMap<u64, Open>,
    layers: Vec<Layer>,
    landing: Option<Landing>,
    sheet: Option<Entity<ImportSheet>>,
    welcome: Option<Intro>,
    /// Takes the keys when nothing else wants them: with no focus at all gpui would keep every action from this view.
    focus: FocusHandle,
    pub(crate) bar: Bar,
    /// What the menu bar at the top was made for.
    menu: Option<Offers>,
    /// Before the first frame nobody can say who has the keys.
    is_drawn: bool,
    _watch: [Subscription; 6],
}

impl Root {
    pub fn new(model: Entity<WallpaperModel>, navigator: Entity<Navigator>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let watch = [
            cx.observe_in(&navigator, window, |own, _, window, cx| own.follow(window, cx)),
            // What the menu bar offers depends on it.
            cx.observe_in(&model, window, |own, _, window, cx| {
                own.introduce(window, cx);
                own.follow_menu(window, cx);
                cx.notify();
            }),
            cx.subscribe_in(&model, window, |own, _, what: &Arrived, window, cx| own.arrived(what, window, cx)),
            cx.observe_window_bounds(window, |own, window, cx| {
                shell::remember_place(window, cx);
                own.follow_menu(window, cx);
            }),
            cx.on_focus_lost(window, |own, window, cx| own.give_keys(window, cx)),
            Bar::listen(cx),
        ];
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let mut own = Self {
            model,
            navigator,
            open: HashMap::new(),
            layers: Vec::new(),
            landing: None,
            sheet: None,
            welcome: None,
            focus,
            bar: Bar::default(),
            menu: None,
            is_drawn: false,
            _watch: watch,
        };
        own.follow_menu(window, cx);
        own.follow(window, cx);
        if let Some(first) = own.layers.last_mut() {
            first.fade.snap(1.0);
        }
        own.introduce(window, cx);
        // Nothing was there before it: it begins in the dark.
        if let Some(intro) = &mut own.welcome {
            intro.fade.snap(1.0);
        }
        own
    }

    /// Brings the page the navigator is on to the top and lets go of the ones that were closed.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pages = self.navigator.read(cx).pages();
        let stack: Vec<_> = pages.iter().map(|page| (page.id, page.route.clone())).collect();
        let out_of = pages.last().and_then(|page| page.out_of.clone());
        let Some((current, route)) = stack.last().cloned() else { return };
        // The Library goes to its sections by itself.
        if self.layers.last().is_some_and(|layer| layer.id == current) {
            let kept = kept(&stack);
            self.open.retain(|id, _| kept.contains(id));
            return cx.notify();
        }
        self.landing = self.land(current, &stack, window, cx);
        let kept = kept(&stack);
        self.open.retain(|id, _| kept.contains(id));
        // Under a sheet that was noted when it opened.
        if self.sheet.is_none() && self.introducing().is_none() {
            self.note_keys(window, cx);
        }
        window.focus(&self.focus, cx);
        let mut flight = None;
        let view = match self.open.get(&current) {
            Some(open) => open.view.clone(),
            None => {
                let view = pages::make(&route, &self.model, &self.navigator, window, cx);
                let own = window.focused(cx).filter(|focus| *focus != self.focus);
                let under = stack.iter().rev().nth(1).map(|(id, _)| *id);
                let from = out_of.zip(under).map(|(origin, page)| From::new(origin, page, &route, self.model.read(cx), window));
                // Its picture is only there when the page with it was.
                let was_under = self.layers.last().is_some_and(|layer| Some(layer.id) == under);
                flight = from.as_ref().filter(|_| was_under).map(|from| Flight::up(from.origin.clone()));
                self.open.insert(current, Open { view: view.clone(), route: route.clone(), from, own, left: None });
                view
            }
        };
        self.layers.retain(|layer| layer.id != current);
        let mut fade = Follow::new(if self.landing.is_some() { 1.0 } else { 0.0 }, FADE);
        fade.to(1.0);
        self.layers.push(Layer { id: current, view, fade, flight });
        // A page was asked for from outside.
        if route != Route::Home
            && let Some(intro) = self.introducing()
        {
            intro.update(cx, |intro, cx| intro.leave(cx));
        }
        self.give_keys(window, cx);
        cx.notify();
    }

    /// The page that was just closed goes back into its picture when that is on the page that is shown now, as it was left.
    fn land(&mut self, current: u64, stack: &[(u64, Route)], window: &Window, cx: &Context<Self>) -> Option<Landing> {
        let last = self.layers.last_mut()?;
        if stack.iter().any(|(id, _)| *id == last.id) || !self.open.contains_key(&current) {
            return None;
        }
        let open = self.open.get(&last.id)?;
        let model = self.model.read(cx);
        let from = open.from.as_ref().filter(|from| from.page == current && from.is_there(&open.route, model, window))?;
        let flight = Flight::down(from, last.flight.take(), &open.route, model);
        Some(Landing { onto: current, view: open.view.clone(), flight })
    }

    // The introduction -------------------------------------------------------------------------------------------------

    /// While it leads, nothing under it can be reached.
    fn introducing(&self) -> Option<&Entity<Welcome>> {
        self.welcome.as_ref().filter(|intro| intro.leads).map(|intro| &intro.view)
    }

    /// Begins once Freshcoat is new to you, or when you ask for it again. A copy on the disk image goes away with its window, so
    /// there it would explain what isn't true yet.
    fn introduce(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.welcome.is_some() || self.model.read(cx).knows_freshcoat() || freshcoat_desktop::is_visiting() {
            return;
        }
        if *self.navigator.read(cx).current() != Route::Home {
            // It ends on Home, and `follow` comes before the next model change.
            self.navigator.update(cx, |navigator, cx| navigator.open(Route::Home, cx));
        }
        let login = cx.default_global::<Outside>().login.clone();
        let login = LoginSwitch {
            status: Rc::new({
                let login = login.clone();
                move || login.status()
            }),
            set: Rc::new(move |on| login.set(on)),
        };
        let view = cx.new(|cx| Welcome::new(self.model.clone(), login, window, cx));
        cx.subscribe_in(&view, window, |own, view, did, window, cx| {
            let Some(intro) = own.welcome.as_mut().filter(|intro| intro.view == *view) else { return };
            match did {
                // Seen from here on, also by whoever quits instead of going on.
                WelcomeDid::Ending => own.model.update(cx, |model, cx| model.end_introduction(cx)),
                WelcomeDid::Leaving => {
                    intro.leads = false;
                    own.model.update(cx, |model, cx| model.end_introduction(cx));
                    // Home gets them once it is there: one Return too many would open what it can't show yet.
                    if *own.navigator.read(cx).current() != Route::Home {
                        own.give_keys(window, cx);
                    }
                }
                WelcomeDid::Gone => {
                    let has_keys = view.focus_handle(cx).contains_focused(window, cx);
                    own.welcome = None;
                    if has_keys {
                        own.give_keys(window, cx);
                    }
                    // It may have been asked for again while it turned away.
                    own.introduce(window, cx);
                }
            }
            cx.notify();
        })
        .detach();
        let mut fade = Follow::new(0.0, COMES);
        fade.to(1.0);
        let over = self.layers.last().map(|layer| layer.id);
        self.welcome = Some(Intro { view, leads: true, fade, over });
        self.give_keys(window, cx);
        cx.notify();
    }

    /// The window closes. That is what the last chapter asks for, so the introduction doesn't wait in it.
    pub fn closes(&self, cx: &mut Context<Self>) {
        if self.model.read(cx).knows_freshcoat()
            && let Some(intro) = self.introducing()
        {
            intro.update(cx, |intro, cx| intro.leave(cx));
        }
    }

    // The keys ---------------------------------------------------------------------------------------------------------

    /// The sheet waits for an answer, so nothing under it can be reached.
    pub fn asking(&self, cx: &App) -> Option<&Entity<ImportSheet>> {
        self.sheet.as_ref().filter(|sheet| sheet.read(cx).is_asking())
    }

    /// Remembers where the shown page has them. While the introduction turns away over Home it still has them itself.
    fn note_keys(&mut self, window: &Window, cx: &Context<Self>) {
        if self.welcome.as_ref().is_some_and(|intro| intro.view.focus_handle(cx).contains_focused(window, cx)) {
            return;
        }
        let left = window.focused(cx).filter(|focus| *focus != self.focus);
        if let Some(open) = self.layers.last().and_then(|layer| self.open.get_mut(&layer.id)) {
            open.left = left;
        }
    }

    /// To the sheet, or to the shown page as it had them, or to nobody in particular.
    fn give_keys(&self, window: &mut Window, cx: &mut Context<Self>) {
        let to = match (self.asking(cx), self.introducing()) {
            (Some(sheet), _) => sheet.focus_handle(cx),
            (None, Some(intro)) => intro.focus_handle(cx),
            (None, None) => {
                let open = self.layers.last().and_then(|layer| self.open.get(&layer.id));
                open.and_then(|open| open.left.clone().or(open.own.clone())).unwrap_or_else(|| self.focus.clone())
            }
        };
        window.focus(&to, cx);
    }

    #[cfg(test)]
    pub(crate) fn menu_offers(&self) -> Offers {
        self.menu.clone().unwrap_or_default()
    }

    #[cfg(test)]
    pub(crate) fn is_introducing(&self) -> bool {
        self.introducing().is_some()
    }

    /// Also while it turns away.
    #[cfg(test)]
    pub(crate) fn introduction(&self) -> Option<gpui::EntityId> {
        self.welcome.as_ref().map(|intro| intro.view.entity_id())
    }

    /// A page is on its way back into its picture.
    #[cfg(test)]
    pub(crate) fn is_landing(&self) -> bool {
        self.landing.is_some()
    }

    #[cfg(test)]
    pub(crate) fn assert_shows_the_top(&self, window: &Window, cx: &App) {
        let top = self.navigator.read(cx).pages().last().map(|page| page.id);
        assert_eq!(self.layers.iter().map(|layer| Some(layer.id)).collect::<Vec<_>>(), [top], "only the current page is drawn");
        assert!(self.landing.is_none(), "and none on its way back");
        let open = top.and_then(|top| self.open.get(&top)).expect("it is open");
        let wanted = open.own.as_ref().unwrap_or(&self.focus);
        assert!(wanted.contains_focused(window, cx), "it has the keys");
    }

    // Files from outside -----------------------------------------------------------------------------------------------

    /// Whatever they are: photos and videos come into the library, and Freshcoat's own files are asked about.
    pub fn bring_in(&mut self, files: Vec<PathBuf>, cx: &mut Context<Self>) {
        let taken = self.model.update(cx, |model, cx| model.take_in(files, None, cx));
        let model = self.model.clone();
        cx.spawn(async move |_, cx| {
            let Some(photo) = taken.await else { return };
            model.update(cx, |model, cx| {
                if let Some(Showing::Picture(one)) = keep_one(&photo, model, cx) {
                    cx.emit(Arrived::Pictures(vec![one]));
                }
            });
        })
        .detach();
    }

    /// Somewhere files came in that aren't only that page's business.
    fn arrived(&mut self, what: &Arrived, window: &mut Window, cx: &mut Context<Self>) {
        match what {
            Arrived::Files(files) => {
                let files = files.clone();
                self.on_sheet(window, cx, |sheet, cx| sheet.more(files, cx));
            }
            Arrived::Shapes(shapes) => {
                let shapes = shapes.clone();
                self.on_sheet(window, cx, |sheet, cx| sheet.ask(shapes, cx));
            }
            Arrived::Pictures(ids) => {
                freshcoat_library::announce(ids.clone(), cx);
                self.go(Route::Library(Section::Pictures), cx);
            }
        }
    }

    /// Asks about something. While a sheet is open it joins what is asked there.
    fn on_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>, ask: impl FnOnce(&mut ImportSheet, &mut Context<ImportSheet>)) {
        match &self.sheet {
            Some(sheet) => sheet.update(cx, ask),
            None => {
                let sheet = cx.new(|cx| ImportSheet::new(self.model.clone(), cx));
                cx.subscribe_in(&sheet, window, |own, sheet, did, window, cx| match did {
                    SheetDid::Closed => {
                        own.sheet = None;
                        // The page that was opened from it may have them already.
                        if window.focused(cx).is_none_or(|focus| focus == sheet.focus_handle(cx)) {
                            own.give_keys(window, cx);
                        }
                        cx.notify();
                    }
                    SheetDid::Open(route) => own.go(route.clone(), cx),
                    SheetDid::Asks => own.give_keys(window, cx),
                })
                .detach();
                if self.introducing().is_none() {
                    self.note_keys(window, cx);
                }
                sheet.update(cx, ask);
                self.sheet = Some(sheet);
            }
        }
        self.give_keys(window, cx);
        cx.notify();
    }

    fn go(&mut self, route: Route, cx: &mut Context<Self>) {
        self.navigator.update(cx, |navigator, cx| navigator.open(route, cx));
    }
}

/// The open pages whose views stay: the first, the last few, and the ones that hold more than their route says.
fn kept(stack: &[(u64, Route)]) -> HashSet<u64> {
    let last = stack.len().saturating_sub(KEPT + 1);
    let stays = |(i, (_, route)): &(usize, &(u64, Route))| {
        *i == 0 || *i >= last || matches!(route, Route::Studio | Route::Photo | Route::Styles(_))
    };
    stack.iter().enumerate().filter(stays).map(|(_, (id, _))| *id).collect()
}

impl Render for Root {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        hold_tips(self.sheet.is_some() || self.welcome.is_some(), cx);
        // Also for what only the page knows: a field that has the keys now.
        self.follow_menu(window, cx);
        self.is_drawn = true;
        let comes = self.welcome.as_mut().map_or(1.0, |intro| intro.fade.now(window));
        let over = self.welcome.as_ref().filter(|intro| intro.leads && comes < 1.0).and_then(|intro| intro.over);
        let last = self.layers.len().saturating_sub(1);
        let has_picture = self.navigator.read(cx).pages().last().is_none_or(|page| page.has_picture);
        let step = |layer: &mut Layer| match &mut layer.flight {
            _ if over.is_some() => layer.fade.at(),
            Some(flight) => flight.step(has_picture, window),
            None => layer.fade.now(window),
        };
        let shown: Vec<f32> = self.layers.iter_mut().map(step).collect();
        if over.is_none() && shown.last().is_some_and(|top| *top >= 1.0) {
            self.layers.drain(..last);
            self.layers[0].flight = None;
        }
        let onto = self.layers.last().map(|layer| layer.id);
        let landing = self.landing.as_mut().filter(|landing| Some(landing.onto) == onto).map(|landing| landing.flight.step(true, window));
        if landing.is_none() || self.landing.as_ref().is_some_and(|landing| landing.flight.has_landed()) {
            self.landing = None;
        }
        let first = self.layers.len() - 1;
        let shown = shown[shown.len() - self.layers.len()..].to_vec();
        let seen = over.and_then(|over| self.layers.iter().position(|layer| layer.id == over)).map_or(first + 1, |at| at + 1);
        let layers = self.layers.iter().zip(shown).enumerate().take(seen).map(|(i, (layer, fade))| {
            let page = div().absolute().inset_0().opacity(if i == 0 { 1.0 } else { fade }).child(layer.view.clone());
            let picture = layer.flight.as_ref().filter(|_| i > 0).map(|flight| flight.picture(&self.model, window));
            div().absolute().inset_0().when(i == first, |el| el.occlude()).children(picture).child(page)
        });
        let is_covered = self.welcome.as_ref().is_some_and(|intro| intro.leads && over.is_none());
        let layers: Vec<_> = if is_covered { Vec::new() } else { layers.collect() };
        let landing = self.landing.as_ref().zip(landing).map(|(landing, shown)| {
            // The second click of a double click on Back would open what is under it.
            let all = div().absolute().inset_0().occlude().child(landing.flight.picture(&self.model, window));
            all.child(div().absolute().inset_0().opacity(shown).child(landing.view.clone()))
        });
        let intro = self.welcome.as_ref().map(|intro| {
            let el = div().absolute().inset_0().opacity(comes.min(1.0));
            // Nobody sees yet what a second click would hit. Scrolling is safe.
            let el = if intro.leads { el.occlude() } else { el.block_mouse_except_scroll() };
            el.child(intro.view.clone())
        });
        let el = page().bg(ground()).key_context("Freshcoat").track_focus(&self.focus).on_key_down(cx.listener(Self::on_key));
        let el = self.answer(el, cx);
        el.child(Bar::watch(cx)).children(layers).children(landing).children(intro).children(self.sheet.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn far_pages_let_go_of_their_views() {
        let routes = [Route::Home, Route::Settings, Route::Studio, Route::Shuffle, Route::LIBRARY];
        let many = routes.into_iter().chain((0..6).map(|i| Route::Collection(i.to_string())));
        let stack: Vec<_> = many.enumerate().map(|(i, route)| (i as u64, route)).collect();
        let mut kept: Vec<u64> = kept(&stack).into_iter().collect();
        kept.sort_unstable();
        assert_eq!(kept, [0, 2, 5, 6, 7, 8, 9, 10]);
        assert_eq!(super::kept(&stack[..4]).len(), 4);
    }
}
