//! Scene 6: every collection as a column, as high as it has pictures. They swell under the pointer, and a click lets one of them
//! flood the window. That is what lies on the desktop then.

mod aim;
mod cells;
mod flood;
mod hand;
mod offers;
mod pointed;
mod view;
mod wall;

use std::{cell::Cell, rc::Rc, sync::Arc, time::Duration};

use freshcoat_kit::{CollectionID, Recipe};
use freshcoat_model::WallpaperModel;
use freshcoat_render::{Bend, Face, Passage, Shot, Way};
use freshcoat_ui::{Follow, Motion, look, poster_width};
use gpui::{
    AnyElement, AppContext, Context, Entity, EventEmitter, IntoElement, ParentElement, Pixels, Point, SharedString, Size, Styled,
    Subscription, Window, div, px,
};

use self::{
    aim::Aim,
    cells::Cells,
    flood::Flood,
    hand::Hand,
    offers::Offer,
    pointed::Pointed,
    wall::{Lid, Place, Swell, Wall},
};
use super::starter;
use crate::{
    LoginSwitch,
    desk::{
        Switches,
        setting::{self, Setting},
    },
    press::{QUICK, press},
    scene::{Ask, Said, Scene, Tick},
    words::Scale,
};

const TOLD: Motion = Motion::Ease(0.35);
const GONE: Motion = Motion::Ease(0.16);
/// How much of a picture is there when words are written on it, and how much of it is left when others are.
const SETTLED: f32 = 0.94;
const LEFT: f32 = 0.3;
/// The way here is over for the picture before it when the last columns still grow.
const CLEARS: f32 = 0.8;
/// The pictures are drawn once the introduction has begun, so that nobody waits for them here.
const AHEAD: Duration = Duration::from_millis(2500);

pub struct Start {
    model: Entity<WallpaperModel>,
    switches: Entity<Switches>,
    setting: Setting,
    offers: Vec<Offer>,
    cells: Cells,
    wall: Wall,
    /// Set here, or on already when it was clicked.
    picked: Option<Flood>,
    /// What was picked before and still runs back into its column.
    falls: Vec<Flood>,
    /// How far the columns have grown since other ones came, and how far they have on the way from the scene before.
    grown: Follow,
    arrived: f32,
    pointer: Option<Point<Pixels>>,
    hand: Hand,
    aim: Aim,
    over: Option<Place>,
    /// The column a button went down on.
    pressed: Option<usize>,
    down: Follow,
    pointed: Pointed,
    told: Follow,
    /// How much of the way back is there.
    back: Follow,
    /// How much of the switches, which go while the wall swells into their place, and how high they are.
    panel: Follow,
    panel_high: Rc<Cell<f32>>,
    note: Option<SharedString>,
    has_something: bool,
    /// Of the switches, which make room for the note.
    lower: Follow,
    is_on: bool,
    view: Size<Pixels>,
    /// How far down the title bar reaches, where no picture is meant.
    bar: Pixels,
    _watch: Subscription,
}

impl EventEmitter<Ask> for Start {}

impl Start {
    pub fn new(model: Entity<WallpaperModel>, login: LoginSwitch, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let watch = cx.observe(&model, |own, _, cx| own.look(cx));
        let switches = cx.new(|cx| Switches::new(model.clone(), login, window, cx));
        cx.on_release(|own, cx| own.cells.clear(cx)).detach();
        cx.spawn(async move |own, cx| {
            cx.background_executor().timer(AHEAD).await;
            own.update(cx, |own, cx| own.cells.look(None, &own.model.read(cx).pool.clone(), cx)).ok();
        })
        .detach();
        let mut own = Self {
            model,
            switches,
            setting: Setting::default(),
            offers: Vec::new(),
            cells: Cells::default(),
            wall: Wall::default(),
            picked: None,
            falls: Vec::new(),
            grown: Follow::new(1.0, Motion::Ease(1.0)),
            arrived: 0.0,
            pointer: None,
            hand: Hand::default(),
            aim: Aim::default(),
            over: None,
            pressed: None,
            down: Follow::new(0.0, QUICK),
            pointed: Pointed::default(),
            told: Follow::new(0.0, TOLD),
            back: Follow::new(0.0, Motion::Ease(0.25)),
            panel: Follow::new(1.0, Motion::Ease(0.2)),
            panel_high: Rc::new(Cell::new(94.0)),
            note: None,
            has_something: false,
            lower: Follow::new(0.0, Motion::Ease(0.3)),
            is_on: false,
            view: Size::default(),
            bar: px(0.0),
            _watch: watch,
        };
        own.look(cx);
        own.grown.snap(1.0);
        own.lower.snap(own.lower.target());
        let ids: Vec<_> = own.offers.iter().map(|offer| offer.id.clone()).collect();
        let ids: Vec<_> = ids.iter().map(String::as_str).collect();
        own.model.update(cx, |model, _| model.measure_first(&ids));
        own
    }

    /// The collections of the wall from left to right, and what each would put on the desktop.
    pub fn offers(&self) -> Vec<(CollectionID, Arc<Recipe>)> {
        self.offers.iter().map(|offer| (offer.id.clone(), offer.recipe.clone())).collect()
    }

    pub fn switches(&self) -> &Entity<Switches> {
        &self.switches
    }

    /// The picked collection is on the desktop.
    pub fn is_set(&self) -> bool {
        self.picked.is_some()
    }

    pub fn can_undo(&self, cx: &gpui::App) -> bool {
        self.picked.as_ref().is_some_and(|picked| self.setting.can_undo(&picked.offer.id, self.model.read(cx)))
    }

    /// The name that stands in place of the title, for the collection the pointer is on.
    pub fn pointed(&self) -> Option<SharedString> {
        self.over.and_then(|over| Some(self.offers.get(over.column)?.name.clone()))
    }

    /// Where a column is now, in shares of the window: left, right and top.
    pub fn column(&self, id: &str) -> Option<[f32; 3]> {
        let index = self.offers.iter().position(|offer| offer.id == id).filter(|index| *index < self.wall.columns())?;
        let [left, right, top, _] = self.wall.column(index, self.swell());
        let (width, height) = (f32::from(self.view.width).max(1.0), f32::from(self.view.height).max(1.0));
        Some([left / width, right / width, top / height])
    }

    /// Sets it, and the window is full of it.
    pub fn choose(&mut self, collection: &str, cx: &mut Context<Self>) {
        let setting = &mut self.setting;
        self.model.update(cx, |model, cx| setting.set(collection, model, cx));
        let model = self.model.read(cx);
        if setting::is_on(model, collection)
            && let Some(offer) = Offer::read(model, collection)
        {
            self.pick(offer);
        }
        self.look(cx);
    }

    fn pick(&mut self, offer: Offer) {
        let from = self.column(&offer.id).unwrap_or([0.0, 1.0, 1.0]);
        self.picked = Some(Flood::new(offer, from));
        self.hand.lands();
    }

    /// Puts back what was there before. Not while its button only fades out: it isn't there any more then.
    pub fn undo(&mut self, cx: &mut Context<Self>) {
        if !self.is_on || !self.can_undo(cx) {
            return;
        }
        let setting = &mut self.setting;
        self.model.update(cx, |model, cx| setting.undo(model, cx));
        self.look(cx);
    }

    /// Reads what the model says now.
    fn look(&mut self, cx: &mut Context<Self>) {
        let model = self.model.read(cx);
        // Asked in any case: that is how it learns that something else was set meanwhile.
        let problem = self.setting.problem(self.picked.as_ref().map_or("", |picked| &picked.offer.id), model);
        match &mut self.picked {
            Some(picked) if !setting::is_on(model, &picked.offer.id) => self.let_go(),
            Some(picked) => {
                if let Some(offer) = Offer::read(model, &picked.offer.id) {
                    picked.become_(offer);
                }
            }
            // It was set on a display that is the main one again.
            None => {
                if let Some(offer) = self.setting.undoes(model).and_then(|id| Offer::read(model, &id)) {
                    self.pick(offer);
                }
            }
        }
        if self.picked.is_none() {
            let offers = offers::offers(model);
            let is_same = offers.len() == self.offers.len() && offers.iter().zip(&self.offers).all(|(a, b)| a.id == b.id);
            if !is_same {
                self.grown.snap(0.0);
                self.grown.to(1.0);
                self.over = None;
            }
            self.offers = offers;
            self.cells.keep(self.offers.iter().flat_map(view::shown), model);
        }
        self.has_something = model.running(None).is_some_and(|running| model.title_of(&running.showing).is_some());
        self.note = offers::note(model, self.picked.as_ref().map(|picked| &picked.offer)).map(Into::into);
        self.lower.to(f32::from(self.note.is_some()));
        if let Some(problem) = problem {
            // Not while the model is telling about its change.
            let model = self.model.clone();
            cx.defer(move |cx| model.update(cx, |model, cx| model.show_problem(problem, cx)));
        }
        cx.notify();
    }

    /// Something else is on the desktop now: the picture runs back.
    fn let_go(&mut self) {
        let Some(mut picked) = self.picked.take() else { return };
        picked.goes();
        self.falls.push(picked);
        self.over = None;
        self.hand.lands();
    }

    /// How much of the window is taken by what was picked.
    fn flooded(&self) -> f32 {
        self.falls.iter().chain(&self.picked).map(Flood::much).fold(0.0, f32::max)
    }

    fn face(&self) -> Face {
        if let Some(whole) = self.picked.as_ref().and_then(Flood::picture) {
            return Face::Picture(whole);
        }
        if self.offers.is_empty() && self.flooded() == 0.0 {
            return starter("starter-moonrise").map_or(Face::Black, Face::Picture);
        }
        let strips: Vec<_> = self.falls.iter().chain(&self.picked).flat_map(Flood::strips).collect();
        if strips.is_empty() { Face::Black } else { Face::Strips(Box::new(Face::Black), strips) }
    }

    /// One of them can be picked.
    fn is_open(&self) -> bool {
        self.picked.is_none() && self.is_on && !self.offers.is_empty()
    }

    /// The words wait until the picture they are written on is there: on a pale one they have another ink.
    fn has_ground(&self) -> bool {
        match &self.picked {
            Some(picked) => picked.much() >= SETTLED && self.arrived >= SETTLED,
            None => self.flooded() <= LEFT,
        }
    }

    fn swell(&self) -> Swell {
        self.aim.swell()
    }

    /// Which cell is meant there. Goes by where they rest, so that none of them slips away from under the pointer.
    fn place(&self, at: Point<Pixels>) -> Option<([f32; 2], Place)> {
        let at = Some(at).filter(|at| at.y >= self.bar).map(|at| [f32::from(at.x), f32::from(at.y)])?;
        let held = || self.over.and_then(|_| self.wall.held(at, self.swell()));
        let on = if self.wall.hit(at).is_some() { at } else { held()? };
        Some((on, self.wall.hit(on)?))
    }

    fn hover(&mut self, dt: f32) {
        let is_open = self.is_open() && self.grown.at() >= 0.8 && self.flooded() <= LEFT;
        let has_moved = self.hand.has_moved();
        let hand = self.pointer.filter(|_| has_moved && is_open).and_then(|at| self.place(at));
        let at = self.aim.step(hand.map(|(at, _)| at), has_moved, is_open, &self.wall, dt);
        self.over = at.and_then(|at| self.wall.hit(at));
        let words = self.over.and_then(|over| self.offers.get(over.column)).map(|offer| (offer.name.clone(), offer.says.clone()));
        self.pointed.say(words);
        self.panel.to(f32::from(self.over.is_none()));
    }

    /// Draws the pictures around the pointer larger.
    fn enlarge(&mut self, cx: &mut Context<Self>) {
        let Some(over) = self.over else { return };
        let near = |own: usize, other: usize| own.abs_diff(other) <= 1;
        let mut wanted = Vec::new();
        for (column, offer) in self.offers.iter().enumerate().filter(|(column, _)| near(*column, over.column)) {
            for (row, slot) in view::shown(offer).enumerate().filter(|(row, _)| near(*row, over.row)) {
                wanted.push((column.abs_diff(over.column) + row.abs_diff(over.row), slot));
            }
        }
        wanted.sort_by_key(|(far, _)| *far);
        let wanted: Vec<_> = wanted.into_iter().map(|(_, slot)| slot).collect();
        self.cells.enlarge(&wanted, &self.model.read(cx).pool.clone(), cx);
    }

    fn scale(&self) -> Scale {
        Scale::new(self.view.width.into(), self.view.height.into())
    }

    fn build(&mut self) {
        let scale = self.scale();
        let (title, unit) = (self.first_words().0, scale.unit);
        let long = title.iter().map(|line| poster_width(line, scale.poster(2), 124.0)).fold(0.0, f32::max);
        let title = Lid { right: scale.side() + long + 20.0 * unit, bottom: scale.below(2, 0.0) + 24.0 * unit };
        let panel = self.panel_top() + self.panel_high.get() + 18.0;
        let panel = Lid { right: scale.side() + self.panel_wide() + 16.0, bottom: panel };
        let counts: Vec<usize> = self.offers.iter().map(|offer| view::shown(offer).count()).collect();
        let under = pointed::bottom(scale) + 14.0 * unit;
        self.wall = Wall::new(&counts, [scale.width, scale.height], unit, &[title, panel], under);
    }
}

impl Scene for Start {
    fn enter(&mut self, _: bool, _: &mut Window, cx: &mut Context<Self>) {
        // Time has gone on since the model spoke last.
        self.look(cx);
        self.grown.snap(1.0);
        self.picked.iter_mut().for_each(Flood::settle);
    }

    fn leave(&mut self, cx: &mut Context<Self>) {
        self.falls.clear();
        self.picked.iter_mut().for_each(Flood::settle);
        self.told.snap(0.0);
        self.back.snap(f32::from(self.can_undo(cx)));
        self.down.snap(0.0);
        self.panel.snap(1.0);
        self.aim.rest();
        self.pointed = Pointed::default();
        (self.pointer, self.over, self.is_on) = (None, None, false);
        self.switches.update(cx, |switches, cx| switches.show(false, cx));
    }

    fn step(&mut self, tick: &Tick, window: &mut Window, cx: &mut Context<Self>) -> Said {
        if tick.is_on && !self.is_on {
            self.hand.lands();
        }
        (self.view, self.is_on, self.arrived) = (tick.view, tick.is_on, (1.0 + tick.off).clamp(0.0, 1.0));
        self.bar = px(if window.is_fullscreen() { 0.0 } else { look::BAR });
        self.hand.step(window.mouse_position(), tick.dt);
        self.switches.update(cx, |switches, cx| switches.show(tick.is_told, cx));
        self.told.to_with(f32::from(tick.is_told), if tick.is_told { TOLD } else { GONE });
        self.build();
        self.hover(tick.dt);
        self.cells.look(Some(self.wall.high() * window.scale_factor()), &self.model.read(cx).pool.clone(), cx);
        self.enlarge(cx);

        let mut is_moving = self.cells.step(tick.dt) || self.pointed.step(tick.dt) || !self.hand.is_free();
        is_moving |= self.is_open() && self.aim.is_moving();
        self.falls.iter_mut().chain(&mut self.picked).for_each(|flood| is_moving |= flood.step(tick.dt));
        self.falls.retain(|flood| !flood.is_gone());
        let flooded = self.picked.as_ref().map_or(0.0, Flood::much);
        self.back.to(f32::from(self.can_undo(cx) && flooded > 0.7 && self.hand.is_free()));
        for follow in [&mut self.grown, &mut self.told, &mut self.back, &mut self.lower, &mut self.down, &mut self.panel] {
            follow.step(tick.dt);
            is_moving |= follow.is_moving();
        }
        let is_done = flooded > 0.7 && self.hand.is_free() || self.offers.is_empty();
        let has_title = self.has_ground() && self.over.is_none();
        Said {
            title: if has_title { self.first_words().0 } else { Vec::new() },
            line: "".into(),
            face: self.face(),
            change: None,
            catches: false,
            bend: Bend::default(),
            pace: 1.0,
            button: is_done.then(|| "Open Freshcoat".into()),
            top: 0.0,
            is_moving,
        }
    }

    fn arrive(&self, before: &Face, done: f32) -> Option<Shot> {
        let has_wall = self.picked.is_none() && !self.offers.is_empty();
        let passage = Passage { to: Face::Black, way: Way::Melt, done: (done / CLEARS).min(1.0), at: [0.5; 2] };
        has_wall.then(|| Shot { passage: Some(passage), ..Shot::of(before.clone()) })
    }

    fn beside(&mut self, _: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (own, shown) = (cx.weak_entity(), self.back.at());
        let button = press("undo", "Undo").on_click(move |_, cx| _ = own.update(cx, |own, cx| own.undo(cx)));
        (shown > 0.0).then(|| div().opacity(shown).child(button).into_any_element())
    }

    fn first_words(&self) -> (Vec<SharedString>, SharedString) {
        let title = match (self.picked.is_some(), self.offers.is_empty(), self.has_something) {
            (true, ..) => ["It\u{2019}s on your", "desktop now"],
            (_, true, _) => ["Now it\u{2019}s", "your turn"],
            (.., true) => ["Pick one", "or keep it"],
            _ => ["Pick one", "to start"],
        };
        (title.map(Into::into).to_vec(), "".into())
    }

    fn note(&self) -> Option<SharedString> {
        self.note.clone().filter(|_| self.has_ground() && self.over.is_none())
    }

    /// The words lie on one picture or on black, never on two.
    fn strips(&self) -> Vec<(f32, f32)> {
        vec![(0.0, 1.0)]
    }

    fn point(&mut self, at: Option<Point<Pixels>>, cx: &mut Context<Self>) {
        self.pointer = at;
        cx.notify();
    }
}
