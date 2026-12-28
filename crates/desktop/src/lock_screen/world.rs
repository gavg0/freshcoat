//! The engine's world while the lock screen moves. Switched off it is the world inside, call for call.

use std::{
    any::Any,
    collections::{BTreeSet, HashSet},
    path::{Path, PathBuf},
    rc::Rc,
};

use freshcoat_kit::{Date, DisplayInfo, PixelSize, Recipe};
use freshcoat_render::{AccentSetup, PictureTone, RenderError};
use jiff::tz::TimeZone;

use super::{Inner, LockScreen, Round};
use crate::{
    later::Later,
    spaces::file_name,
    world::{DesktopEvent, DesktopImage, DesktopWorld},
};

pub struct LockScreenWorld<W> {
    lock: Rc<Inner>,
    inner: Rc<W>,
}

impl<W: DesktopWorld + 'static> LockScreenWorld<W> {
    pub(super) fn new(LockScreen(lock): LockScreen, world: W) -> Self {
        let inner = Rc::new(world);
        *lock.world.borrow_mut() = Some(inner.clone());
        Self { lock, inner }
    }
}

/// Ends with the engine: from then on nothing is chosen, filmed or watched.
struct Watching {
    lock: Rc<Inner>,
    _events: Box<dyn Any>,
}

impl Drop for Watching {
    fn drop(&mut self) {
        self.lock.ends();
    }
}

impl<W: DesktopWorld> DesktopWorld for LockScreenWorld<W> {
    fn now(&self) -> Date {
        self.inner.now()
    }

    fn zone(&self) -> TimeZone {
        self.inner.zone()
    }

    fn displays(&self) -> Vec<DisplayInfo> {
        self.inner.displays()
    }

    fn full_screen(&self, displays: &[DisplayInfo]) -> BTreeSet<String> {
        self.inner.full_screen(displays)
    }

    fn shown(&self, display: &DisplayInfo) -> Option<DesktopImage> {
        self.lock.shown(&*self.inner, display)
    }

    fn set(&self, image: &DesktopImage, display: &DisplayInfo) -> Result<(), String> {
        self.lock.set(&*self.inner, image, display)
    }

    fn can_spread(&self) -> bool {
        // The extension is chosen for all Spaces at once, whatever macOS lets Freshcoat reach.
        self.lock.is_active() || self.inner.can_spread()
    }

    fn spread(&self, file: &Path, display: &DisplayInfo) {
        self.lock.spread(&*self.inner, file, display);
    }

    fn draw(&self, recipe: &Recipe, size: PixelSize) -> Later<Result<PathBuf, RenderError>> {
        let (lock, drawing, recipe) = (self.lock.clone(), self.inner.draw(recipe, size), recipe.clone());
        Box::pin(async move {
            let drawn = drawing.await;
            lock.drew(recipe, size, &drawn);
            drawn
        })
    }

    fn trim(&self, mut keeping: HashSet<String>) {
        keeping.extend(self.lock.stills());
        self.inner.trim(keeping);
        self.lock.trim_films();
    }

    fn coming(&self, pictures: Vec<(Recipe, PixelSize)>) {
        *self.lock.coming.borrow_mut() = pictures;
    }

    /// The engine asks once, at the beginning of every round.
    fn is_dark(&self) -> bool {
        self.lock.round.replace(Round::default());
        self.inner.is_dark()
    }

    fn tone(&self, recipe: &Recipe) -> Later<Option<PictureTone>> {
        self.inner.tone(recipe)
    }

    fn accent_follows(&self) -> bool {
        self.inner.accent_follows()
    }

    fn accent(&self) -> AccentSetup {
        self.inner.accent()
    }

    fn set_accent(&self, setup: &AccentSetup) {
        self.inner.set_accent(setup);
    }

    /// The last thing in a round that wasn't stopped.
    fn alarm(&self, date: Option<Date>, ring: Rc<dyn Fn()>) {
        self.inner.alarm(date, ring);
        self.lock.round_ends();
    }

    fn watch(&self, report: Rc<dyn Fn(DesktopEvent)>) -> Box<dyn Any> {
        let events = self.inner.watch(report);
        self.lock.begins();
        Box::new(Watching { lock: self.lock.clone(), _events: events })
    }
}

impl Inner {
    fn begins(&self) {
        if !self.is_installed {
            let why = if self.version.is_empty() { "this copy has no extension" } else { "this copy isn't in Applications" };
            return self.log.say(format!("Freshcoat started, but the lock screen can't move: {why}"));
        }
        let me = self.me.clone();
        let heard = move || {
            if let Some(me) = me.upgrade() {
                me.soon();
            }
        };
        let me = self.me.clone();
        let woke = move || {
            if let Some(me) = me.upgrade() {
                me.watch.borrow_mut().has_slept();
                me.soon();
            }
        };
        *self.ear.borrow_mut() = Some(self.agent.watch(Rc::new(heard), Rc::new(woke)));
        self.has_begun.set(true);
        self.log.say(format!(
            "Freshcoat started, the lock screen is {}, extension {}",
            if self.is_on.get() { "on" } else { "off" },
            self.version
        ));
        self.soon();
    }

    fn ends(&self) {
        self.has_begun.set(false);
        drop((self.ear.take(), self.alarm.take()));
        if let Some(choosing) = &*self.choosing.borrow() {
            choosing.stop();
        }
        self.studio.borrow_mut().wants(Vec::new(), self.agent.now());
    }

    fn drew(&self, recipe: Recipe, size: PixelSize, drawn: &Result<PathBuf, RenderError>) {
        if let Ok(file) = drawn {
            let name = file_name(file);
            self.known.borrow_mut().insert(name.clone(), (recipe, size));
            self.round.borrow_mut().drawn.push(name);
        }
    }

    fn shown(&self, world: &dyn DesktopWorld, display: &DisplayInfo) -> Option<DesktopImage> {
        let is_ours = self.is_chosen(&display.id);
        if self.is_active() {
            let entry = self.scene.borrow().on(&display.id).map(|entry| DesktopImage::filling(&entry.still));
            return entry.filter(|_| is_ours).or_else(|| world.shown(display));
        }
        // Off, and still the extension's: what macOS names now isn't a wallpaper anybody picked. The next picture replaces it.
        if is_ours && self.heals.borrow().get(&self.in_front(&display.id)).is_none_or(|times| *times < Self::HEALS) {
            return None;
        }
        world.shown(display)
    }

    fn set(&self, world: &dyn DesktopWorld, image: &DesktopImage, display: &DisplayInfo) -> Result<(), String> {
        let is_ours = self.is_chosen(&display.id);
        if !self.is_drawing(&image.file) {
            self.sets(world, image, display)?;
            self.leaves(&display.id, image);
            return Ok(());
        }
        if self.is_active() && is_ours {
            return self.shows(&display.id, &image.file).map_err(|error| {
                self.log.say(format!("{}: {error}", Self::NO_SCENE));
                format!("{}.", Self::NO_SCENE)
            });
        } else if self.is_active() {
            self.notes_loss(&display.id);
        } else if is_ours {
            *self.heals.borrow_mut().entry(self.in_front(&display.id)).or_default() += 1;
        }
        self.sets(world, image, display)
    }

    fn spread(&self, world: &dyn DesktopWorld, file: &Path, display: &DisplayInfo) {
        if self.is_drawing(file) {
            self.confirms(&display.id, file);
            if self.is_active() {
                if self.is_chosen(&display.id) {
                    if let Err(error) = self.shows(&display.id, file) {
                        self.log.say(format!("{}: {error}", Self::NO_SCENE));
                    }
                    return;
                }
                // Set on each Space by itself, it would take the ones away that are the extension's.
                if self.is_chosen_somewhere(&display.id) {
                    return;
                }
                // Behind a full-screen app nothing was set in front.
                self.notes_loss(&display.id);
            }
        }
        if world.can_spread() {
            world.spread(file, display);
            self.plain_at.borrow_mut().insert(display.id.clone(), self.agent.now());
        }
    }

    /// The stills the extension may still show, also on a display that is away.
    fn stills(&self) -> HashSet<String> {
        if self.is_used() { self.scene.borrow().entries().map(super::Entry::name).collect() } else { HashSet::new() }
    }
}
