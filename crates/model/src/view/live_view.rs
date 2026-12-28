mod play;

use std::{
    sync::{Arc, Weak},
    time::Duration,
};

use freshcoat_kit::{PixelSize, Recipe};
use freshcoat_render::{Drawn, LivePicture, PictureCache, Priority, RenderError};
use freshcoat_ui::{FADE, Motion};
use gpui::{
    App, Context, Entity, IntoElement, ParentElement, Pixels, Render, Styled, Subscription, Task, WeakEntity, Window, WindowId, canvas,
    div, px,
};

use super::{
    images::{Fit, Images, Layers},
    picture_view::{Detail, ground, nearby, shaped, trouble},
    playing::Playing,
    sheet::Sheet,
    turns::{Delays, Turns},
};
use crate::WallpaperModel;

/// The shape a live picture is drawn in. What doesn't fit in its place is cut off.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum LiveShape {
    /// The main display's.
    #[default]
    Display,
    /// The place's own: nothing is cut off.
    Place,
    /// Width by height.
    Of(f64),
}

/// One picture that fills its place with exactly the place's pixels and follows a hand: the Stage and the Studio. A jump to
/// another picture waits for the sharp drawing and fades over. The steps of a drag are drafts, one after the other, and
/// once the hand rests the sharp one fades in.
pub struct LiveView {
    model: Entity<WallpaperModel>,
    live: LivePicture,
    recipe: Option<Recipe>,
    /// `Recipe::stamp` when it was asked for.
    stamp: u64,
    shape: LiveShape,
    /// The caller says how many pixels.
    is_sized: bool,
    room: Option<gpui::Size<Pixels>>,
    size: PixelSize,
    fit: Fit,
    layers: Layers,
    /// How a jump fades.
    pub motion: Motion,
    /// Whether jumps are kept on disk: for pictures of the library, not for ones in the making.
    pub keeps: bool,
    /// A jump fades in as a draft already and gets sharp afterwards: for a picture you work on. `keeps` has no say then.
    pub drafts: bool,
    /// The first picture is simply there: whoever shows it waits for that.
    pub is_awaited: bool,
    /// False: whoever shows it says what went wrong, and the last picture stays meanwhile.
    pub says_problems: bool,
    turns: Turns,
    delays: Delays,
    jump: Option<Task<()>>,
    settling: Option<Task<()>>,
    problem: Option<RenderError>,
    arrivals: usize,
    is_sharp: bool,
    /// Something of the picture that was asked for last is there, or the reason why not.
    is_there: bool,
    /// What was shown when the page went out of sight. It is still there when you come back soon.
    left: Option<Weak<Sheet>>,
    /// The one it was in last.
    window: Option<WindowId>,
    plays: bool,
    /// It was told to play and can't yet: the loop of a video is still being made.
    waits: bool,
    /// The frames over the still, also while they fade out.
    playing: Option<Playing>,
    _frames: Task<()>,
}

/// Lives as long as the view is part of what the window draws.
struct InSight {
    _watch: Subscription,
}

const REST: Duration = Duration::from_millis(120);

impl LiveView {
    pub fn new(model: &Entity<WallpaperModel>, cx: &mut Context<Self>) -> Self {
        let cache = model.read(cx).cache().clone();
        let live = LivePicture::new(cache.renderer.clone(), cache.shelf.clone());
        let frames = live.frames.clone();
        let follow = cx.spawn(async move |this: WeakEntity<Self>, cx| {
            while let Ok(frame) = frames.recv().await {
                let (wish, is_sharp) = (frame.wish, frame.is_sharp);
                let Ok(is_wanted) = this.read_with(cx, |this, _| this.turns.wants(wish, is_sharp)) else { return };
                if !is_wanted {
                    continue;
                }
                let made = convert(frame.picture, cx).await.map(|image| (None, image));
                let shown = this.update(cx, |this, cx| {
                    if !this.turns.wants(wish, is_sharp) {
                        return;
                    }
                    let is_newest = this.turns.show(wish);
                    this.is_sharp = is_sharp && is_newest && made.is_ok();
                    this.delays.put(wish, is_sharp);
                    let motion = if this.drafts { this.motion } else { FADE };
                    let is_first = this.layers.is_empty();
                    this.put(made, frame.fades || is_first, motion, cx);
                });
                if shown.is_err() {
                    return;
                }
            }
        });
        cx.observe(model, |this, model, cx| {
            let arrivals = model.read(cx).photo_arrivals();
            let is_drawn_otherwise = this.recipe.as_ref().is_some_and(|recipe| recipe.stamp() != this.stamp);
            if is_drawn_otherwise || this.problem == Some(RenderError::PhotoMissing) && arrivals != this.arrivals {
                this.again(cx);
            }
            this.follow_loop(cx);
        })
        .detach();
        Self {
            model: model.clone(),
            live,
            recipe: None,
            stamp: 0,
            shape: LiveShape::Display,
            is_sized: false,
            room: None,
            size: PixelSize::new(0, 0),
            fit: Fit::default(),
            layers: Layers::new(FADE),
            motion: FADE,
            keeps: false,
            drafts: false,
            is_awaited: false,
            says_problems: true,
            turns: Turns::default(),
            delays: Delays::default(),
            jump: None,
            settling: None,
            problem: None,
            arrivals: 0,
            is_sharp: false,
            is_there: false,
            left: None,
            window: None,
            plays: false,
            waits: false,
            playing: None,
            _frames: follow,
        }
    }

    /// The Stage's: jumps take 0.35 s, and its pictures are the library's.
    pub fn for_library(model: &Entity<WallpaperModel>, cx: &mut Context<Self>) -> Self {
        Self { motion: Motion::Ease(0.35), keeps: true, ..Self::new(model, cx) }
    }

    /// The Studio's: jumps are drafts first, nothing is kept on disk, and the page says itself what went wrong.
    pub fn for_work(model: &Entity<WallpaperModel>, cx: &mut Context<Self>) -> Self {
        Self { motion: Motion::EaseOut(0.16), drafts: true, says_problems: false, ..Self::new(model, cx) }
    }

    pub fn radius(mut self, radius: f32) -> Self {
        self.fit.radius = radius;
        self
    }

    /// For corners that move with the page. Call it while the page is drawn: it doesn't ask for a frame.
    pub fn set_radius(&mut self, radius: f32) {
        self.fit.radius = radius;
    }

    pub fn set_shape(&mut self, shape: LiveShape, cx: &mut Context<Self>) {
        if shape != self.shape {
            self.shape = shape;
            self.resize(cx);
        }
    }

    /// The picture from now on. `jumps`: another picture, an undo, an effect more. False for the steps of a drag.
    pub fn show(&mut self, recipe: &Recipe, jumps: bool, cx: &mut Context<Self>) {
        if self.recipe.as_ref() == Some(recipe) {
            return;
        }
        self.take(recipe);
        self.draw(jumps, cx);
        cx.notify();
    }

    fn take(&mut self, recipe: &Recipe) {
        if self.recipe.as_ref() != Some(recipe) {
            self.recipe = Some(recipe.clone());
            (self.plays, self.waits) = (false, false);
        }
    }

    /// The same with that many pixels, also in that shape: for a place that is on its way to another size. From then on the
    /// place itself has no say in it.
    pub fn show_at(&mut self, recipe: &Recipe, size: PixelSize, jumps: bool, cx: &mut Context<Self>) {
        if self.is_sized && self.size == size && self.recipe.as_ref() == Some(recipe) {
            return;
        }
        (self.is_sized, self.size, self.settling) = (true, size, None);
        self.take(recipe);
        self.draw(jumps, cx);
        cx.notify();
    }

    pub fn recipe(&self) -> Option<&Recipe> {
        self.recipe.as_ref()
    }

    /// Whether what is shown has every pixel of its place.
    pub fn is_sharp(&self) -> bool {
        self.is_sharp
    }

    /// Whether something of the picture that was asked for last is there, or the reason why not.
    pub fn is_there(&self) -> bool {
        self.is_there
    }

    pub fn problem(&self) -> Option<&RenderError> {
        self.problem.as_ref()
    }

    /// How long each of the last steps took until the frame with its draft was painted. For measuring.
    pub fn take_delays(&mut self) -> Vec<Duration> {
        self.delays.take()
    }

    /// Tries once more after a problem.
    pub fn again(&mut self, cx: &mut Context<Self>) {
        self.problem = None;
        if self.drafts {
            self.repeat();
        } else {
            self.draw(true, cx);
        }
        cx.notify();
    }

    /// The thread draws what it was asked for last once more.
    fn repeat(&mut self) {
        self.stamp = self.recipe.as_ref().map_or(0, Recipe::stamp);
        self.live.again();
        let next = self.turns.asked() + 1;
        self.turns.ask(next);
        self.delays.ask(next);
    }

    fn aspect(&self, room: gpui::Size<Pixels>, cx: &App) -> f64 {
        match self.shape {
            LiveShape::Display => self.model.read(cx).main_display().size.aspect(),
            LiveShape::Place => f64::from(f32::from(room.width) / f32::from(room.height).max(1.0)),
            LiveShape::Of(aspect) => aspect,
        }
    }

    fn draw(&mut self, jumps: bool, cx: &mut Context<Self>) {
        let Some(recipe) = self.recipe.clone().filter(|_| self.has_size()) else { return };
        self.stamp = recipe.stamp();
        self.jump = None;
        (self.is_sharp, self.is_there) = (false, false);
        self.left = None;
        if !jumps || self.drafts {
            let wish = self.live.show(&recipe, self.size, jumps);
            self.delays.ask(wish);
            // A jump away and back to where the hand was: the thread believes it is still shown.
            if !self.turns.ask(wish) {
                self.repeat();
            }
            return;
        }
        self.turns.leave();
        let (pool, aspect, fades) = (self.model.read(cx).pool.clone(), self.size.aspect(), !self.layers.is_empty());
        if let Some(there) = Images::known(pool.cache(), &recipe, self.size, self.keeps, self.window, cx) {
            self.is_sharp = true;
            return self.put(Ok((None, there)), fades, self.motion, cx);
        }
        if !fades
            && let Some(near) = nearby(self.size.height)
                .find_map(|height| Images::known(pool.cache(), &recipe, shaped(aspect, height), true, self.window, cx))
        {
            self.put(Ok((None, near)), false, self.motion, cx);
        }
        let pending = pool.thumbnail(&recipe, self.size, self.keeps, Priority::Now);
        let key = PictureCache::key(&recipe, self.size);
        self.jump = Some(cx.spawn(async move |this, cx| {
            let made = convert(pending.get().await, cx).await.map(|image| (Some(key), image));
            this.update(cx, |this, cx| {
                this.is_sharp = made.is_ok();
                let fades = !(this.is_awaited && this.layers.is_empty());
                this.put(made, fades, this.motion, cx);
                if let Some(jump) = this.jump.take() {
                    jump.detach();
                }
            })
            .ok();
        }));
    }

    /// With its name in the cache when it comes from there.
    fn put(&mut self, made: Result<(Option<String>, Arc<Sheet>), RenderError>, fades: bool, motion: Motion, cx: &mut Context<Self>) {
        match made {
            Ok((key, image)) => {
                let image = match key {
                    Some(key) => {
                        let cache = self.model.read(cx).cache().clone();
                        Images::keep(key, image, &cache, self.keeps, cx)
                    }
                    None => {
                        Images::pass(&image, cx);
                        image
                    }
                };
                self.problem = None;
                self.is_there = true;
                self.layers.motion = motion;
                // Under the frames of a picture that moves nobody sees it come. They fade out over it.
                let is_covered = self.playing.as_ref().is_some_and(Playing::covers);
                self.layers.put(image, fades && !is_covered);
            }
            Err(RenderError::Cancelled) => return,
            Err(problem) => {
                self.arrivals = self.model.read(cx).photo_arrivals();
                self.problem = Some(problem);
                self.is_there = true;
                if self.says_problems {
                    self.layers.clear();
                }
            }
        }
        cx.notify();
    }

    /// The page is under another one or its window is gone. A whole window's picture is too much to hold for every page that is
    /// open, so it goes where the others wait.
    fn leave(&mut self, cx: &mut Context<Self>) {
        self.stop_playing(cx);
        let Some(image) = self.layers.top().cloned() else { return };
        self.layers.clear();
        Images::hold(format!("live-{}", cx.entity_id()), &image, None, cx);
        self.left = Some(Arc::downgrade(&image));
    }

    /// Without a fade when it is still there. Otherwise it is drawn like any other jump.
    fn come_back(&mut self, window: &Window, cx: &mut Context<Self>) {
        if let Some(lost) = self.layers.lost(window) {
            Images::forget(&lost, cx);
            return self.draw(true, cx);
        }
        let Some(left) = self.left.take() else { return };
        match left.upgrade().filter(|image| image.wake()) {
            Some(image) if self.layers.is_empty() => self.layers.put(image, false),
            Some(_) => {}
            None => self.draw(true, cx),
        }
    }

    /// The place has another size: a new sharp drawing once it rests. Until then the old one is stretched.
    fn moved(&mut self, room: gpui::Size<Pixels>, cx: &mut Context<Self>) {
        self.room = Some(room);
        if self.is_sized {
            return;
        }
        if !self.has_size() {
            return self.resize(cx);
        }
        self.settling = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(REST).await;
            this.update(cx, |this, cx| {
                if let Some(settling) = this.settling.take() {
                    settling.detach();
                }
                this.resize(cx);
            })
            .ok();
        }));
    }

    /// A `PixelSize` is never smaller than a pixel.
    fn has_size(&self) -> bool {
        self.size.width > 1 && self.size.height > 1
    }

    fn resize(&mut self, cx: &mut Context<Self>) {
        let Some(room) = self.room.filter(|_| !self.is_sized) else { return };
        let aspect = self.aspect(room, cx);
        let size = Detail::Window.size(self.fit.height(room, aspect as f32), aspect);
        if size != self.size {
            self.size = size;
            // The same picture at another size: the one there stays until the sharp one is.
            self.draw(true, cx);
            cx.notify();
        }
    }
}

/// The copy for gpui is made on another thread: a whole window has 20 MB and more.
async fn convert(drawn: Result<Drawn, RenderError>, cx: &gpui::AsyncApp) -> Result<Arc<Sheet>, RenderError> {
    let drawn = drawn?;
    let made = cx.background_executor().spawn(async move { Sheet::new(&drawn) }).await;
    made.ok_or(RenderError::TooLarge)
}

impl Render for LiveView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (this, painted) = (cx.entity(), cx.weak_entity());
        window.use_keyed_state("in-sight", cx, |window, cx| {
            let (view, watched) = (painted.clone(), painted.clone());
            cx.on_release(move |_, cx| _ = view.update(cx, Self::leave)).detach();
            let watch = window.observe_window_visibility(move |seen, _, cx| {
                watched.update(cx, |view, cx| view.window_seen(seen.is_visible(), cx)).ok();
            });
            InSight { _watch: watch }
        });
        self.window = Some(window.window_handle().window_id());
        self.come_back(window, cx);
        let playing = self.follow_play(window, cx);
        let probe = canvas(
            move |room, window, cx| {
                // In pixels, so another screen counts as another size too.
                let room = room.size.map(|side| side * window.scale_factor());
                this.update(cx, |this, cx| {
                    if this.room != Some(room) {
                        this.moved(room, cx);
                    }
                });
            },
            move |_, (), _, cx| {
                painted.update(cx, |this, _| this.delays.painted()).ok();
            },
        );
        let (fit, problem) = (self.fit, self.problem.clone().filter(|_| self.says_problems));
        let colors = self.recipe.as_ref().filter(|_| problem.is_none()).map(Recipe::lit_colors);
        let room = self.room.map(|room| room.map(|side| side / window.scale_factor()));
        let retry = cx.weak_entity();
        let frames = self.playing.as_ref().and_then(|frames| frames.element(fit, playing));
        // On a page that fades both would shine through each other.
        let stills = self.layers.elements(fit, window).into_iter().filter(|_| playing < 1.0 || frames.is_none());
        let stills: Vec<_> = stills.collect();
        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .rounded(px(fit.radius))
            .children(if self.layers.is_empty() { ground(colors, fit) } else { Vec::new() })
            .child(probe.absolute().inset_0())
            .children(stills)
            .children(frames)
            .children(problem.map(|problem| {
                trouble(problem, room, fit.radius, move |cx| {
                    retry.update(cx, |this, cx| this.again(cx)).ok();
                })
            }))
    }
}
