//! Whether there is a newer Freshcoat, and getting it. It asks once a day and says so with a dot on the gear. Everything after
//! that is a click.

use std::{path::PathBuf, rc::Rc, time::Duration};

use freshcoat_desktop::{Later, offload};
use freshcoat_kit::{Date, json};
use freshcoat_model::WallpaperModel;
use freshcoat_update::{
    Build, Came, Choice, Failure, Kept, Local, NoAnswer, Release, Shelf, Step, Version, WhyNot, latest, own_version, prepare, switch_to,
    this_copy,
};
use gpui::{App, Context, Entity, EventEmitter, SharedString, Task};
use serde::{Deserialize, Serialize};

use crate::{ask::Ask, shell::Shell};

/// Where new versions come from. The lab and the tests bring one that only pretends.
pub trait Updater {
    /// The version that runs, or why it leaves itself alone.
    fn this_copy(&self) -> Result<Version, WhyNot>;
    fn latest(&self) -> Later<Result<Release, NoAnswer>>;
    /// Loads it, proves it and changes places with it. After an `Ok` Freshcoat has to end.
    fn get(&self, release: Release, library: PathBuf, tell: Box<dyn Fn(Step)>) -> Later<Result<(), Failure>>;
    fn leave(&self, cx: &mut App);
    /// What this copy is called when it was built here.
    fn local(&self) -> Option<Local> {
        None
    }
    /// The versions that wait on this Mac.
    fn kept(&self, _library: PathBuf) -> Later<Vec<Kept>> {
        freshcoat_desktop::now(Vec::new())
    }
    /// Changes places with one of them, or with the newest release. After an `Ok` Freshcoat has to end.
    fn switch(&self, _to: Choice, _library: PathBuf, _tell: Box<dyn Fn(Step)>) -> Later<Result<(), Failure>> {
        freshcoat_desktop::now(Err(Failure::NoRelease))
    }
    fn discard(&self, _kept: Kept, _library: PathBuf) -> Later<()> {
        freshcoat_desktop::now(())
    }
}

pub struct GitHub;

impl Updater for GitHub {
    fn this_copy(&self) -> Result<Version, WhyNot> {
        this_copy().and_then(|copy| if copy.local.is_some() { Err(WhyNot::Local) } else { Ok(copy.version) })
    }

    fn latest(&self) -> Later<Result<Release, NoAnswer>> {
        Box::pin(latest())
    }

    fn get(&self, release: Release, library: PathBuf, tell: Box<dyn Fn(Step)>) -> Later<Result<(), Failure>> {
        Box::pin(async move {
            let copy = this_copy().map_err(|_| Failure::Refused("it was moved meanwhile".into()))?;
            let ready = prepare(copy, release, tell).await?;
            offload(move || ready.change_places(&library)).await.unwrap_or(Err(Failure::DoesNotRun))
        })
    }

    fn leave(&self, cx: &mut App) {
        cx.global::<Shell>().asks.tell(Ask::Quit);
    }

    fn local(&self) -> Option<Local> {
        this_copy().ok()?.local
    }

    fn kept(&self, library: PathBuf) -> Later<Vec<Kept>> {
        let asked = offload(move || if this_copy().is_ok() { Shelf::of(&library).all() } else { Vec::new() });
        Box::pin(async move { asked.await.unwrap_or_default() })
    }

    fn switch(&self, to: Choice, library: PathBuf, tell: Box<dyn Fn(Step)>) -> Later<Result<(), Failure>> {
        Box::pin(async move {
            let copy = this_copy().map_err(|_| Failure::Refused("it was moved meanwhile".into()))?;
            let ready = switch_to(to, copy, &library, tell).await?;
            offload(move || ready.switch(&library)).await.unwrap_or(Err(Failure::DoesNotRun))
        })
    }

    fn discard(&self, kept: Kept, library: PathBuf) -> Later<()> {
        let done = offload(move || Shelf::of(&library).remove(&kept));
        Box::pin(async move { done.await.unwrap_or_default() })
    }
}

/// `updates.json` in the library.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Memory {
    /// When GitHub answered last.
    #[serde(with = "json::date_option")]
    asked: Option<Date>,
    found: Option<Release>,
    went_back: Option<WentBack>,
}

/// A version that was put in place and didn't start.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct WentBack {
    version: Version,
    why: String,
}

/// What came of asking.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Asked {
    /// Nothing since Freshcoat started, or only quietly.
    #[default]
    Before,
    Now,
    Answered,
    Not(NoAnswer),
}

/// How far a new version is.
#[derive(Clone, Debug, PartialEq)]
pub enum Getting {
    On(Step),
    Leaving,
    Failed(Failure),
}

/// Somebody wants to see what there is.
pub struct Called;

impl EventEmitter<Called> for Updates {}

pub struct Updates {
    model: Entity<WallpaperModel>,
    updater: Rc<dyn Updater>,
    own: Version,
    pub why_not: Option<WhyNot>,
    pub asked: Asked,
    pub getting: Option<Getting>,
    /// What `getting` is about when somebody chose another version of those on this Mac.
    pub switching: Option<Choice>,
    pub local: Option<Local>,
    kept: Vec<Kept>,
    looking: Option<Task<()>>,
    memory: Memory,
    asking: Option<Task<()>>,
    work: Option<Task<()>>,
    _daily: Option<Task<()>>,
}

/// After the start everything else comes first.
const SETTLED: Duration = Duration::from_secs(20);
const HOUR: Duration = Duration::from_secs(60 * 60);

impl Updates {
    pub fn new(model: Entity<WallpaperModel>, updater: Rc<dyn Updater>, cx: &mut Context<Self>) -> Self {
        let this = updater.this_copy();
        let folder = &model.read(cx).folder;
        let memory: Memory = folder.read(&folder.root.join(FILE)).unwrap_or_default();
        let daily = this.is_ok().then(|| {
            cx.spawn(async move |this, cx| {
                let mut wait = SETTLED;
                loop {
                    cx.background_executor().timer(wait).await;
                    wait = HOUR;
                    let look = |own: &mut Self, cx: &mut Context<Self>| {
                        let model = own.model.read(cx);
                        if model.looks_for_updates() && is_due(own.memory.asked, Date::now()) {
                            own.ask(false, cx);
                        }
                    };
                    if this.update(cx, look).is_err() {
                        return;
                    }
                }
            })
        });
        // The switch in Settings takes the sign away too.
        cx.observe(&model, |own, _, cx| own.sign(cx)).detach();
        let mut own = Self {
            model,
            own: *this.as_ref().unwrap_or(&own_version()),
            why_not: this.err(),
            asked: Asked::Before,
            getting: None,
            switching: None,
            local: updater.local(),
            kept: Vec::new(),
            looking: None,
            memory,
            asking: None,
            work: None,
            _daily: daily,
            updater,
        };
        own.sign(cx);
        own.look(cx);
        own
    }

    pub fn own(&self) -> Version {
        self.own
    }

    pub fn last_asked(&self) -> Option<Date> {
        self.memory.asked
    }

    /// The version to get, when there is one.
    pub fn newer(&self) -> Option<&Release> {
        self.memory.found.as_ref().filter(|found| self.why_not.is_none() && found.version > self.own)
    }

    /// Why the version to get isn't here although it was put in place once.
    pub fn went_back(&self) -> Option<&str> {
        let newer = self.newer()?.version;
        self.memory.went_back.as_ref().filter(|back| back.version == newer).map(|back| back.why.as_str())
    }

    /// From the menu.
    pub fn call(&mut self, cx: &mut Context<Self>) {
        cx.emit(Called);
        if self.newer().is_none() {
            self.ask(true, cx);
        }
    }

    /// Only the click says out loud that nothing came of it.
    pub fn ask(&mut self, by_hand: bool, cx: &mut Context<Self>) {
        let is_busy = self.asking.is_some() || self.is_busy();
        if self.why_not.is_some() || is_busy {
            return;
        }
        if by_hand {
            self.asked = Asked::Now;
        }
        let answer = self.updater.latest();
        self.asking = Some(cx.spawn(async move |this, cx| {
            let answer = answer.await;
            this.update(cx, |own, cx| {
                own.asking = None;
                own.hear(answer, by_hand, cx);
            })
            .ok();
        }));
        cx.notify();
    }

    fn hear(&mut self, answer: Result<Release, NoAnswer>, by_hand: bool, cx: &mut Context<Self>) {
        let said = answer.as_ref().err().copied();
        if said != Some(NoAnswer::NoConnection) {
            self.memory.asked = Some(Date::now());
        }
        let before = self.newer().map(|newer| newer.version);
        match answer {
            Ok(release) => self.memory.found = Some(release).filter(|release| release.version > self.own),
            // It was taken back.
            Err(NoAnswer::Nothing) => self.memory.found = None,
            Err(_) => {}
        }
        if self.newer().map(|newer| newer.version) != before {
            self.getting = None;
        }
        self.asked = match said {
            Some(why) if by_hand => Asked::Not(why),
            Some(_) => Asked::Before,
            None => Asked::Answered,
        };
        self.remember(cx);
    }

    fn is_busy(&self) -> bool {
        matches!(self.getting, Some(Getting::On(_) | Getting::Leaving))
    }

    /// How far the newer version is, for the place that offers it.
    pub fn getting_newer(&self) -> Option<&Getting> {
        self.getting.as_ref().filter(|_| self.switching.is_none())
    }

    /// Whether there is anything to choose from. Only on a Mac where somebody builds Freshcoat.
    pub fn has_choice(&self) -> bool {
        matches!(self.why_not, None | Some(WhyNot::Local)) && (self.local.is_some() || self.builds().next().is_some())
    }

    /// The release that waits here. While one runs it is that one.
    pub fn stable(&self) -> Option<Version> {
        let kept = || self.kept.iter().find(|kept| kept.build.local.is_none()).map(|kept| kept.build.version);
        if self.local.is_none() { Some(self.own) } else { kept() }
    }

    /// Local builds, the newest first. The one that runs is among them even if it isn't on the shelf.
    pub fn builds(&self) -> impl Iterator<Item = Kept> + use<> {
        let mut all: Vec<_> = self.kept.iter().filter(|kept| kept.build.local.is_some()).cloned().collect();
        if let Some(local) = &self.local {
            let own = Kept::made_up(Build { version: self.own, local: Some(local.clone()) });
            if all.iter().all(|kept| kept.build != own.build) {
                all.insert(0, own);
            }
        }
        all.into_iter()
    }

    /// `scripts/local.sh` may have put something there.
    pub fn look(&mut self, cx: &mut Context<Self>) {
        let there = self.updater.kept(self.library(cx));
        self.looking = Some(cx.spawn(async move |this, cx| {
            let there = there.await;
            this.update(cx, |own, cx| {
                if own.kept != there {
                    own.kept = there;
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    fn library(&self, cx: &App) -> PathBuf {
        self.model.read(cx).folder.root.clone()
    }

    pub fn discard(&mut self, kept: Kept, cx: &mut Context<Self>) {
        self.kept.retain(|own| *own != kept);
        let done = self.updater.discard(kept, self.library(cx));
        self.looking = Some(cx.spawn(async move |this, cx| {
            done.await;
            this.update(cx, |own, cx| own.look(cx)).ok();
        }));
        cx.notify();
    }

    /// Another version of those on this Mac, or the newest release.
    pub fn switch(&mut self, to: Choice, cx: &mut Context<Self>) {
        if self.is_busy() || !self.has_choice() {
            return;
        }
        self.switching = Some(to.clone());
        let (updater, library) = (self.updater.clone(), self.library(cx));
        self.follow(Step::Checking, move |tell| updater.switch(to, library, tell), cx);
    }

    /// The one click.
    pub fn get(&mut self, cx: &mut Context<Self>) {
        let Some(release) = self.newer().cloned() else { return };
        if self.is_busy() {
            return;
        }
        // It may have been moved since it started.
        if let Err(why) = self.updater.this_copy() {
            self.why_not = Some(why);
            return self.remember(cx);
        }
        // An answer that came now would take the page away under it.
        if self.asking.take().is_some() && self.asked == Asked::Now {
            self.asked = Asked::Before;
        }
        self.switching = None;
        let (updater, library) = (self.updater.clone(), self.library(cx));
        self.follow(Step::Loading(0.0), move |tell| updater.get(release, library, tell), cx);
    }

    fn follow(&mut self, first: Step, start: impl FnOnce(Box<dyn Fn(Step)>) -> Later<Result<(), Failure>>, cx: &mut Context<Self>) {
        self.getting = Some(Getting::On(first));
        let (tell, told) = async_channel::unbounded();
        let done = start(Box::new(move |step| _ = tell.try_send(step)));
        self.work = Some(cx.spawn(async move |this, cx| {
            let follow = cx.spawn({
                let this = this.clone();
                async move |cx| {
                    while let Ok(step) = told.recv().await {
                        let take = |own: &mut Self, cx: &mut Context<Self>| {
                            own.getting = Some(Getting::On(step));
                            cx.notify();
                        };
                        this.update(cx, take).ok();
                    }
                }
            });
            let done = done.await;
            drop(follow);
            this.update(cx, |own, cx| {
                match done {
                    Ok(()) => {
                        own.getting = Some(Getting::Leaving);
                        let updater = own.updater.clone();
                        cx.defer(move |cx| updater.leave(cx));
                    }
                    Err(failure) => {
                        own.getting = Some(Getting::Failed(failure));
                        // The page may have changed since it was asked.
                        own.ask(false, cx);
                    }
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// While it is checked and put in place it can't be stopped any more: that takes a moment and has to come to an end.
    pub fn stop(&mut self, cx: &mut Context<Self>) {
        if matches!(self.getting, Some(Getting::On(Step::Loading(_)))) {
            (self.work, self.getting) = (None, None);
            cx.notify();
        }
    }

    /// What became of an update that was put in place before this start.
    pub fn arrive(&mut self, came: Came, cx: &mut Context<Self>) {
        self.getting = None;
        match came {
            Came::Newer { .. } => {
                self.memory.went_back = None;
                let text = match &self.local {
                    Some(local) => format!("This is {} now", local.name),
                    None => format!("This is Freshcoat {} now", self.own),
                };
                self.model.update(cx, |model, cx| model.show(text, cx));
            }
            Came::Back { to, why } => {
                let own = Build { version: self.own, local: self.local.clone() };
                let text = format!("Freshcoat {to} didn’t start, so {own} is back");
                // A build isn't offered again by itself.
                if to.local.is_none() {
                    self.memory.went_back = Some(WentBack { version: to.version, why });
                }
                self.model.update(cx, |model, cx| model.show_problem(text, cx));
            }
        }
        self.remember(cx);
    }

    fn remember(&mut self, cx: &mut Context<Self>) {
        let folder = &self.model.read(cx).folder;
        // Without it GitHub is asked again after the next start, and that is all.
        folder.write(&self.memory, &folder.root.join(FILE)).ok();
        self.sign(cx);
        cx.notify();
    }

    /// The dot on the gear. Not for a version that was here and had to go.
    fn sign(&mut self, cx: &mut Context<Self>) {
        let newer = self.newer().filter(|_| self.went_back().is_none()).map(|newer| SharedString::from(newer.version.to_string()));
        self.model.update(cx, |model, cx| {
            let newer = newer.filter(|_| model.looks_for_updates());
            model.set_newer_version(newer, cx);
        });
    }
}

const FILE: &str = "updates.json";

/// A clock that was turned back is no reason to wait longer.
fn is_due(asked: Option<Date>, now: Date) -> bool {
    asked.is_none_or(|asked| !(0..24 * 60 * 60).contains(&now.duration_since(asked).as_secs()))
}

#[cfg(test)]
#[path = "updates/tests.rs"]
mod tests;
