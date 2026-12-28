//! What is on the desktop, large, with what comes next.

use std::sync::Arc;

use freshcoat_kit::{Mode, Palette, Recipe, ShapeKind, Showing};
use freshcoat_model::{HomeText, LiveView, Movement, OnNow, Recent, WallpaperModel};
use freshcoat_render::{Face, Way};
use freshcoat_ui::{Button, button};
use gpui::{App, AppContext, Context, Entity, SharedString, Window};

use super::{
    Frame,
    big::Big,
    foot::{BETWEEN, Buttons, Fits},
    turn::{Look, Manner, Turn},
};
use crate::{HomePage, Tool};

pub const NEXT: usize = 3;
const STAYS: &str = "until you change it";
/// A name on a button is cut off after so many letters.
const LETTERS: usize = 18;

/// One of the next three.
#[derive(Clone, Debug, PartialEq)]
pub struct Next {
    pub id: String,
    pub recipe: Recipe,
    pub title: SharedString,
    /// "17:27". None in a collection that doesn't change by itself.
    pub time: Option<SharedString>,
}

/// What the picture that is on can do besides being changed. Only one of them: they stand in a line of text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Hold {
    #[default]
    Nothing,
    Stay,
    GoOn,
    BackToNow,
}

impl Hold {
    fn of(model: &WallpaperModel) -> Self {
        let home = model.home_display();
        let home = home.as_deref();
        if model.stays(home) {
            Self::GoOn
        } else if model.light_of_day(home).is_some() {
            Self::BackToNow
        } else if model.can_stay(home) {
            Self::Stay
        } else {
            Self::Nothing
        }
    }

    pub fn title(self) -> Option<&'static str> {
        [None, Some("Stay with this one"), Some("Go on"), Some("Back to now")][self as usize]
    }
}

/// Everything there is to say about it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    pub on: OnNow,
    pub look: Option<Recipe>,
    /// The collection's name, or the picture's. Empty when nothing is on.
    pub title: SharedString,
    /// "until 17:27"
    pub when: SharedString,
    /// The main one, when each has its own.
    pub display: Option<SharedString>,
    pub problem: Option<SharedString>,
    pub next: Vec<Next>,
    /// What was up before it. Only while nothing comes next.
    pub before: Vec<(Recent, Next)>,
    pub can_skip: bool,
    pub hold: Hold,
    /// What was on before, and what that is called.
    pub back: Option<(Recent, SharedString)>,
    /// Nothing is on, and the last picture is still up: why.
    pub left: Option<SharedString>,
    /// What would go on again: "Slow Halo".
    pub again: Option<SharedString>,
}

impl Facts {
    pub fn of(model: &WallpaperModel) -> Self {
        let on = model.on_now();
        let look = on.now.as_ref().and_then(|now| model.recipe(&now.slot));
        let back = model.back().map(|to| (model.back_name(&to).into(), to)).map(|(name, to)| (to, name));
        if !on.is_set
            && let Some(left) = model.left_over(model.home_display().as_deref())
        {
            let still = match left.alone {
                Some(since) => {
                    let since = HomeText::new(model.zone().clone()).alone(since, model.now());
                    format!("{since}. {} is still up", left.name)
                }
                None => format!("{} is deleted. {} is still up", left.name, left.whose()),
            };
            let look = left.look.map(|(_, recipe)| recipe);
            let again = model.left_name().map(|name| name.to_owned().into());
            return Self { on, look, title: left.name.into(), left: Some(still.into()), again, back, ..Self::default() };
        }
        if !on.is_set {
            // Another display may have something: then only this one is still free.
            let main = model.main_display();
            let is_elsewhere = model.state().separate && model.displays().iter().any(|display| model.running(Some(&display.id)).is_some());
            // Told to leave it alone, and what was there before Freshcoat is back.
            let left = model.left_alone_at().filter(|_| !is_elsewhere).map(|since| {
                let since = HomeText::new(model.zone().clone()).alone(since, model.now());
                format!("{since}. Nothing from Freshcoat is on your desktop").into()
            });
            let again = left.as_ref().and_then(|_: &SharedString| model.left_name()).map(|name| name.to_owned().into());
            return Self { on, look, display: is_elsewhere.then(|| main.name.into()), left, again, ..Self::default() };
        }
        let bar = model.bar_text(&on);
        let next = model.up_next(&on).into_iter().filter(|_| !on.stays()).take(NEXT).filter_map(|tile| {
            let recipe = model.recipe(&tile.slot)?;
            Some(Next { id: tile.id, recipe, title: tile.title.into(), time: tile.time.map(Into::into) })
        });
        let next: Vec<_> = next.collect();
        let before = model.recent().into_iter().filter(|_| next.is_empty()).take(NEXT).filter_map(|recent| {
            let picture = model.picture(&recent.picture)?;
            let (id, title) = (picture.id.clone(), picture.name.clone().into());
            Some((recent, Next { id, recipe: picture.recipe.clone(), title, time: None }))
        });
        let display = (model.state().separate && model.displays().len() > 1).then(|| model.main_display().name.into());
        Self {
            look,
            title: on.title.clone().into(),
            when: when(model, &on).into(),
            display,
            problem: bar.is_problem.then(|| bar.line.into()),
            before: before.collect(),
            next,
            can_skip: model.skip_target(&on).is_some(),
            hold: Hold::of(model),
            back,
            left: None,
            again: None,
            on,
        }
    }

    /// Next to the red dot of the strip. A narrow one has no room for the name. What went wrong stands in the open tool.
    pub fn strip(&self, is_narrow: bool) -> SharedString {
        if self.problem.is_some() {
            return "That didn't work".into();
        }
        match (self.on.is_set, is_narrow) {
            (false, _) if self.left.is_some() => if self.again.is_some() { "Left alone" } else { "Still up" }.into(),
            (false, _) => "Nothing is on yet".into(),
            (true, true) => capital(&self.when).into(),
            (true, false) if self.when == STAYS => self.title.clone(),
            (true, false) => format!("{}, {}", self.title, self.when).into(),
        }
    }

    /// Under the name of what is on.
    pub fn line(&self) -> SharedString {
        match (&self.problem, &self.display) {
            (Some(problem), _) => problem.clone(),
            (_, Some(display)) => format!("{display}, {}", self.when).into(),
            _ => format!("on your desktop {}", self.when).into(),
        }
    }

    pub fn nothing(&self) -> SharedString {
        match &self.display {
            _ if self.left.is_some() => self.left.clone().unwrap_or_default(),
            Some(display) => format!("Nothing is set on {display} yet").into(),
            None => "Nothing from Freshcoat is on your desktop yet".into(),
        }
    }
}

fn when(model: &WallpaperModel, on: &OnNow) -> String {
    let stays = || STAYS.to_owned();
    let Some(shown) = &on.now else { return "but it has no pictures yet".to_owned() };
    let Some(collection) = &on.collection else { return stays() };
    if model.collection(&collection.id).is_some_and(|stored| model.is_standing_in(stored)) {
        return "while macOS is dark".to_owned();
    }
    let text = HomeText::new(model.zone().clone());
    if on.stays() {
        return "until you go on".to_owned();
    }
    match shown.until.filter(|_| collection.mode != Mode::Single) {
        Some(until) => format!("until {}", text.moment(until, model.now())),
        None => stays(),
    }
}

/// In place of a picture when there is none.
fn quiet() -> Recipe {
    let colors = Palette::COBALT.colors;
    Recipe::shaped(ShapeKind::Sheets, [("angle", -24.0), ("count", 7.0)], colors).with_seed(15.5).with_grain(0.12).with_vignette(0.4)
}

fn capital(words: &str) -> String {
    let mut letters = words.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

fn short(name: &str) -> String {
    if name.chars().count() <= LETTERS {
        return name.to_owned();
    }
    let cut: String = name.chars().take(LETTERS - 1).collect();
    format!("{}…", cut.trim_end())
}

pub struct Library {
    pub big: Big,
    turn: Option<Turn>,
    pub facts: Facts,
    /// Plays the loop of a video: the film draws only what Freshcoat itself can draw.
    live: Entity<LiveView>,
    is_video: bool,
    /// The model has changed since.
    pub is_stale: bool,
}

impl Library {
    pub fn new(model: &Entity<WallpaperModel>, cx: &mut Context<HomePage>) -> Self {
        let live = cx.new(|cx| LiveView::for_library(model, cx));
        Self { big: Big::new(model, cx), turn: None, facts: Facts::default(), live, is_video: false, is_stale: true }
    }

    /// `is_seen`: somebody watches, so the next picture comes over the last one.
    pub fn follow(&mut self, model: &WallpaperModel, is_seen: bool) {
        if !std::mem::take(&mut self.is_stale) {
            return;
        }
        self.facts = Facts::of(model);
        // The name of the tool stands where a picture has big words of its own.
        self.facts.look = self.facts.look.take().map(Recipe::without_words);
        self.is_video = self.facts.look.as_ref().is_some_and(|look| matches!(model.movement(look), Movement::Video(_)));
        let look = Arc::new(self.facts.look.clone().unwrap_or_else(quiet));
        match &mut self.turn {
            None => self.turn = Some(Turn::new(look)),
            Some(turn) if is_seen => {
                turn.go(look, Manner { way: Way::Melt, at: [0.5; 2], from: 0.0, seconds: 0.9 }, &mut self.big.film);
            }
            Some(turn) => {
                if *turn.look() != look {
                    turn.snap(look);
                }
            }
        }
    }

    pub fn step(&mut self, frame: &Frame, window: &mut Window, cx: &mut App) {
        let moves = frame.moves(Tool::Library);
        let shot = match &mut self.turn {
            Some(turn) => {
                turn.step(window);
                turn.shot(|look: &Look| Face::Picture(look.clone()))
            }
            None => freshcoat_render::Shot::of(Face::Black),
        };
        let look = self.facts.look.clone().filter(|_| self.is_video);
        if let Some(look) = look {
            self.live.update(cx, |live, cx| {
                live.show_at(&look, frame.pixels, true, cx);
                live.play(moves, cx);
            });
        }
        self.big.step(shot, moves, frame.pixels, frame.words(Tool::Library), window, cx);
    }

    /// The loop, over the film.
    pub fn video(&self) -> Option<Entity<LiveView>> {
        self.is_video.then(|| self.live.clone())
    }
}

impl HomePage {
    pub(super) fn put_next_on(&mut self, index: usize, cx: &mut Context<Self>) {
        let facts = &self.tools.library.facts;
        if facts.next.is_empty() {
            let Some((to, _)) = facts.before.get(index).cloned() else { return };
            return self.go_back(&to, cx);
        }
        let (Some(next), on) = (facts.next.get(index).map(|next| next.id.clone()), facts.on.clone()) else { return };
        self.model.update(cx, |model, cx| {
            let Some(tile) = model.up_next(&on).into_iter().find(|tile| tile.id == next) else { return };
            match tile.run {
                Some(run) => {
                    let home = model.home_display();
                    model.run(run, home.as_deref(), cx);
                }
                None => model.choose(&tile.slot.picture, &on, cx),
            }
        });
    }

    pub fn skip(&mut self, cx: &mut Context<Self>) {
        self.model.update(cx, |model, cx| {
            let home = model.home_display();
            model.skip(home.as_deref(), cx);
        });
    }

    /// The first collection there is.
    fn begin(&mut self, cx: &mut Context<Self>) {
        let Some(first) = self.tools.library.facts.on.showing.clone() else { return };
        self.model.update(cx, |model, cx| {
            let home = model.home_display();
            model.put_on(first, home.as_deref(), cx)
        });
    }

    pub(super) fn go_back(&mut self, to: &Recent, cx: &mut Context<Self>) {
        self.model.update(cx, |model, cx| _ = model.go_back(to, cx));
    }

    /// Beside the line that says until when.
    pub(super) fn hold(&self, cx: &mut Context<Self>) -> Option<Button> {
        let hold = self.tools.library.facts.hold;
        let press = cx.listener(move |own, _, _, cx| {
            own.model.update(cx, |model, cx| {
                let home = model.home_display();
                match hold {
                    Hold::Nothing => {}
                    Hold::Stay => model.stay(home.as_deref(), cx),
                    Hold::GoOn => model.go_on(home.as_deref(), cx),
                    Hold::BackToNow => model.back_to_day(home.as_deref(), cx),
                }
            });
        });
        Some(button("hold", hold.title()?).small().on_click(press))
    }

    /// `room` is what they may take. The way back only comes along when all of them fit.
    pub(super) fn library_buttons(&self, room: f32, window: &Window, cx: &mut Context<Self>) -> Buttons {
        let facts = &self.tools.library.facts;
        let mut buttons = Buttons::default();
        let opens = |is_main: bool, cx: &mut Context<Self>| {
            let open = button("open-library", "Open the Library").on_click(cx.listener(|own, _, _, cx| own.go_to(Tool::Library, cx)));
            if is_main { open.main() } else { open }
        };
        let words = Fits::words(&["Open the Library"]);
        let skip = Fits::words(&["Skip to the next"]);
        if facts.on.is_set || facts.left.is_some() {
            let again = facts.again.as_ref().map(|name| format!("Go on with {}", short(name)));
            let mut others = vec![words.width(window)];
            others.extend(facts.can_skip.then(|| skip.width(window)));
            others.extend(again.as_ref().map(|label| Fits::words(&[label]).width(window)));
            let taken: f32 = others.iter().map(|width| width + BETWEEN).sum();
            if let Some((to, name)) = facts.back.clone().filter(|_| again.is_none()) {
                let label = format!("Back to {}", short(&name));
                let words = [label.as_str()];
                let fits = Fits::words(&words);
                if taken + fits.width(window) <= room {
                    let back = button("back-to", label.clone()).on_click(cx.listener(move |own, _, _, cx| own.go_back(&to, cx)));
                    buttons.add(back, fits, window);
                }
            }
            if facts.can_skip {
                let press = button("skip", "Skip to the next").on_click(cx.listener(|own, _, _, cx| own.skip(cx)));
                buttons.add(press, skip, window);
            }
            buttons.add(opens(again.is_none(), cx), words, window);
            if let Some(label) = again {
                let go = button("again", label.clone()).main();
                let go = go.on_click(cx.listener(|own, _, _, cx| own.model.update(cx, |model, cx| model.go_on_again(cx))));
                buttons.add(go, Fits::words(&[&label]), window);
            }
            return buttons;
        }
        buttons.add(opens(false, cx), words, window);
        if matches!(facts.on.showing, Some(Showing::Collection(_))) && facts.look.is_some() {
            let label = format!("Put on {}", short(&facts.on.title));
            let begin = button("begin", label.clone()).main().on_click(cx.listener(|own, _, _, cx| own.begin(cx)));
            buttons.add(begin, Fits::words(&[&label]), window);
        } else {
            let shuffle = button("shuffle-something", "Shuffle something").main();
            let shuffle = shuffle.on_click(cx.listener(|own, _, _, cx| own.open_tool(Tool::Shuffle, cx)));
            buttons.add(shuffle, Fits::words(&["Shuffle something"]), window);
        }
        buttons
    }
}
