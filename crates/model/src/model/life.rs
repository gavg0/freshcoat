//! Starting, watching this Mac, reading the library, resting.

use std::{collections::HashMap, rc::Rc, time::Duration};

use freshcoat_desktop::{DesktopEvent, DesktopWorld, FolderWatcher, LiveWorld, MacAppearance, accent};
use freshcoat_kit::{Date, DisplayMemory, Place, Recipe, Starters, photos};
use freshcoat_render::DrawingFiles;
use gpui::{App, Context};
use jiff::tz::TimeZone;

use super::WallpaperModel;

/// Something outside changed.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Heard {
    Library,
    Photos,
    Shapes,
    Displays,
    Appearance,
    Accent,
    Clock,
    Space,
}

const DAY: Duration = Duration::from_secs(86_400);

/// Until every clock Freshcoat draws has a new minute or half of one. A little more, because a timer may come a moment early.
fn until_half_minute(now: Date) -> Duration {
    const HALF: i64 = 30_000;
    Duration::from_millis((HALF - now.as_millisecond().rem_euclid(HALF) + 50) as u64)
}

impl WallpaperModel {
    /// Reads the library, fills an empty one with the starters and lets the desktop follow. Safe to call again.
    pub fn start(&mut self, cx: &mut Context<Self>) {
        self.forget_missing();
        let is_first = !self.is_loaded;
        if is_first {
            self.recall_shapes(cx);
        }
        if is_first && !self.is_on_trial {
            self.add_starters(cx);
        }
        if is_first {
            self.read_unfinished();
            self.read_recent();
        }
        self.refresh(cx);
        if is_first {
            self.resume_videos(cx);
            self.look_at_shapes(cx);
        }
        if self.tasks.is_empty() && self.state.try_on.is_some() {
            // Freshcoat died during it, and nobody is there to end it: the first round puts the old wallpaper back.
            self.end_try_on(cx);
        }
        if self.tasks.is_empty() && self.fixed_now.is_none() {
            self.watch(cx);
            self.driver.start();
        } else if is_first && freshcoat_ui::lab::is_driven() {
            self.watch_shapes_folder(cx);
        }
    }

    /// A lab stands still, but whoever writes a shape file wants to see it there, too.
    fn watch_shapes_folder(&mut self, cx: &mut Context<Self>) {
        let (tell, heard) = async_channel::unbounded();
        self.watchers = vec![Box::new(FolderWatcher::new(&[&self.folder.shapes()], move || _ = tell.try_send(())))];
        cx.spawn(async move |this, cx| {
            while heard.recv().await.is_ok() {
                if this.update(cx, Self::shapes_stirred).is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    fn add_starters(&mut self, cx: &mut Context<Self>) -> bool {
        Starters::add(&self.folder).unwrap_or_else(|error| {
            self.show_problem(format!("The wallpaper library couldn't be written: {error}"), cx);
            false
        })
    }

    /// Before `start`: this is a new version, and the one before may come back. Until `end_trial` nothing is written here that
    /// it can't read, and nothing is thrown away.
    pub fn begin_trial(&mut self) {
        self.is_on_trial = true;
    }

    pub fn end_trial(&mut self, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.is_on_trial) || !self.is_loaded {
            return;
        }
        if self.add_starters(cx) {
            self.reload(cx);
        }
        self.look_at_shapes(cx);
    }

    fn watch(&mut self, cx: &mut Context<Self>) {
        let (tell, heard) = async_channel::unbounded();
        let say = move |what: Heard| {
            let tell = tell.clone();
            move || _ = tell.try_send(what)
        };
        let folder = &self.folder;
        // Only listens: without a `RealMac` it changes nothing.
        let mac = LiveWorld::new(None, self.cache().clone(), self.meter.clone(), || false);
        let (displays, clock, space) = (say(Heard::Displays), say(Heard::Clock), say(Heard::Space));
        self.watchers = vec![
            Box::new(FolderWatcher::new(&[&folder.root, &folder.pictures(), &folder.collections()], say(Heard::Library))),
            Box::new(FolderWatcher::new(&[&folder.photos()], say(Heard::Photos))),
            Box::new(FolderWatcher::new(&[&folder.shapes()], say(Heard::Shapes))),
            mac.watch(Rc::new(move |event| match event {
                DesktopEvent::Displays => displays(),
                DesktopEvent::Woke | DesktopEvent::Clock => clock(),
                DesktopEvent::Space => space(),
                _ => {}
            })),
            Box::new(MacAppearance::watch(say(Heard::Appearance))),
            Box::new(accent::watch(say(Heard::Accent))),
        ];
        let listen = cx.spawn(async move |this, cx| {
            while let Ok(first) = heard.recv().await {
                // A save writes several files in a row.
                let mut news = vec![first];
                while let Ok(next) = heard.try_recv() {
                    if !news.contains(&next) {
                        news.push(next);
                    }
                }
                for what in news {
                    if this.update(cx, |model, cx| model.hear(what, cx)).is_err() {
                        return;
                    }
                }
            }
        });
        let tick = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(until_half_minute(freshcoat_kit::now())).await;
                if this.update(cx, |model, cx| model.tick(cx)).is_err() {
                    return;
                }
            }
        });
        let tidy = cx.spawn(async move |this, cx| {
            loop {
                let Ok(tidying) = this.update(cx, |model, cx| (!model.is_on_trial).then(|| model.tidy(cx))) else { return };
                let wait = if tidying.is_some() { DAY } else { Duration::from_secs(10) };
                if let Some(tidying) = tidying {
                    tidying.await;
                }
                cx.background_executor().timer(wait).await;
            }
        });
        self.tasks = vec![listen, tick, tidy];
        cx.on_app_quit(|model, _| {
            model.quit();
            std::future::ready(())
        })
        .detach();
    }

    fn hear(&mut self, what: Heard, cx: &mut Context<Self>) {
        match what {
            Heard::Library => self.reload(cx),
            Heard::Photos => self.photos_changed(cx),
            Heard::Shapes => self.shapes_stirred(cx),
            Heard::Displays => self.read_displays(cx),
            Heard::Clock => self.tick(cx),
            Heard::Space => self.soon(Self::settle_debts, cx),
            // macOS can still give the old answer when it says that something changed.
            Heard::Appearance => {
                self.read_appearance(cx);
                self.soon(Self::read_appearance, cx);
            }
            // With the clock, because an accent that follows changes with the picture.
            Heard::Accent => {
                self.tick(cx);
                self.soon(Self::read_accent, cx);
            }
        }
    }

    fn soon(&self, read: fn(&mut Self, &mut Context<Self>), cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(500)).await;
            this.update(cx, read).ok();
        })
        .detach();
    }

    /// A photo file arrived or went: what waited for one is drawn and measured again.
    pub fn photos_changed(&mut self, cx: &mut Context<Self>) {
        self.photo_arrivals += 1;
        self.forget_missing();
        self.read_videos();
        self.go_on_with_videos(cx);
        self.measure(cx);
        cx.notify();
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.tick(cx);
        let was_loaded = self.is_loaded;
        self.reload(cx);
        // After the state was read, as this writes it. The first `reload` has done it.
        if was_loaded {
            self.read_displays(cx);
        }
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        if self.fixed_now.is_none() {
            self.now = freshcoat_kit::now();
        }
        let zone = self.fixed_zone.clone().unwrap_or_else(TimeZone::system);
        if zone != self.zone {
            self.city = Place::time_zone_city(&zone);
            self.zone = zone;
        }
        self.read_accent(cx);
        self.read_appearance(cx);
        self.read_desktop();
        self.note_up();
        // Leaving full screen takes longer than macOS needs to say so.
        self.settle_debts(cx);
        cx.notify();
    }

    /// Whether what was on the desktop before could come back.
    pub(super) fn read_desktop(&mut self) {
        self.has_own_wallpaper = self.driver.own_wallpaper_problems().iter().any(|(_, problem)| problem.is_none());
    }

    fn read_accent(&mut self, cx: &mut Context<Self>) {
        let now = (self.mac_accent)();
        if now != self.accent {
            self.accent = now;
            cx.notify();
        }
    }

    pub(super) fn read_appearance(&mut self, cx: &mut Context<Self>) {
        let dark = (self.mac_is_dark)();
        if dark != self.is_dark {
            self.is_dark = dark;
            cx.notify();
        }
    }

    pub(super) fn read_displays(&mut self, cx: &mut Context<Self>) {
        let before = std::mem::replace(&mut self.displays, (self.connected)());
        let is_here = |id: &String| self.displays.iter().any(|display| display.id == *id);
        self.unplugged.extend(before.into_iter().map(|display| display.id).filter(|id| !is_here(id)));
        // Each display is remembered, so its setup is there when it comes back.
        let mut next = self.state.clone();
        for display in &self.displays {
            let known = next.displays.remove(&display.id).and_then(|memory| memory.running);
            next.displays.insert(display.id.clone(), DisplayMemory { name: display.name.clone(), size: display.size, running: known });
        }
        if self.is_loaded && next != self.state {
            self.write(next, false, cx);
        }
        self.settle_debts(cx);
        cx.notify();
    }

    pub(super) fn reload(&mut self, cx: &mut Context<Self>) {
        let all = self.folder.all_pictures().into_iter().map(|picture| (picture.id.clone(), picture));
        let (by_id, gone): (HashMap<_, _>, _) = all.partition(|(_, picture)| picture.deleted_at.is_none());
        self.deleted.pictures = gone;
        let (mut sets, gone): (Vec<_>, Vec<_>) = self.folder.all_collections().into_iter().partition(|own| own.deleted_at.is_none());
        self.deleted.collections = gone.into_iter().map(|collection| (collection.id.clone(), collection)).collect();
        sets.sort_by(|a, b| (a.created_at, &a.id).cmp(&(b.created_at, &b.id)));
        self.pictures = by_id;
        self.collections = sets;
        if self.folder.state_is_unreadable() {
            // Before anything writes over it. Later on, what is in memory is the better copy.
            if !self.is_loaded && self.folder.set_state_aside().is_ok() {
                self.show_problem(
                    "What was on your desktop couldn't be read, so nothing is set. The old file is kept as state-unreadable.json.",
                    cx,
                );
            }
        } else {
            self.state = self.folder.read_state();
        }
        self.status = self.folder.read_status();
        self.read_desktop();
        if !self.is_loaded {
            self.is_loaded = true;
            self.read_displays(cx);
        }
        self.read_videos();
        self.go_on_with_videos(cx);
        self.recall(cx);
        self.measure(cx);
        self.keep_last(cx);
        cx.notify();
    }

    /// Lets go of old thumbnails and of photos nobody has used for a week, with their videos.
    pub fn tidy(&self, cx: &Context<Self>) -> gpui::Task<Vec<String>> {
        let (cache, folder, now) = (self.cache().clone(), self.folder.clone(), self.now);
        let (kept, last, shapes) = (self.recipes_in_use(), self.last_names(), self.needed_shapes());
        cx.background_executor().spawn(async move {
            cache.trim_thumbnails();
            let last_week = std::time::SystemTime::now() - DAY * 7;
            folder.sweep_last_drawn(&last, last_week);
            folder.sweep_waiting_shapes(&shapes, last_week);
            folder.sweep_photos(now, photos::GRACE, &kept.iter().collect::<Vec<_>>())
        })
    }

    /// Whose photos have to stay although no picture of the library may show them.
    pub(super) fn recipes_in_use(&self) -> Vec<Recipe> {
        let in_hand = self.photo_in_hand.iter().map(|photo| Recipe::plain(photo.photo.clone()));
        let on_lock_screen = self.lock_screen.pictures.iter().filter_map(|up| up.recipe.clone());
        let steps = self.history.recipes().filter(|recipe| recipe.photo().is_some()).cloned();
        self.draft.iter().map(|draft| draft.recipe.clone()).chain(in_hand).chain(on_lock_screen).chain(steps).collect()
    }

    /// Removes every drawing and every loop of one that can be made again, but not what is up or waits under a try-on. Loops of
    /// your own videos aren't drawings: they stay.
    pub fn clear_drawings(&self, cx: &App) -> gpui::Task<()> {
        let (keeping, folder) = (self.driver.needed_drawings(), self.folder.clone());
        let files = DrawingFiles::new(folder.clone(), self.cache().thumbnails().to_owned());
        cx.background_executor().spawn(async move {
            files.clear(&keeping);
            folder.clear_loops(&keeping);
        })
    }

    /// Freshcoat's window opened.
    pub fn page_opened(&mut self, cx: &mut Context<Self>) {
        self.open_pages += 1;
        self.resting = None;
        if self.notice.is_none() {
            self.say_agents(cx);
        }
    }

    /// It closed. A while later the drawn pictures leave memory; the thumbnails on disk bring them back.
    pub fn page_closed(&mut self, cx: &mut Context<Self>) {
        // The page stays for a while, and the mouse is let go somewhere else.
        self.end_pull(cx);
        self.open_pages = self.open_pages.saturating_sub(1);
        if self.open_pages > 0 {
            return;
        }
        let (cache, mac, rest) = (self.cache().clone(), self.mac.clone(), self.rest);
        self.resting = Some(cx.background_executor().spawn({
            let timer = cx.background_executor().timer(rest);
            async move {
                timer.await;
                cache.empty_memory();
                mac.empty_memory();
                cache.trim_thumbnails();
            }
        }));
    }

    /// The last thing before Freshcoat quits: a try-on ends, and what was measured is kept.
    pub fn quit(&mut self) {
        if self.state.try_on.take().is_some() {
            let _ = self.folder.save_state(&self.state);
        }
        self.save_unfinished();
        self.quit_videos();
        self.driver.put_back_now();
        self.meter.save();
    }
}
