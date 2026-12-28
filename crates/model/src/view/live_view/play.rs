//! What a live picture does while it moves in its place.

use freshcoat_render::RenderError;
use gpui::{App, Context, Window};

use super::{
    super::playing::{Frame, Playing, Tools},
    LiveView,
};

impl LiveView {
    /// Lets the picture move in its place, as it does on the lock screen, until it is told to stop or shows another one.
    /// Nothing happens for one that can't, or not until it can. It begins once the still is sharp, and holds nothing while the
    /// window isn't seen. When its frames can't be had it stops by itself, and only the next call tries again.
    pub fn play(&mut self, plays: bool, cx: &mut Context<Self>) {
        let can = self.can_play(cx);
        self.waits = plays && !can;
        let plays = plays && can;
        if plays != self.plays {
            self.plays = plays;
            cx.notify();
        }
    }

    /// One that waited for its loop begins, and one whose loop was taken away stops.
    pub(super) fn follow_loop(&mut self, cx: &mut Context<Self>) {
        if self.waits {
            self.play(true, cx);
        } else if !self.can_play(cx) {
            self.play(false, cx);
        }
    }

    fn can_play(&self, cx: &App) -> bool {
        self.recipe.as_ref().is_some_and(|recipe| self.model.read(cx).movement(recipe).moves())
    }

    /// The window is covered, closed, minimised or on another Space: thread, decoder and frames go. Seen again it begins anew,
    /// unless it was told to stop meanwhile.
    pub(super) fn window_seen(&mut self, is_seen: bool, cx: &mut Context<Self>) {
        if !is_seen {
            self.stop_playing(cx);
        }
        if self.plays {
            cx.notify();
        }
    }

    pub fn is_playing(&self) -> bool {
        self.plays
    }

    /// How large the frames are and how long one takes. For measuring.
    pub fn play_report(&self) -> Option<String> {
        self.playing.as_ref().map(Playing::report)
    }

    pub(in crate::view) fn next_frame(&mut self, frame: Result<Frame, RenderError>, cx: &mut Context<Self>) {
        match frame {
            Ok(frame) => {
                if let Some(playing) = &mut self.playing {
                    playing.put(frame, cx);
                }
            }
            Err(problem) => {
                eprintln!("a picture can't move: {problem}");
                if let Some(playing) = &mut self.playing {
                    playing.is_over = true;
                    self.plays &= !playing.is_of(self.recipe.as_ref());
                }
            }
        }
        cx.notify();
    }

    /// Begins and ends what lies over the still, in each frame of the window. How much of it is there now.
    pub(super) fn follow_play(&mut self, window: &Window, cx: &mut Context<Self>) -> f32 {
        let mut shown = 0.0;
        // Asked to go on before the last frame had faded: that takes a new one.
        if self.plays && self.playing.as_ref().is_some_and(|playing| playing.is_over && playing.is_of(self.recipe.as_ref())) {
            self.stop_playing(cx);
        }
        if let Some(playing) = &mut self.playing {
            let is_same = playing.is_of(self.recipe.as_ref());
            if self.plays && is_same {
                playing.goes_on(self.size);
            } else if self.is_there {
                playing.fade((!is_same).then_some(self.motion));
            }
            shown = playing.step(window);
            if playing.is_gone() {
                self.stop_playing(cx);
            }
        }
        if self.plays
            && window.is_visible()
            && self.is_sharp
            && self.playing.is_none()
            && let Some(recipe) = &self.recipe
        {
            let model = self.model.read(cx);
            let cache = model.cache();
            let tools = Tools { renderer: cache.renderer.clone(), photos: cache.shelf.clone() };
            let movement = model.movement(recipe);
            self.playing = Playing::start(recipe, movement, self.size, cx, tools);
            self.plays = self.playing.is_some();
        }
        shown
    }

    pub(super) fn stop_playing(&mut self, cx: &mut App) {
        if let Some(playing) = self.playing.take() {
            playing.end(cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, thread::sleep, time::Duration};

    use freshcoat_kit::{PhotoBase, PixelSize, Recipe, Samples};
    use freshcoat_motion::Movement;
    use freshcoat_render::{Cancel, Quality, WallpaperRenderer};
    use gpui::{Entity, TestAppContext, VisualTestContext, WindowVisibility};

    use super::*;
    use crate::{
        WallpaperModel,
        fixtures::{Fixture, photo_file},
    };

    fn open(cx: &mut TestAppContext) -> (Entity<LiveView>, Entity<WallpaperModel>, &mut VisualTestContext) {
        cx.executor().allow_parking();
        cx.update(freshcoat_ui::init);
        let mut model = None;
        let (view, cx) = cx.add_window_view(|_, cx| {
            let made = Fixture { has_mac_wallpapers: false, ..Default::default() }.model(cx);
            let view = LiveView::for_library(&made, cx);
            model = Some(made);
            view
        });
        cx.simulate_resize(gpui::size(gpui::px(420.0), gpui::px(260.0)));
        (view, model.expect("made with the window"), cx)
    }

    /// Lets the threads work and the window draw until it is so.
    fn until(cx: &mut VisualTestContext, view: &Entity<LiveView>, is_so: impl Fn(&LiveView) -> bool) {
        for _ in 0..1500 {
            cx.update(|window, _| window.refresh());
            cx.executor().advance_clock(Duration::from_millis(16));
            cx.run_until_parked();
            if view.read_with(cx, |view, _| is_so(view)) {
                return;
            }
            sleep(Duration::from_millis(4));
        }
        panic!("it never was");
    }

    fn picture() -> Recipe {
        Samples::pictures().iter().find(|picture| freshcoat_motion::moves(&picture.recipe)).expect("one that moves").recipe.clone()
    }

    #[gpui::test]
    fn it_plays_until_it_is_told_to_stop_or_shows_another(cx: &mut TestAppContext) {
        let (view, _model, cx) = open(cx);
        let play = |plays, cx: &mut VisualTestContext| {
            view.update(cx, |view, cx| {
                view.play(plays, cx);
                view.is_playing()
            })
        };
        assert!(!play(true, cx), "there is no picture");
        view.update(cx, |view, cx| view.show(&picture(), true, cx));
        assert!(play(true, cx));
        assert!(view.read_with(cx, |view, _| view.playing.is_none()), "the still comes first");
        until(cx, &view, |view| view.playing.as_ref().is_some_and(Playing::covers));
        assert!(!play(false, cx));
        until(cx, &view, |view| view.playing.is_none() && view.is_sharp());

        assert!(play(true, cx));
        until(cx, &view, |view| view.playing.as_ref().is_some_and(Playing::covers));
        let other = Samples::pictures().iter().rfind(|other| other.recipe != picture()).expect("another").recipe.clone();
        view.update(cx, |view, cx| view.show(&other, true, cx));
        assert!(!view.read_with(cx, |view, _| view.is_playing()));
        until(cx, &view, |view| view.playing.is_none() && view.is_sharp());
    }

    #[gpui::test]
    fn a_video_begins_once_its_loop_is_made(cx: &mut TestAppContext) {
        let (view, model, cx) = open(cx);
        let folder = model.read_with(cx, |model, _| model.folder.clone());
        let still = folder.root.join("still.heic");
        model.read_with(cx, |model, _| photo_file(model, "starter-ember-pour", &still)).expect("a photo");
        let source = folder.store_photo(&fs::read(&still).expect("bytes"), "heic").expect("stored");
        let recipe = Recipe::plain(PhotoBase::new(source.clone()));
        view.update(cx, |view, cx| {
            view.show(&recipe, true, cx);
            view.play(true, cx);
            assert!(!view.is_playing());
        });

        let size = PixelSize::new(320, 200);
        let shelf = model.read_with(cx, |model, _| model.cache().shelf.clone());
        let renderer = WallpaperRenderer::shared();
        let frame = &mut |_| freshcoat_motion::frame(&renderer, &picture(), 0.0, size, Quality::Draft, &*shelf, &Cancel::new());
        let place = folder.video_place(&source).expect("a place");
        freshcoat_motion::write(&place, size, 60, &Cancel::new(), &|_| {}, frame).expect("a film");
        model.update(cx, |model, cx| model.photos_changed(cx));
        cx.run_until_parked();
        assert!(matches!(model.read_with(cx, |model, _| model.movement(&recipe)), Movement::Video(_)));
        assert!(view.read_with(cx, |view, _| view.is_playing()));
        until(cx, &view, |view| view.playing.as_ref().is_some_and(Playing::covers));

        // Without its loop it stops, and doesn't begin by itself when that comes back.
        let kept = folder.root.join("kept.mov");
        fs::rename(&place, &kept).expect("moved");
        model.update(cx, |model, cx| model.photos_changed(cx));
        cx.run_until_parked();
        assert!(!view.read_with(cx, |view, _| view.is_playing()));
        fs::rename(&kept, &place).expect("moved back");
        model.update(cx, |model, cx| model.photos_changed(cx));
        cx.run_until_parked();
        assert!(!view.read_with(cx, |view, _| view.is_playing()));

        // One that can't be read stops by itself.
        view.update(cx, |view, cx| view.play(false, cx));
        until(cx, &view, |view| view.playing.is_none());
        fs::rename(&place, &kept).expect("moved");
        fs::write(&place, b"no film").expect("written");
        view.update(cx, |view, cx| view.play(true, cx));
        until(cx, &view, |view| !view.is_playing() && view.playing.is_none());
        model.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        assert!(!view.read_with(cx, |view, _| view.is_playing()), "not again and again");
        // With a whole one in its place the next try plays.
        fs::rename(&kept, &place).expect("moved back");
        view.update(cx, |view, cx| view.play(true, cx));
        until(cx, &view, |view| view.playing.as_ref().is_some_and(Playing::covers));

        // It breaks while it plays, and the next click comes before its last frame has faded.
        view.update(cx, |view, cx| {
            view.next_frame(Err(RenderError::TooLarge), cx);
            assert!(!view.is_playing() && view.playing.is_some());
            view.play(true, cx);
        });
        until(cx, &view, |view| view.playing.as_ref().is_some_and(|playing| !playing.is_over && playing.covers()));
    }

    #[gpui::test]
    fn a_window_nobody_sees_holds_nothing(cx: &mut TestAppContext) {
        let (view, _model, cx) = open(cx);
        view.update(cx, |view, cx| {
            view.show(&picture(), true, cx);
            view.play(true, cx);
        });
        until(cx, &view, |view| view.playing.as_ref().is_some_and(Playing::covers));
        cx.simulate_visibility_change(WindowVisibility::Hidden);
        assert!(view.read_with(cx, |view, _| view.playing.is_none() && view.is_playing()));
        // Something else may still draw it.
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        assert!(view.read_with(cx, |view, _| view.playing.is_none()));

        cx.simulate_visibility_change(WindowVisibility::Visible);
        until(cx, &view, |view| view.playing.as_ref().is_some_and(Playing::covers));
        cx.simulate_visibility_change(WindowVisibility::Hidden);
        view.update(cx, |view, cx| view.play(false, cx));
        cx.simulate_visibility_change(WindowVisibility::Visible);
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        assert!(view.read_with(cx, |view, _| view.playing.is_none()), "told to stop meanwhile");
    }
}
