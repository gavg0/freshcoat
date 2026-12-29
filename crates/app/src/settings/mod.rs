//! What Freshcoat can be told, what it keeps on disk, and what it is.

mod about;
mod agents;
mod deleted;
pub mod library;
mod licences;
pub mod lock_screen;
pub mod login;
mod news;
pub mod parts;
mod pick;
mod start_over;
pub mod sun_place;
mod this_mac;
mod versions;

use std::{cell::Cell, path::PathBuf, rc::Rc};

use freshcoat_desktop::{Later, now, offload};
use freshcoat_kit::{Recipe, WallpaperFolder};
use freshcoat_model::{Navigator, WallpaperModel, page_frame};
use freshcoat_ui::{
    FADE, Follow, page, poster,
    sound::{self, Silence},
    space,
};
use gpui::{
    AnyView, App, AppContext, Context, Div, Entity, FocusHandle, Global, InteractiveElement, IntoElement, ParentElement, Pixels, Render,
    ScrollHandle, StatefulInteractiveElement, Styled, Window, canvas, div, point, prelude::FluentBuilder, px,
};

use crate::{
    shell::Shell,
    updates::{Called, GitHub, Updater},
};
use deleted::Deleted;
use licences::{Close, Licences};
use parts::veil;

/// What the page asks this Mac. The lab puts its own here.
pub struct Outside {
    pub login: Rc<dyn login::Login>,
    pub find: sun_place::Find,
    pub rest: lock_screen::AskRest,
    pub open: lock_screen::Open,
    pub updates: Rc<dyn Updater>,
    /// Has everything thrown away once Freshcoat has ended.
    pub start_over: StartsOver,
    /// Where the sounds of buttons and sliders lie. Without it there are none, and only the app itself has it.
    pub sounds: Option<PathBuf>,
    pub silence: Rc<dyn Fn() -> Later<Option<Silence>>>,
    /// This program, as an agent starts it.
    pub program: PathBuf,
    /// It runs from the disk image and won't be there later.
    pub is_visiting: bool,
}

/// Whether somebody stands by to do it.
pub type StartsOver = Rc<dyn Fn() -> std::io::Result<()>>;

impl Default for Outside {
    fn default() -> Self {
        Self {
            login: Rc::new(login::MacLogin),
            find: sun_place::ask_apple(),
            rest: Rc::new(freshcoat_desktop::mac_rests),
            open: Rc::new(lock_screen::open),
            updates: Rc::new(GitHub),
            start_over: Rc::new(freshcoat_update::start_over),
            sounds: None,
            silence: Rc::new(|| now(None)),
            program: std::env::current_exe().unwrap_or_default(),
            is_visiting: freshcoat_desktop::is_visiting(),
        }
    }
}

impl Outside {
    pub fn with_sounds(&mut self) {
        self.sounds = Some(WallpaperFolder::caches().join("sounds"));
        // The first answer takes macOS longer than a frame may.
        self.silence = Rc::new(|| {
            let asked = offload(sound::silence);
            Box::pin(async move { asked.await.flatten() })
        });
    }
}

impl Global for Outside {}

const TITLE: f32 = 92.0;

/// How wide each of the two columns is.
fn column(window: &Window) -> f32 {
    (f32::from(window.viewport_size().width) - 2.0 * space::PAGE - space::L) / 2.0
}

fn title(text: &'static str) -> Div {
    div().flex_none().h(px(98.0)).child(poster(text, 74.0, 118.0))
}

#[derive(Clone)]
enum Over {
    Licences(Entity<Licences>),
    Deleted(Entity<Deleted>),
}

impl Over {
    fn title(&self) -> &'static str {
        match self {
            Self::Licences(_) => "Licences",
            Self::Deleted(_) => "Recently deleted",
        }
    }

    fn view(&self) -> AnyView {
        match self {
            Self::Licences(page) => page.clone().into(),
            Self::Deleted(page) => page.clone().into(),
        }
    }
}

pub struct SettingsPage {
    model: Entity<WallpaperModel>,
    navigator: Entity<Navigator>,
    lock_screen: Entity<lock_screen::LockScreenPanel>,
    this_mac: Entity<this_mac::ThisMac>,
    sun: Entity<sun_place::SunPlace>,
    library: Entity<library::Library>,
    about: Entity<about::About>,
    agents: Entity<agents::AgentPanel>,
    deleted: Entity<deleted::Few>,
    start_over: Entity<start_over::StartOver>,
    /// A page over this one. Stays while it fades away.
    over: Option<Over>,
    is_over: bool,
    turn: Follow,
    scroll: ScrollHandle,
    /// It goes to where an agent is let in, once it is known where that is.
    to_agents: bool,
    agents_at: Rc<Cell<Option<Pixels>>>,
    /// What Freshcoat set last. It stays on the desktop when it is left alone.
    last: Option<Recipe>,
}

impl SettingsPage {
    pub fn new(model: Entity<WallpaperModel>, navigator: Entity<Navigator>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        let outside = cx.default_global::<Outside>();
        let (login, find, asks_mac) = (outside.login.clone(), outside.find.clone(), (outside.rest.clone(), outside.open.clone()));
        let place = (outside.program.clone(), outside.is_visiting);
        let asks: library::Asked = Rc::new(|ask, cx: &mut App| cx.global::<Shell>().asks.tell(ask));
        let updates = cx.global::<Shell>().updates.clone();
        // Somebody asked from the menu: that is answered at the top.
        cx.subscribe(&updates, |own: &mut Self, _, _: &Called, cx| {
            own.scroll.set_offset(point(px(0.0), px(0.0)));
            cx.notify();
        })
        .detach();
        let about = cx.new(|cx| about::About::new(model.clone(), navigator.clone(), updates, cx));
        cx.subscribe_in(&about, window, |own, _, _: &about::OpenLicences, window, cx| {
            let page = cx.new(Licences::new);
            let focus = page.read(cx).focus.clone();
            own.show(Over::Licences(page), &focus, window, cx);
        })
        .detach();
        let deleted = cx.new(|cx| deleted::Few::new(model.clone(), cx));
        cx.subscribe_in(&deleted, window, |own, _, _: &deleted::OpenDeleted, window, cx| {
            let page = cx.new(|cx| Deleted::new(own.model.clone(), cx));
            let focus = page.read(cx).focus.clone();
            own.show(Over::Deleted(page), &focus, window, cx);
        })
        .detach();
        let guests = cx.global::<Shell>().agents.clone();
        Self {
            about,
            agents: cx.new(|cx| agents::AgentPanel::new(model.clone(), navigator.clone(), guests, place, cx)),
            lock_screen: cx.new(|cx| lock_screen::LockScreenPanel::new(model.clone(), navigator.clone(), asks_mac, window, cx)),
            this_mac: cx.new(|cx| this_mac::ThisMac::new(model.clone(), navigator.clone(), login, window, cx)),
            sun: cx.new(|cx| sun_place::SunPlace::new(model.clone(), find, window, cx)),
            library: cx.new(|cx| library::Library::new(model.clone(), navigator.clone(), asks, cx)),
            deleted,
            start_over: cx.new(|cx| start_over::StartOver::new(model.clone(), cx)),
            over: None,
            is_over: false,
            turn: Follow::new(0.0, FADE),
            scroll: ScrollHandle::new(),
            to_agents: navigator.update(cx, |navigator, _| navigator.take_to_agents()),
            agents_at: Rc::default(),
            last: None,
            model,
            navigator,
        }
    }

    fn show(&mut self, over: Over, focus: &FocusHandle, window: &mut Window, cx: &mut Context<Self>) {
        let close = |own: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            window.blur(cx);
            own.is_over = false;
            own.turn.to(0.0);
            own.lock_screen.update(cx, |panel, cx| panel.show(true, cx));
            cx.notify();
        };
        match &over {
            Over::Licences(page) => cx.subscribe_in(page, window, move |own, _, _: &Close, window, cx| close(own, window, cx)).detach(),
            Over::Deleted(page) => cx.subscribe_in(page, window, move |own, _, _: &Close, window, cx| close(own, window, cx)).detach(),
        }
        window.focus(focus, cx);
        self.over = Some(over);
        self.is_over = true;
        self.turn.to(1.0);
        self.lock_screen.update(cx, |panel, cx| panel.show(false, cx));
        cx.notify();
    }

    fn go_to_agents(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.to_agents {
            return;
        }
        if let Some(top) = self.agents_at.take() {
            self.to_agents = false;
            let most = self.scroll.max_offset().y;
            self.scroll.set_offset(point(px(0.0), -(top - self.scroll.offset().y - px(TITLE + space::L)).clamp(px(0.0), most)));
        }
        cx.on_next_frame(window, |_, _, cx| cx.notify());
    }

    /// All of it scrolls, under the bar and out of the window, so nothing is cut off in the middle of it.
    fn settings(&self, scrolled: f32) -> impl IntoElement + use<> {
        // Gone by the time it would run under the back button.
        let title = title("Settings").opacity(1.0 - ((scrolled - 6.0) / 32.0).clamp(0.0, 1.0));
        let at = self.agents_at.clone();
        let agents = div()
            .relative()
            .child(self.agents.clone())
            .child(canvas(move |bounds, _, _| at.set(Some(bounds.top())), |_, _, _, _| ()).absolute().inset_0());
        let column = || div().flex_1().min_w_0().flex().flex_col().gap(px(space::L));
        div().id("settings").size_full().overflow_y_scroll().track_scroll(&self.scroll).p(px(space::PAGE)).pt(px(TITLE)).child(title).child(
            div()
                .flex()
                .items_start()
                .gap(px(space::L))
                .child(column().child(self.lock_screen.clone()).child(self.this_mac.clone()).child(self.sun.clone()))
                .child(
                    column()
                        .child(self.about.clone())
                        .child(agents)
                        .child(self.library.clone())
                        .child(self.deleted.clone())
                        .child(self.start_over.clone()),
                ),
        )
    }
}

impl Render for SettingsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.go_to_agents(window, cx);
        let model = self.model.read(cx);
        let on = model.on_now();
        let shown = on.now.and_then(|now| model.recipe(&now.slot));
        if on.is_set {
            self.last.clone_from(&shown);
        }
        let wash = self.last.clone().or(shown);
        // The offset is what the wheel asked for; only the next layout holds it to what there is.
        let scrolled = (-f32::from(self.scroll.offset().y)).clamp(0.0, f32::from(self.scroll.max_offset().y).max(0.0));
        let turn = self.turn.now(window);
        if turn <= 0.0 && !self.is_over {
            self.over = None;
        }
        let body = div()
            .size_full()
            .when(turn < 1.0, |el| {
                el.child(div().absolute().inset_0().opacity(1.0 - turn).child(self.settings(scrolled)).child(veil(
                    scrolled,
                    &self.model,
                    wash.as_ref(),
                    window.viewport_size(),
                )))
            })
            .children(self.over.clone().map(|over| {
                let page = div().absolute().inset_0().occlude().opacity(turn).p(px(space::PAGE)).pt(px(TITLE)).flex().flex_col();
                page.child(title(over.title())).child(div().flex_1().min_h_0().child(over.view()))
            }));
        page().child(page_frame(&self.model, &self.navigator, cx).wash(wash).child(body))
    }
}
