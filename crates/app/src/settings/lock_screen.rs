//! The lock screen in small, with the switch that lets it move.

mod face;
mod films;
mod mac;
mod said;

use std::{path::PathBuf, rc::Rc, time::Duration};

use freshcoat_kit::{DisplayInfo, Recipe};
use freshcoat_model::{
    HomeText, LiveShape, LiveView, LockScreenRefusal, LockScreenState, LoopState, Movement, Navigator, Rest, Route, WallpaperModel,
    looks_same, together,
};
use freshcoat_ui::{FADE, Follow, Motion, SNAPPY, button, fg, hot, mono, motion::grow, panel, segmented, space, text, toggle};
use gpui::{
    App, AppContext, Context, Entity, IntoElement, ParentElement, Render, Styled, Subscription, Task, Window, div, prelude::FluentBuilder,
    px, relative,
};

use super::parts::{PAD, every, is_on_top, row};
pub use mac::open;
pub use said::Act;
use said::{Known, Said, Up, Why};

pub type AskRest = Rc<dyn Fn() -> Option<Rest>>;
pub type Open = Rc<dyn Fn(Goes, &mut App)>;

/// Somewhere outside of Freshcoat.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Goes {
    Wallpaper,
    Extensions,
    /// Finder, to the Freshcoat that is running.
    ThisCopy,
    /// Finder, to another one.
    Copy(PathBuf),
}

/// The shapes the small one takes. A display that stands on its side would be higher than the window.
const SHAPES: (f32, f32) = (1.5, 2.6);
const RADIUS: f32 = 12.0;
/// How long it says that trying again helped.
const HELPED: Duration = Duration::from_secs(12);

/// A display, and what is on it.
#[derive(Clone, PartialEq)]
struct Screen {
    id: String,
    name: String,
    aspect: f32,
    recipe: Option<Recipe>,
    is_dark: Option<bool>,
    /// None while nothing is set there.
    up: Option<Up>,
}

pub struct LockScreenPanel {
    model: Entity<WallpaperModel>,
    navigator: Entity<Navigator>,
    ask_rest: AskRest,
    open: Open,
    live: Entity<LiveView>,
    films: Entity<films::Films>,
    rest: Option<Rest>,
    /// The page is in front, and nothing lies over it.
    is_seen: bool,
    /// More than one only while they show different things.
    screens: Vec<Screen>,
    /// The display that was picked. None: the main one.
    picked: Option<String>,
    said: Said,
    stuck: Follow,
    /// Somebody tried again: once nothing is in the way any more, the line begins with that.
    tried: bool,
    helped: Option<Task<()>>,
    /// What the picture was told last, so it is told once.
    told: Option<(Option<Recipe>, bool)>,
    aspect: Follow,
    bright: Follow,
    film: Follow,
    /// They stay while they go.
    acts: &'static [Act],
    acts_shown: Follow,
    _watch: ([Subscription; 3], Task<()>),
}

impl LockScreenPanel {
    pub fn new(
        model: Entity<WallpaperModel>,
        navigator: Entity<Navigator>,
        (ask_rest, open): (AskRest, Open),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let watch = [
            cx.observe(&model, |own, _, cx| own.look(cx)),
            cx.observe(&navigator, |own, _, cx| own.comes(cx)),
            cx.observe_window_activation(window, |own, _, cx| own.comes(cx)),
        ];
        let live = cx.new(|cx| LiveView::for_library(&model, cx).radius(RADIUS));
        let films = cx.new(|cx| films::Films::new(model.clone(), navigator.clone(), cx));
        let mut own = Self {
            rest: ask_rest(),
            films,
            model,
            navigator,
            ask_rest,
            open,
            live,
            is_seen: true,
            screens: Vec::new(),
            picked: None,
            said: Said::default(),
            stuck: Follow::new(0.0, FADE),
            tried: false,
            helped: None,
            told: None,
            aspect: Follow::new(0.0, SNAPPY),
            bright: Follow::new(1.0, Motion::Ease(0.35)),
            film: Follow::new(0.0, Motion::Ease(0.3)),
            acts: &[],
            acts_shown: Follow::new(1.0, FADE),
            _watch: (watch, every(5, cx, Self::ask)),
        };
        own.read(cx);
        own.aspect.snap(own.aspect.target());
        own.bright.snap(own.bright.target());
        own.stuck.snap(own.stuck.target());
        own
    }

    /// False while something lies over the page.
    pub fn show(&mut self, seen: bool, cx: &mut Context<Self>) {
        self.is_seen = seen;
        self.look(cx);
    }

    /// The page may be back on top, and nothing was read meanwhile.
    fn comes(&mut self, cx: &mut Context<Self>) {
        if is_on_top(&self.model, &self.navigator, cx) {
            self.rest = (self.ask_rest)();
        }
        self.look(cx);
    }

    fn ask(&mut self, cx: &mut Context<Self>) {
        if !is_on_top(&self.model, &self.navigator, cx) {
            return;
        }
        let rest = (self.ask_rest)();
        if rest != self.rest {
            self.rest = rest;
            self.read(cx);
        }
    }

    fn look(&mut self, cx: &mut Context<Self>) {
        if is_on_top(&self.model, &self.navigator, cx) {
            self.read(cx);
        } else if let Some((_, plays @ true)) = &mut self.told {
            *plays = false;
            self.live.update(cx, |live, cx| live.play(false, cx));
        }
    }

    /// Reads what the model says now. Not in a frame: it goes through the layers of the pictures.
    fn read(&mut self, cx: &mut Context<Self>) {
        let model = self.model.read(cx);
        self.screens = screens(model);
        let now = self.model.read(cx).lock_screen();
        let screen = self.screen().cloned();
        let up = screen.as_ref().and_then(|screen| screen.up.clone());
        let (is_on, is_one_of_several) = (model.moves_on_lock_screen(), self.screens.len() > 1);
        let is_left = model.left_over(screen.as_ref().map(|screen| screen.id.as_str())).is_some();
        let mut said = Said::of(&Known { is_on, state: &now.state, up, is_left, is_one_of_several, rest: self.rest.or(now.rest) });
        let is_over = !said.is_stuck && now.state != LockScreenState::Starting;
        if self.tried && is_over {
            self.tried = false;
            self.helped = said.moves.then(|| {
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(HELPED).await;
                    this.update(cx, |own, cx| {
                        own.helped = None;
                        own.read(cx);
                    })
                    .ok();
                })
            });
        }
        if self.helped.is_some() && said.moves {
            said.line = format!("It works now. {}", said.line);
        }
        self.stuck.to(f32::from(said.is_stuck));
        let (recipe, aspect, is_dark) = screen.map_or((None, SHAPES.0, None), |screen| (screen.recipe, screen.aspect, screen.is_dark));
        self.aspect.to(aspect);
        if let Some(is_dark) = is_dark {
            self.bright.to(if is_dark { 0.0 } else { 1.0 });
        }
        match (said.film, self.said.film) {
            (Some(share), Some(before)) if share >= before => self.film.to(share),
            (Some(share), _) => self.film.snap(share),
            _ => {}
        }
        if said.acts != self.said.acts && !said.acts.is_empty() {
            if !self.said.acts.is_empty() {
                self.acts_shown.snap(0.0);
                self.acts_shown.to(1.0);
            }
            self.acts = said.acts;
        }
        self.said = said;
        self.play(recipe, aspect, cx);
        cx.notify();
    }

    fn play(&mut self, recipe: Option<Recipe>, aspect: f32, cx: &mut Context<Self>) {
        let told = (recipe, self.said.moves && self.is_seen);
        self.live.update(cx, |live, cx| {
            live.set_shape(LiveShape::Of(aspect.into()), cx);
            if let Some(recipe) = &told.0 {
                live.show(recipe, true, cx);
            }
            if self.told.as_ref() != Some(&told) {
                live.play(told.1, cx);
            }
        });
        self.told = Some(told);
    }

    fn at(&self) -> usize {
        self.picked.as_ref().and_then(|id| self.screens.iter().position(|screen| screen.id == *id)).unwrap_or(0)
    }

    fn screen(&self) -> Option<&Screen> {
        self.screens.get(self.at())
    }

    fn act(&mut self, act: Act, cx: &mut Context<Self>) {
        // A second press can still hit a button that is on its way out.
        if !self.said.acts.contains(&act) {
            return;
        }
        self.tried = matches!(act, Act::TryAgain | Act::FilmAgain | Act::UseAgain);
        let state = &self.model.read(cx).lock_screen().state;
        let to = match act {
            Act::TryAgain => return self.model.update(cx, |model, cx| model.try_lock_screen_again(cx)),
            Act::FilmAgain => return self.model.update(cx, |model, cx| model.film_lock_screen_again(cx)),
            Act::UseAgain => {
                let is_picked = matches!(state, LockScreenState::Refused(LockScreenRefusal::Picked(_)));
                // The only display says which one it is: others may be unplugged, and nobody means those.
                let is_all = self.model.read(cx).displays().len() > 1 && (is_picked || self.screens.len() < 2);
                let display = self.screen().filter(|_| !is_all).map(|screen| screen.id.clone());
                return self.model.update(cx, |model, cx| model.use_lock_screen_again(display.as_deref(), cx));
            }
            Act::Choose => return self.navigator.update(cx, |navigator, cx| navigator.open(Route::LIBRARY, cx)),
            Act::OpenWallpaper => Goes::Wallpaper,
            Act::OpenExtensions => Goes::Extensions,
            Act::ShowInFinder => Goes::ThisCopy,
            Act::ShowCopy => match state {
                LockScreenState::Refused(LockScreenRefusal::OtherCopy(app)) => Goes::Copy(app.clone()),
                _ => return,
            },
        };
        (self.open)(to, cx);
    }

    /// Which display the small one is, while they differ.
    fn picker(&self, room: f32, cx: &Context<Self>) -> impl IntoElement + use<> {
        let count = self.screens.len();
        let letters = ((room / count.max(1) as f32 - 34.0) / 6.6).max(5.0) as usize;
        let names: Vec<String> = self.screens.iter().map(|screen| HomeText::short(&screen.name, letters)).collect();
        let own = cx.weak_entity();
        let pick = move |index: usize, _: &mut Window, cx: &mut App| {
            own.update(cx, |own, cx| {
                own.picked = own.screens.get(index).map(|screen| screen.id.clone());
                own.look(cx);
            })
            .ok();
        };
        grow(
            "lock-screens",
            div().pt(px(space::S)).when(count > 1, |el| el.child(segmented("lock-screen", names, self.at(), pick).fills())),
        )
        .shown(count > 1)
    }

    fn switch(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let model = self.model.read(cx);
        let can = model.lock_screen().state != LockScreenState::NotInstalled;
        let model = self.model.clone();
        toggle("lock-moves", can && model.read(cx).moves_on_lock_screen())
            .disabled(!can)
            .in_vain(self.said.is_stuck)
            .on_change(move |on, _, cx| model.update(cx, |model, cx| model.set_moves_on_lock_screen(on, cx)))
    }

    fn film(&mut self, window: &Window) -> impl IntoElement + use<> {
        let share = self.film.now(window).clamp(0.0, 1.0);
        let bar = div().h(px(6.0)).flex_1().rounded(px(3.0)).bg(fg().opacity(0.14)).child(
            // Round at its end from the first moment.
            div().h_full().min_w(px(6.0)).w(relative(share)).rounded(px(3.0)).bg(hot()),
        );
        let much = mono(text::META).flex_none().w(px(36.0)).whitespace_nowrap().text_right().text_color(fg().opacity(0.78));
        let strip = div().pt(px(space::S)).flex().items_center().gap(px(space::XS)).child(bar);
        grow("lock-film", strip.child(much.child(format!("{:.0} %", (share * 100.0).floor())))).shown(self.said.film.is_some())
    }

    fn buttons(&mut self, window: &Window, cx: &Context<Self>) -> impl IntoElement + use<> {
        let buttons = self.acts.iter().map(|act| {
            let act = *act;
            button(act.title(), act.title()).small().on_click(cx.listener(move |own, _, _, cx| own.act(act, cx)))
        });
        let line = div().pt(px(space::S)).flex().flex_wrap().gap(px(space::XS)).opacity(self.acts_shown.now(window)).children(buttons);
        grow("lock-acts", line).shown(!self.said.acts.is_empty())
    }
}

/// The displays with what is on them, the main one first. Only that one while all show the same.
fn screens(model: &WallpaperModel) -> Vec<Screen> {
    let mut displays: Vec<DisplayInfo> = model.displays().to_vec();
    if displays.is_empty() {
        displays.push(model.main_display());
    }
    displays.sort_by_key(|display| !display.is_main);
    let mut all: Vec<Screen> = displays.iter().map(|display| screen(model, display)).collect();
    let is_same = all.windows(2).all(|pair| {
        // Whether something is set, and whether it is Freshcoat's.
        let stands = |screen: &Screen| screen.up.as_ref().map(|up| up.is_other);
        let looks = pair[0].recipe == pair[1].recipe || pair[0].recipe.as_ref().zip(pair[1].recipe.as_ref()).is_some_and(looks_same);
        stands(&pair[0]) == stands(&pair[1]) && looks
    });
    if is_same {
        let movements: Vec<LoopState> = all.iter().filter_map(|screen| Some(screen.up.as_ref()?.movement.clone())).collect();
        all.truncate(1);
        if let Some(up) = all.first_mut().and_then(|screen| screen.up.as_mut()) {
            up.movement = together(&movements);
        }
    }
    all
}

fn screen(model: &WallpaperModel, display: &DisplayInfo) -> Screen {
    let is_set = model.running(Some(&display.id)).is_some();
    // Nothing set: what would come first.
    let next = if is_set { model.showing(Some(&display.id)) } else { model.on_now().now }.map(|now| now.slot);
    let there = model.lock_screen().pictures.iter().find(|picture| picture.display == display.id);
    let film = there.filter(|there| there.recipe.is_some()).map(|there| there.movement.clone());
    // What really is up, where that is known: the engine can be a moment behind, and behind a full-screen app it waits.
    let recipe = there.and_then(|there| there.recipe.clone()).or_else(|| model.recipe(next.as_ref()?));
    let slot = recipe.as_ref().and_then(|recipe| model.slot_of(recipe, next));
    let movement = match (film, recipe.as_ref().map(|recipe| model.movement(recipe))) {
        // The model hears of a finished video first.
        (None | Some(LoopState::Still), Some(Movement::Video(film))) => LoopState::Ready(film),
        (None, Some(Movement::Drawn)) => LoopState::Waiting,
        (film, _) => film.unwrap_or(LoopState::Still),
    };
    let up = recipe.as_ref().filter(|_| is_set).map(|recipe| Up {
        name: slot.as_ref().and_then(|slot| Some(model.picture(&slot.picture)?.name.clone())),
        why: if movement == LoopState::Still { why(model, recipe) } else { Why::Unknown },
        movement,
        is_other: there.is_some_and(|there| there.is_declined),
        other_app: there.and_then(|there| there.other_app.clone()),
    });
    Screen {
        id: display.id.clone(),
        name: display.name.clone(),
        aspect: (display.size.aspect() as f32).clamp(SHAPES.0, SHAPES.1),
        is_dark: slot.as_ref().and_then(|slot| model.slot_is_dark(slot)),
        recipe,
        up,
    }
}

fn why(model: &WallpaperModel, recipe: &Recipe) -> Why {
    let is_preparing = |recipe: &Recipe| recipe.is_plain_photo() && model.is_preparing(recipe);
    match is_preparing(recipe) {
        true if model.is_out_of_room(recipe) => Why::NoRoom,
        true => Why::Preparing,
        false => Why::of(recipe, |recipe| model.movement(recipe).moves() || is_preparing(recipe)),
    }
}

impl Render for LockScreenPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let room = super::column(window) - 2.0 * PAD;
        let high = (room / self.aspect.now(window).max(1.0)).round();
        let bright = self.bright.now(window);
        let model = self.model.read(cx);
        let face = face::face(&self.live, (room, high), RADIUS, model.now().to_zoned_datetime(model.zone().clone()), bright);
        let has_films = model.moves_on_lock_screen() && model.lock_screen().state != LockScreenState::NotInstalled;
        let stuck = self.stuck.now(window);
        let dot = div().flex_none().w(px(15.0 * stuck)).opacity(stuck).child(div().size(px(7.0)).rounded_full().bg(hot()));
        let title = div().flex().items_center().child(dot).child("Move on the lock screen");
        let line = row("lock-note", title, self.said.line.clone(), self.switch(cx));
        panel()
            .flex()
            .flex_col()
            .p(px(PAD))
            .child(face)
            .child(self.picker(room, cx))
            .child(div().pt(px(space::M)).child(line))
            .child(self.film(window))
            .child(self.buttons(window, cx))
            .child(grow("lock-films", self.films.clone()).shown(has_films))
    }
}

#[cfg(test)]
mod tests;
