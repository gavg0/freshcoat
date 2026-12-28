//! Files from outside: says what is in them before anything is added. And asks about the shapes that came with them.

mod covers;
pub mod files;
mod trust;
mod view;

use std::{path::PathBuf, rc::Rc, sync::Arc, time::Duration};

use async_channel::Sender;
use freshcoat_kit::{Own, Showing};
use freshcoat_model::{Arrived, Route, Section, WallpaperModel};
use freshcoat_ui::{FADE, Presence};
use gpui::{Context, Entity, EventEmitter, FocusHandle, Focusable, RenderImage, Task};

use covers::{Covers, Place};
use files::{Brought, Came, Thing, add_all, look_into};
use trust::Question;

pub enum SheetDid {
    Closed,
    Open(Route),
    /// It is there again with something else, and wants the keys.
    Asks,
}

pub struct ImportSheet {
    model: Entity<WallpaperModel>,
    files: Rc<Vec<Brought>>,
    /// Came while the ones before were being added. They are asked about next.
    later: Vec<Brought>,
    /// How many times files are being looked into.
    reading: usize,
    adding: bool,
    /// And then put on.
    sets: bool,
    /// Shapes to ask about once the files are done.
    asks: Vec<Own>,
    /// In place of the files.
    question: Option<Question>,
    covers: Covers,
    shown: Presence,
    focus: FocusHandle,
    leaving: Option<Task<()>>,
}

impl EventEmitter<SheetDid> for ImportSheet {}

impl Focusable for ImportSheet {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl ImportSheet {
    pub fn new(model: Entity<WallpaperModel>, cx: &mut Context<Self>) -> Self {
        Covers::let_go(&cx.entity(), |own: &mut Self| &mut own.covers, cx);
        Self {
            model,
            files: Rc::default(),
            later: Vec::new(),
            reading: 0,
            adding: false,
            sets: false,
            asks: Vec::new(),
            question: None,
            covers: Covers::default(),
            shown: Presence::entering(FADE),
            focus: cx.focus_handle(),
            leaving: None,
        }
    }

    /// Still a question on screen, not one that is going away.
    pub fn is_asking(&self) -> bool {
        self.shown.is_shown()
    }

    /// These came too. They join the ones that wait for an answer.
    pub fn more(&mut self, files: Vec<PathBuf>, cx: &mut Context<Self>) {
        if self.leaving.take().is_some() {
            (self.files, self.question) = (Rc::default(), None);
        }
        self.shown.show(true);
        self.reading += 1;
        let folder = self.model.read(cx).folder.clone();
        let read = cx.background_executor().spawn(async move { look_into(files, &folder) });
        cx.spawn(async move |this, cx| {
            let new = read.await;
            this.update(cx, |own, cx| {
                own.reading -= 1;
                own.draw(&new, cx);
                own.take(new);
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Shows what is in them as soon as it is drawn. Nobody has to wait for that.
    fn draw(&self, new: &[Brought], cx: &mut Context<Self>) {
        let of = |brought: &Brought| Some((brought.file.clone(), brought.inside.as_ref().ok()?.things.clone()));
        let files: Vec<(PathBuf, Vec<Thing>)> = new.iter().filter_map(of).collect();
        let cache = self.model.read(cx).cache().clone();
        self.show_covers(cx, move |tell| files.iter().for_each(|(file, things)| covers::draw(file, things, &cache, tell)));
    }

    fn show_covers(&self, cx: &mut Context<Self>, draw: impl FnOnce(&Sender<(Place, Arc<RenderImage>)>) + Send + 'static) {
        let (tell, heard) = async_channel::bounded(2);
        cx.background_executor().spawn(async move { draw(&tell) }).detach();
        cx.spawn(async move |this, cx| {
            while let Ok((place, image)) = heard.recv().await {
                let put = |own: &mut Self, cx: &mut Context<Self>| {
                    own.covers.put(place, image);
                    cx.notify();
                };
                if this.update(cx, put).is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    fn take(&mut self, new: Vec<Brought>) {
        let list = if self.adding || self.question.is_some() { &mut self.later } else { Rc::make_mut(&mut self.files) };
        // Opened twice, it is still one file.
        list.retain(|old| new.iter().all(|new| new.file != old.file));
        list.extend(new);
    }

    fn can_add(&self) -> bool {
        !self.adding && self.files.iter().any(|brought| brought.news().is_some())
    }

    fn is_nothing(&self) -> bool {
        self.reading == 0 && !self.adding && !self.can_add()
    }

    fn leave(&mut self, cx: &mut Context<Self>) {
        self.shown.show(false);
        cx.notify();
        self.leaving = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(220)).await;
            this.update(cx, |own, cx| own.next(cx)).ok();
        }));
    }

    /// The card is gone. What still waits for an answer comes on the next one: files first, then shapes.
    fn next(&mut self, cx: &mut Context<Self>) {
        self.leaving = None;
        (self.files, self.question) = (Rc::new(std::mem::take(&mut self.later)), None);
        if self.files.is_empty() {
            let asks = std::mem::take(&mut self.asks);
            match Question::new(&asks, self.model.read(cx)) {
                Some(question) => self.turn_to_question(question, cx),
                None => return cx.emit(SheetDid::Closed),
            }
        }
        self.shown.show(true);
        cx.emit(SheetDid::Asks);
        cx.notify();
    }

    /// Those that wait for an answer.
    pub fn files(&self) -> &[Brought] {
        &self.files
    }

    /// The one thing somebody was sent: that is shown large.
    fn only(&self) -> Option<(&Brought, &Thing)> {
        let [brought] = &self.files[..] else { return None };
        let [thing] = &brought.inside.as_ref().ok()?.things[..] else { return None };
        Some((brought, thing))
    }

    /// Adds it and puts it on. Only for one collection or one picture: of several nobody could say which.
    pub fn add_and_set(&mut self, cx: &mut Context<Self>) {
        self.sets = self.can_add() && self.can_set();
        self.add(cx);
    }

    fn can_set(&self) -> bool {
        self.only().and_then(|(brought, _)| brought.news()).is_some_and(|inside| inside.collections.len() == 1 || inside.pictures == 1)
    }

    pub fn add(&mut self, cx: &mut Context<Self>) {
        if !self.can_add() {
            return;
        }
        self.adding = true;
        let files: Vec<PathBuf> =
            self.files.iter().filter(|brought| brought.news().is_some()).map(|brought| brought.file.clone()).collect();
        let model = self.model.clone();
        // On its own: the window can go meanwhile.
        cx.spawn(async move |this, cx| {
            let came = add_all(files, &model, cx).await;
            this.update(cx, |own, cx| own.added(&came, cx)).ok();
        })
        .detach();
        cx.notify();
    }

    /// Goes to what is new.
    fn added(&mut self, came: &Came, cx: &mut Context<Self>) {
        self.adding = false;
        self.asks.extend(&came.shapes);
        let sets = std::mem::take(&mut self.sets);
        let showing = match (&came.collections[..], &came.pictures[..]) {
            ([own], _) => Some(Showing::Collection(own.clone())),
            ([], [own]) => Some(Showing::Picture(own.clone())),
            _ => None,
        };
        match &came.collections[..] {
            [] if came.pictures.is_empty() => {}
            [] => self.model.update(cx, |_, cx| cx.emit(Arrived::Pictures(came.pictures.clone()))),
            [one] => cx.emit(SheetDid::Open(Route::Collection(one.clone()))),
            _ => cx.emit(SheetDid::Open(Route::Library(Section::Collections))),
        }
        if let Some(showing) = showing.filter(|_| sets) {
            self.model.update(cx, |model, cx| {
                let on = model.home_display();
                model.put_on(showing, on.as_deref(), cx);
            });
        }
        if self.later.is_empty() && self.reading == 0 {
            return self.leave(cx);
        }
        self.files = Rc::new(std::mem::take(&mut self.later));
        cx.notify();
    }

    /// Everything in them is here already, and there.
    fn known(&self) -> Option<Route> {
        let known = |brought: &Brought| brought.inside.as_ref().ok()?.known.clone();
        let mut all: Vec<Route> = self.files.iter().map(known).collect::<Option<_>>()?;
        all.dedup();
        let last = all.pop()?;
        Some(if all.is_empty() { last } else { Route::Library(Section::Collections) })
    }

    fn show_known(&mut self, cx: &mut Context<Self>) {
        if let Some(route) = self.known() {
            cx.emit(SheetDid::Open(route));
            self.leave(cx);
        }
    }

    pub fn title(&self) -> String {
        if let Some(question) = &self.question {
            question.title()
        } else if self.files.is_empty() {
            "Reading…".to_owned()
        } else if let Some((_, thing)) = self.only() {
            thing.name.clone()
        } else if self.files.iter().any(|brought| brought.news().is_some()) {
            "Add to your library?".to_owned()
        } else if self.known().is_some() {
            "Already in your library".to_owned()
        } else {
            "Nothing to add".to_owned()
        }
    }
}
