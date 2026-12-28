use std::{collections::HashMap, rc::Rc};

use freshcoat_kit::{CollectionID, PictureID, Rect, Showing, Size};
use freshcoat_model::{Like, Navigator, Origin, Route, WallpaperModel};
use freshcoat_ui::look;
use gpui::{AnyElement, App, Context, Entity, EventEmitter, FocusHandle, Subscription, Window};

use crate::{
    bar::Bar,
    choosing::Choosing,
    cover::CoverState,
    hand::Hand,
    hung::{Hung, near},
    look::LookView,
    memory::Memory,
    menus::Desk,
    moving::Crowd,
    naming::Naming,
    selection::{Key, PictureSelection},
    shelf::{Filter, Piece, Shelf},
    sorting::Sorting,
    tile::TileState,
};

/// How collections look: with a large picture and a strip on Home, flat with the words under them in the Library.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    Home,
    Library,
}

/// What the page around a wall has to know.
#[derive(Clone, Debug, PartialEq)]
pub enum Did {
    /// A click on something.
    Pick(Showing),
    /// A collection was made or copied and is waiting to come into view (`Memory::target`).
    Made(CollectionID),
    /// Something was put on the desktop from here.
    PutOn(Showing),
}

/// Where a wall is in this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sight {
    /// The wall's own corner in the window.
    pub at: (f64, f64),
    pub window: Size,
    /// How much of the window's top is under something: a piece there can't be seen.
    pub covered: f64,
}

/// Collections and pictures with everything one can do with them. Home and the Library each have one: the page says what hangs
/// where, the wall draws it and does the rest. It isn't a view of its own, so the page observes it.
pub struct Wall {
    pub model: Entity<WallpaperModel>,
    pub(crate) navigator: Entity<Navigator>,
    pub(crate) face: Face,
    /// The page's own keys. They go back there after a name was typed.
    pub(crate) focus: FocusHandle,
    pub memory: Memory,
    pub shelf: Shelf,
    pub(crate) hung: Rc<Hung>,
    pub(crate) sight: Sight,
    crowd: Crowd<Showing, Piece>,
    /// What hung in the frame before.
    before: Option<Rc<Hung>>,
    pub(crate) covers: HashMap<CollectionID, CoverState>,
    pub(crate) tiles: HashMap<PictureID, TileState>,
    /// What the page shows on top has a ring.
    pub picked: Option<Showing>,
    pub(crate) naming: Option<Naming>,
    pub(crate) look: Option<LookView>,
    /// Where the large picture comes from when it isn't its tile.
    pub(crate) look_from: Option<(PictureID, Rect)>,
    pub(crate) bar: Bar,
    pub(crate) choosing: Choosing,
    pub(crate) hand: Hand,
    pub(crate) sorting: Option<Sorting>,
    /// It was let go there and is on its way to its place.
    pub(crate) landing: Option<(Showing, Rect)>,
    on_top: Option<Showing>,
    /// Makes the pictures an empty collection offers the same every time. For photographs.
    pub(crate) seed: Option<u64>,
    _heard: Subscription,
}

impl EventEmitter<Did> for Wall {}

impl Wall {
    pub fn new(
        face: Face,
        model: &Entity<WallpaperModel>,
        navigator: &Entity<Navigator>,
        focus: &FocusHandle,
        cx: &mut Context<Self>,
    ) -> Self {
        let heard = cx.observe(model, |own, _, cx| own.reshelve(cx));
        Self {
            model: model.clone(),
            navigator: navigator.clone(),
            face,
            focus: focus.clone(),
            memory: Memory::default(),
            shelf: Shelf::of(model.read(cx)),
            hung: Rc::default(),
            sight: Sight::default(),
            crowd: Crowd::default(),
            before: None,
            covers: HashMap::new(),
            tiles: HashMap::new(),
            picked: None,
            naming: None,
            look: None,
            look_from: None,
            bar: Bar::default(),
            choosing: Choosing::default(),
            hand: Hand::default(),
            sorting: None,
            landing: None,
            on_top: None,
            seed: None,
            _heard: heard,
        }
    }

    /// The pictures an empty place offers are the same every time.
    #[doc(hidden)]
    pub fn seed(&mut self, seed: u64) {
        self.seed = Some(seed);
    }

    fn reshelve(&mut self, cx: &mut Context<Self>) {
        self.shelf = Shelf::of(self.model.read(cx));
        self.memory.drop_missing(self.model.read(cx));
        cx.notify();
    }

    // Hanging ---------------------------------------------------------------------------------------------------------

    pub fn hung(&self) -> &Rc<Hung> {
        &self.hung
    }

    pub fn sight(&self) -> Sight {
        self.sight
    }

    /// The page shows this from now on.
    pub fn hang(&mut self, hung: Rc<Hung>) {
        self.memory.set_order(hung.order());
        self.hung = hung;
    }

    /// Everything is that much further down without having moved: the page scrolled by as much in the same frame.
    pub fn shift(&mut self, down: f64) {
        self.crowd.shift(down);
    }

    /// Those near what is on screen, to go into a box at the wall's corner.
    pub fn pieces(&mut self, sight: Sight, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.sight = sight;
        self.follow_name(window, cx);
        self.let_go(window, cx);
        let hung = self.follow_sorting(window, cx);
        let moves = self.before.as_ref().is_some_and(|before| !Rc::ptr_eq(before, &hung) && before.keys != hung.keys);
        self.before = Some(hung.clone());
        let (from, to) = near(-sight.at.1, sight.window.height - sight.at.1);
        let sorted = self.sorting.as_ref().map(|sorting| Showing::Collection(sorting.id.clone()));
        let stays = |key: &Showing| self.memory.renaming.as_ref() == Some(key) || sorted.as_ref() == Some(key);
        let close: Vec<_> = hung
            .pieces
            .iter()
            .zip(&hung.keys)
            .map(|((piece, place), key)| (key.clone(), *place, piece.clone()))
            .filter(|(key, place, _)| (place.max_y() >= from && place.min_y() <= to) || stays(key))
            .collect();
        let landing = self.landing.take();
        if let Some((key, from)) = &landing {
            self.crowd.from(key, *from);
            self.with_landed(key);
        }
        let mut seen = self.crowd.follow(close, moves, window);
        // What just came from the hand lies on top.
        if let Some((key, _)) = landing {
            self.on_top = Some(key);
        }
        if let Some(at) = self.on_top.as_ref().and_then(|top| seen.iter().position(|one| one.key == *top)) {
            let top = seen.remove(at);
            seen.push(top);
        }
        self.covers.retain(|id, _| seen.iter().any(|one| matches!(&one.key, Showing::Collection(other) if other == id)));
        self.tiles
            .retain(|id, tile| !tile.is_resting() || seen.iter().any(|one| matches!(&one.key, Showing::Picture(other) if other == id)));
        let mut parts: Vec<AnyElement> = self.sorting.is_some().then(|| Self::ground(cx)).into_iter().collect();
        parts.extend(seen.into_iter().map(|one| match one.data.clone() {
            Piece::Collection(cover) => self.render_cover(one, cover, window, cx),
            Piece::Picture(item) => self.render_tile(one, item, window, cx),
        }));
        // With a large picture open it flies over that.
        if self.look.is_none() {
            parts.extend(self.flight(window, cx));
        }
        parts
    }

    /// Where something hangs in the window, when it can be seen.
    pub fn place_in_window(&self, of: &Showing) -> Option<Rect> {
        let place = self.hung.place(of)?;
        let place = Rect { x: place.x + self.sight.at.0, y: place.y + self.sight.at.1, ..place };
        (place.max_y() > self.sight.covered && place.min_y() < self.sight.window.height).then_some(place)
    }

    pub fn desk(&self, cx: &Context<Self>) -> Desk {
        Desk { wall: cx.weak_entity(), model: self.model.clone() }
    }

    // What the controls and menus do ----------------------------------------------------------------------------------

    /// The keys of a wall: moving around and closing a large picture, choosing and deleting. False: the page may have it.
    pub fn press(&mut self, key: Key, is_repeat: bool, cx: &mut Context<Self>) -> bool {
        // A hand that holds something means that with Escape, and nothing with the other keys.
        if !self.hand.ids.is_empty() && cx.has_active_drag() || self.sorting.is_some() {
            self.hand.lets_go |= key == Key::Escape;
            cx.notify();
            return true;
        }
        let model = self.model.clone();
        let took = self.memory.press(key, is_repeat, &model, cx);
        if took {
            cx.notify();
        }
        took
    }

    pub fn set_filter(&mut self, filter: Filter, cx: &mut Context<Self>) {
        if self.memory.filter != filter {
            self.memory.filter = filter;
            cx.notify();
        }
    }

    pub fn put_on(&mut self, showing: &Showing, on: Option<&str>, cx: &mut Context<Self>) {
        self.memory.selection.clear();
        if self.model.update(cx, |model, cx| model.put_on(showing.clone(), on, cx)) {
            cx.emit(Did::PutOn(showing.clone()));
        }
        cx.notify();
    }

    pub fn make_collection(&mut self, ids: Vec<PictureID>, cx: &mut Context<Self>) {
        let model = self.model.clone();
        if let Some(made) = self.memory.make_collection(ids, &model, cx) {
            cx.emit(Did::Made(made));
        }
        cx.notify();
    }

    pub fn duplicate(&mut self, id: &str, cx: &mut Context<Self>) {
        let model = self.model.clone();
        if let Some(made) = self.memory.duplicate(id, &model, cx) {
            cx.emit(Did::Made(made));
        }
        cx.notify();
    }

    pub fn choose(&mut self, change: impl FnOnce(&mut PictureSelection), cx: &mut Context<Self>) {
        change(&mut self.memory.selection);
        cx.notify();
    }

    pub fn delete_chosen(&mut self, cx: &mut Context<Self>) {
        let model = self.model.clone();
        self.memory.delete_selection(&model, cx);
        cx.notify();
    }

    pub fn try_on(&mut self, id: &str, window: &mut Window, cx: &mut App) {
        if let Some(this) = self.memory.to_try(id, self.model.read(cx)) {
            freshcoat_model::try_on(this, &self.model, window, cx);
        }
    }

    pub fn open_studio(&mut self, id: &str, cx: &mut Context<Self>) {
        self.model.update(cx, |model, _| model.draft_of(id, None));
        self.navigator.update(cx, |navigator, cx| navigator.open(Route::Studio, cx));
    }

    /// The collection's page grows out of its large picture, when that can be seen.
    pub fn open_collection(&mut self, id: &str, cx: &mut Context<Self>) {
        let place = self.place_in_window(&Showing::Collection(id.to_owned())).filter(|_| self.look.is_none());
        let picture = self.covers.get(id).map(CoverState::picture_in);
        let place = place.zip(picture).map(|(place, inside)| Rect { x: place.x + inside.x, y: place.y + inside.y, ..inside });
        self.open_from(id, place, crate::cover::radius(self.face), cx);
    }

    /// New pictures that take after one of these.
    pub fn open_styles(&mut self, like: &Like, cx: &mut Context<Self>) {
        self.navigator.update(cx, |navigator, cx| navigator.open(Route::Styles(like.clone()), cx));
    }

    /// The same out of a picture that is somewhere else in the window.
    pub fn open_from(&mut self, id: &str, place: Option<Rect>, radius: f32, cx: &mut Context<Self>) {
        let model = self.model.read(cx);
        let recipe = model.collection(id).and_then(|collection| model.recipe(&model.slot_now(collection)?));
        let out_of = place.zip(recipe).map(|(place, recipe)| Origin { place, radius, recipe });
        let route = Route::Collection(id.to_owned());
        self.navigator.update(cx, |navigator, cx| navigator.open_out_of(route, out_of, cx));
    }

    // The large picture -----------------------------------------------------------------------------------------------

    pub fn open_look(&mut self, id: &str, rename: bool, cx: &mut Context<Self>) {
        self.look_from = None;
        self.memory.open(id, rename);
        cx.notify();
    }

    /// It grows out of another place in the window than its tile, and back into it.
    pub fn open_look_from(&mut self, id: &str, place: Rect, cx: &mut Context<Self>) {
        self.look_from = Some((id.to_owned(), place));
        self.memory.open(id, false);
        cx.notify();
    }

    pub fn is_look_open(&self) -> bool {
        self.memory.look().is_some() && self.memory.is_look_open
    }

    /// Whether nothing of the page can be seen behind a large picture.
    pub fn is_covered(&self) -> bool {
        self.look.as_ref().is_some_and(LookView::covers)
    }

    pub(crate) fn step_look(&mut self, by: isize, cx: &mut Context<Self>) {
        self.memory.step(by);
        cx.notify();
    }

    pub(crate) fn close_look(&mut self, cx: &mut Context<Self>) {
        self.memory.close();
        cx.notify();
    }

    pub(crate) fn rename_look(&mut self, cx: &mut Context<Self>) {
        self.memory.is_renaming_look = true;
        cx.notify();
    }

    pub(crate) fn delete_look(&mut self, cx: &mut Context<Self>) {
        let model = self.model.clone();
        self.memory.delete_look(&model, cx);
        cx.notify();
    }

    /// Where the large picture goes back to: its tile, or where it was opened from.
    pub(crate) fn home_of_look(&self, id: &str) -> Option<(Rect, f32)> {
        let from = self.look_from.as_ref().filter(|(other, _)| other == id).map(|(_, place)| *place);
        let tile = || self.place_in_window(&Showing::Picture(id.to_owned()));
        from.or_else(tile).map(|place| (place, look::TILE_RADIUS))
    }

    /// How much of the window's foot belongs to the wall, for the notices.
    pub fn notice_inset(&self, window: Size) -> f32 {
        if self.is_look_open() {
            crate::look::notice_inset(window)
        } else if self.memory.selection.is_empty() {
            0.0
        } else {
            crate::bar::REACH
        }
    }
}
