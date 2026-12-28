//! The page: what it remembers, and the order everything is drawn in.

use std::{collections::HashMap, rc::Rc, time::Duration};

use freshcoat_kit::{CollectionID, Mode, PictureID, Recipe, SunLight, WallpaperCollection};
use freshcoat_model::{LiveView, Navigator, RingItem, Waiting, WallpaperModel, Wash, page_frame};
use freshcoat_ui::{FADE, Follow, Presence, SNAPPY, button, clip, page, panel, poster, sans};
use gpui::{
    AnyElement, AppContext, Context, Entity, ExternalPaths, FocusHandle, InteractiveElement, IntoElement, ParentElement, Render, Styled,
    Task, Window, div, prelude::FluentBuilder, px,
};

use crate::{
    chosen::Chosen,
    day::DayStarts,
    edge::Edge,
    frame::{Frame, INSET, RADIUS},
    hand::{Hold, Lift},
    library::Library,
    moving::Moving,
    naming::Naming,
    now_button::NowButtons,
    place::{Find, PlacePanel, ask_apple},
    pointing::Pointing,
    rhythm::Rhythm,
    row::Row,
    sheet::Sheet,
    spare::Spare,
    stay::Stays,
    sun::Track,
    tiles::Tiles,
};

/// How bright the picture is behind the panel, out of focus.
const BEHIND: f32 = 1.15;
/// How much higher a notice stands over the hint for files, and over the time of a handle.
const FILES: f32 = 54.0;
const BUBBLE: f32 = 88.0;

/// An open collection.
pub struct StagePage {
    pub(crate) model: Entity<WallpaperModel>,
    pub(crate) navigator: Entity<Navigator>,
    pub(crate) id: CollectionID,
    pub(crate) focus: FocusHandle,
    pub(crate) live: Entity<LiveView>,
    /// How much of the window the picture has. Nothing to show, and the wash comes through.
    lit: Presence,
    pub(crate) tiles: Tiles,
    pub(crate) track: Track,
    pub(crate) library: Library,
    /// 0 is the row of pictures, 1 the day.
    sunny: Follow,
    /// The big picture, for the scrim: 0 is dark, 1 is bright.
    pub(crate) bright: Follow,
    pub(crate) moving: Moving,
    pub(crate) title_ends: Follow,
    /// What the panel stands before. It stays while the picture fades out.
    behind: Option<Recipe>,
    /// Notices make room for what comes up at their place.
    notice: Follow,
    pub(crate) rhythm: Rhythm,

    /// What the mouse has in its hand.
    pub(crate) hold: Option<Hold>,
    pub(crate) lift: Option<Lift>,
    /// Where it would land among the pictures, or in which light.
    pub(crate) gap: Option<usize>,
    pub(crate) drop_light: Option<SunLight>,
    /// Files from Finder are over the window.
    pub(crate) files: Option<gpui::Point<gpui::Pixels>>,
    pub(crate) files_shown: Presence,

    /// The picture or the light the window shows while the mouse rests on it.
    pub(crate) pointed: Option<PictureID>,
    pub(crate) pointed_light: Option<SunLight>,
    pub(crate) pointing: Pointing,
    /// The one a click keeps there.
    pub(crate) pinned: Option<PictureID>,
    pub(crate) light: Option<SunLight>,
    /// Several of the row, to take out or to move together.
    pub(crate) chosen: Chosen,
    pub(crate) now_buttons: NowButtons,
    pub(crate) edge: Edge,
    pub(crate) spare: Spare,

    /// Shows what waits as if macOS were dark and the switch were on.
    pub(crate) asks_dark: bool,
    pub(crate) dark: crate::dark_switch::State,

    pub(crate) naming: Option<Naming>,
    pub(crate) place: Option<(Entity<PlacePanel>, Presence)>,
    pub(crate) find: Find,
    /// Instead of Apple's address, for the lab.
    pub(crate) loads_from: Option<String>,
    /// Where the button with the city lies.
    pub(crate) place_button: Rc<std::cell::Cell<gpui::Bounds<gpui::Pixels>>>,
    scene: Option<Rc<Scene>>,
    ahead: Ahead,
}

/// The lights of the day are drawn before the pointer gets to them.
#[derive(Default)]
struct Ahead {
    size: Option<gpui::Size<gpui::Pixels>>,
    drawing: HashMap<SunLight, (freshcoat_kit::Recipe, Task<bool>)>,
}

/// What one frame is drawn from. The hand asks the last one.
#[derive(Clone)]
pub(crate) struct Scene {
    pub frame: Frame,
    /// With every picture it can show.
    pub all: WallpaperCollection,
    pub waiting: Waiting,
    pub day: DayStarts,
    pub is_running: bool,
    /// What stays although the rhythm would go on.
    pub stays: Option<Stays>,
    /// The row unfolded, and how far it is.
    pub sheet: Sheet,
    pub unfolded: f32,
    /// The pictures no light uses.
    pub spares: Vec<PictureID>,
}

impl Scene {
    pub fn is_sun(&self) -> bool {
        self.all.mode == Mode::Sun
    }

    pub fn is_empty(&self) -> bool {
        if self.is_sun() { self.all.sun_picture().is_none() } else { self.all.pictures.is_empty() }
    }
}

impl StagePage {
    pub fn new(
        model: Entity<WallpaperModel>,
        navigator: Entity<Navigator>,
        id: CollectionID,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&model, |own, _, cx| own.model_changed(cx)).detach();
        // It grew out of a tile, which stays until the page has the same picture.
        let grows = navigator.read(cx).pages().last().is_some_and(|page| page.out_of.is_some());
        let live = cx.new(|cx| {
            let mut live = LiveView::for_library(&model, cx);
            live.is_awaited = grows;
            live
        });
        cx.observe(&live, |own, live, cx| {
            if live.read(cx).is_there() {
                own.navigator.update(cx, |navigator, cx| navigator.picture_is_there(cx));
            }
            cx.notify();
        })
        .detach();
        cx.observe(&navigator, |own, _, cx| own.page_turned(cx)).detach();
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let read = model.read(cx);
        let stored = read.collection(&id).map(|stored| read.usable(stored));
        let is_sun = stored.as_ref().is_some_and(|stored| stored.mode == Mode::Sun);
        let is_empty = stored.as_ref().is_some_and(|stored| stored.pictures.is_empty());
        let mut own = Self {
            model,
            navigator,
            id,
            focus,
            live,
            lit: Presence::new(!is_empty, FADE),
            tiles: Tiles::default(),
            track: Track::default(),
            library: Library::new(is_empty),
            sunny: Follow::new(f32::from(is_sun), SNAPPY),
            bright: Follow::new(0.0, freshcoat_ui::Motion::Ease(0.35)),
            moving: Moving::default(),
            title_ends: Follow::new(0.0, SNAPPY),
            behind: None,
            notice: Follow::new(0.0, SNAPPY),
            rhythm: Rhythm::default(),
            hold: None,
            lift: None,
            gap: None,
            drop_light: None,
            files: None,
            files_shown: Presence::new(false, FADE),
            pointed: None,
            pointed_light: None,
            pointing: Pointing::default(),
            pinned: None,
            light: None,
            chosen: Chosen::default(),
            now_buttons: NowButtons::default(),
            edge: Edge::default(),
            spare: Spare::default(),
            asks_dark: false,
            dark: crate::dark_switch::State::default(),
            naming: None,
            place: None,
            find: ask_apple(),
            loads_from: None,
            place_button: Rc::default(),
            scene: None,
            ahead: Ahead::default(),
        };
        if is_empty {
            own.library.look(&own.model.clone(), cx);
        }
        own
    }

    /// Who answers when a city is looked for. The lab has its own, so it asks nobody.
    pub fn find_with(&mut self, find: Find) {
        self.find = find;
    }

    /// Where macOS's wallpapers are downloaded from instead of Apple. The lab sets it, so a click there asks nobody.
    pub fn load_from(&mut self, url: impl Into<String>) {
        self.loads_from = Some(url.into());
    }

    pub(crate) fn scene(&self) -> Option<Rc<Scene>> {
        self.scene.clone()
    }

    pub(crate) fn stored(&self, cx: &gpui::App) -> Option<WallpaperCollection> {
        self.model.read(cx).collection(&self.id).cloned()
    }

    /// Forgets what is gone, and opens the library when the last picture went.
    fn model_changed(&mut self, cx: &mut Context<Self>) {
        let model = self.model.clone();
        // Closed, not only covered: it doesn't play when the window comes back.
        if !model.read(cx).has_open_page() {
            self.stand_still(cx);
        }
        let read = model.read(cx);
        if let Some(stored) = read.collection(&self.id) {
            let all = read.usable(stored);
            let is_in = |id: &PictureID| all.pictures.contains(id);
            self.pinned = self.pinned.take().filter(is_in);
            self.pointed = self.pointed.take().filter(is_in);
            self.chosen.keep(&all.pictures);
            self.library.follow(read);
            let was_empty = self.scene.as_ref().is_some_and(|scene| scene.all.pictures.is_empty());
            if all.pictures.is_empty() && !was_empty && self.scene.is_some() {
                self.library.open.show(true);
                self.library.look(&model, cx);
            }
            let was = self.scene.as_ref().map(|scene| scene.all.mode);
            if was.is_some_and(|was| was != all.mode) {
                (self.pinned, self.light) = (None, None);
                self.point(None);
                self.chosen.clear();
                self.track.pointer = None;
                self.cancel_hold(cx);
            }
        }
        cx.notify();
    }

    fn look_at(&mut self, stored: &WallpaperCollection, window: &mut Window, cx: &mut Context<Self>) -> Rc<Scene> {
        let model = self.model.read(cx);
        let size = window.viewport_size();
        let all = model.usable(stored);
        let is_sun = all.mode == Mode::Sun;
        self.sunny.to(f32::from(is_sun));
        let sunny = self.sunny.now(window).max(0.0);
        let mut frame = Frame::new(f32::from(size.width), f32::from(size.height), sunny, self.library.open.now(window));
        let sheet = Sheet::new(&frame, all.pictures.len());
        if is_sun || Row::new(all.pictures.len(), frame.room(), frame.tile).length() <= frame.room() + 1.0 {
            self.tiles.sheet.show(false);
        }
        let unfolded = self.tiles.sheet.now(window).max(0.0);
        let spares = if is_sun { crate::spare::unused(&all) } else { Vec::new() };
        frame.rise = sheet.rise * unfolded;
        frame.under = self.spare.under(spares.len(), !self.library.open.is_shown(), window);
        let scene = Rc::new(Scene {
            frame,
            sheet,
            unfolded,
            spares,
            stays: Stays::of(&all, model),
            waiting: model.waiting(stored, self.asks_dark),
            day: DayStarts::new(model.schedule(), model.now()),
            is_running: model.shown(stored).is_some(),
            all,
        });
        self.scene = Some(scene.clone());
        scene
    }

    /// Nothing is explained while the library is open or something asks for a name or a city, or without a picture.
    pub(crate) fn is_calm(&self, scene: &Scene) -> bool {
        !scene.is_empty() && !self.library.open.is_shown() && self.naming.is_none() && self.place.is_none()
    }

    /// What the window shows now, sharp and faded over.
    fn show(&mut self, scene: &Scene, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let slot = self.on_stage(scene, cx);
        let recipe = slot.as_ref().and_then(|slot| self.model.read(cx).recipe(slot));
        self.lit.show(recipe.is_some());
        if let Some(recipe) = recipe {
            if self.live.read(cx).recipe() != Some(&recipe) {
                self.stand_still(cx);
                self.live.update(cx, |live, cx| live.show(&recipe, true, cx));
            }
            self.behind = Some(recipe);
        } else {
            self.stand_still(cx);
        }
        self.draw_ahead(scene, window, cx);
        let much = self.lit.now(window);
        div().absolute().inset_0().opacity(much).when(much > 0.0, |el| el.child(self.live.clone())).into_any_element()
    }

    fn draw_ahead(&mut self, scene: &Scene, window: &mut Window, cx: &mut Context<Self>) {
        let size = window.viewport_size();
        // Not before the picture that is seen is there, and not while the window changes its size.
        if !scene.is_sun() || !self.live.read(cx).is_sharp() {
            return;
        }
        if self.ahead.size != Some(size) {
            self.ahead = Ahead { size: Some(size), ..Ahead::default() };
        }
        for light in SunLight::ALL {
            let model = self.model.read(cx);
            let Some(recipe) = scene.all.sun_slot(light).and_then(|slot| model.recipe(&slot)) else { continue };
            if self.ahead.drawing.get(&light).is_none_or(|(known, _)| *known != recipe) {
                let drawing = freshcoat_model::drawn(&self.model, &recipe, freshcoat_model::Detail::Window, size, window, cx);
                self.ahead.drawing.insert(light, (recipe, drawing));
            }
        }
    }

    fn panel(&mut self, scene: &Rc<Scene>, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let frame = scene.frame;
        let shelf = self.shelf(scene, window, cx);
        let first = self.first_row(scene, window, cx);
        let is_there = |much: f32| much > 0.001;
        let row = is_there(1.0 - frame.sunny)
            .then(|| div().absolute().inset_0().opacity((1.0 - frame.sunny * 1.6).clamp(0.0, 1.0)).child(self.row(scene, window, cx)));
        let day = is_there(frame.sunny)
            .then(|| div().absolute().inset_0().opacity(((frame.sunny - 0.4) * 1.67).clamp(0.0, 1.0)).child(self.day(scene, window, cx)));
        let lit = self.lit.now(window);
        let behind = self.behind.clone().filter(|_| lit > 0.0).map(|recipe| {
            let room = div().absolute().left(px(-INSET)).top(px(-frame.top())).w(px(frame.wide)).h(px(frame.high));
            let wash = room.child(Wash::new("behind-panel", &self.model, Some(recipe)).light(BEHIND));
            div().absolute().inset_0().opacity(lit).child(clip(RADIUS, div().relative().size_full().child(wash)))
        });
        let ground = div()
            .absolute()
            .left(px(INSET))
            .right(px(INSET))
            .top(px(frame.top()))
            .bottom(px(INSET))
            .occlude()
            .on_mouse_down(gpui::MouseButton::Left, cx.listener(|own, _, window, cx| window.focus(&own.focus, cx)))
            .child(panel().strong().radius(RADIUS).size_full().children(behind));
        div().absolute().inset_0().child(ground).children(shelf).children(row).children(day).child(first).into_any_element()
    }

    /// Deleted, here or on another Mac, while it was open.
    fn gone(&self, cx: &mut Context<Self>) -> AnyElement {
        let back = self.navigator.read(cx).back_title(&self.model, cx).unwrap_or("Home".into());
        div()
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(22.0))
            .child(poster("Deleted", 88.0, 118.0))
            .child(sans(15.0).child("This collection isn't in the library any more. Its pictures still are."))
            .child(button("gone", format!("Back to {back}")).main().on_click(cx.listener(|own, _, _, cx| {
                own.navigator.update(cx, |navigator, cx| navigator.back(cx));
            })))
            .into_any_element()
    }
}

impl Render for StagePage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let frame = page_frame(&self.model, &self.navigator, cx);
        let Some(stored) = self.stored(cx) else {
            let is_loaded = self.model.read(cx).is_loaded();
            return page().track_focus(&self.focus).child(if is_loaded { frame.child(self.gone(cx)) } else { frame }).into_any_element();
        };
        // After a field or a menu let go of the keys, they are the page's again.
        if window.focused(cx).is_none() && window.is_window_active() {
            window.focus(&self.focus, cx);
        }
        if self.files.is_some() && !cx.has_active_drag() {
            self.files_left(cx);
        }
        let scene = self.look_at(&stored, window, cx);
        self.settle_hand(&scene, window, cx);

        let picture = self.show(&scene, window, cx);
        let covers = self.lit.is_shown();
        let head = self.head(&scene, window, cx);
        let panel = self.panel(&scene, window, cx);
        let bubble = self.bubble(&scene, window, cx);
        let place = self.place_layer(&scene, window, cx);
        let naming = self.naming_layer(&scene, window, cx);
        let lifted = self.lifted(&scene, window, cx);
        let files = self.files_layer(&scene, window, cx);
        let (switch, set, more) = (self.dark_switch(&stored, &scene, window, cx), self.set_control(&stored, window, cx), self.more(cx));
        let is_bubble = self.track.is_bubble() && scene.is_sun();
        self.notice.to(if self.files.is_some() {
            FILES
        } else if is_bubble {
            BUBBLE
        } else {
            0.0
        });
        let room = self.notice.now(window);
        let frame = if covers { frame.wash(None) } else { frame };
        page()
            .id("stage")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .on_drag_move(cx.listener(|own, event: &gpui::DragMoveEvent<ExternalPaths>, _, cx| own.files_move(event.event.position, cx)))
            .child(
                frame
                    .notice_inset(scene.frame.over_row() + room)
                    .child(picture)
                    .child(head)
                    .child(self.hands(cx))
                    .child(panel)
                    .children(bubble)
                    .children(place)
                    .children(naming)
                    .children(lifted)
                    .children(files)
                    .action(switch)
                    .action(set)
                    .action(more),
            )
            .into_any_element()
    }
}

/// Waits a moment, then does `f`.
pub(crate) fn after(
    wait: Duration,
    cx: &mut Context<StagePage>,
    f: impl FnOnce(&mut StagePage, &mut Context<StagePage>) + 'static,
) -> Task<()> {
    cx.spawn(async move |this, cx| {
        cx.background_executor().timer(wait).await;
        this.update(cx, |own, cx| {
            f(own, cx);
            cx.notify();
        })
        .ok();
    })
}

/// The item a library picture is dragged as.
pub(crate) fn item_of(id: &PictureID) -> RingItem {
    RingItem::Picture(id.clone())
}
