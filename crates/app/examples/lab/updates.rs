//! A newer version that is only made up. Nothing asks GitHub, nothing is loaded and nothing changes places.
//!
//! `update newer|long|newest|offline|nothing|later` says what the next answer will be and asks. `update get` is the click.
//! `update loads 0.4` stands there while it loads, `update checks`, `update done`, `update fails broken|full|stranger|folder`.
//! `update shelf 3` puts so many local builds on the shelf and `update local` is as if the newest of them ran. `update to stable|1`
//! chooses one, and goes on with `loads`, `checks`, `done` and `fails`.
//! `update back` is a version that didn't start. `update may own|visiting|elsewhere|locked` and `update call` as from the menu.

use std::{cell::RefCell, path::PathBuf, rc::Rc, time::Duration};

use async_channel::{Receiver, Sender};
use freshcoat::{shell::Shell, updates::Updater};
use freshcoat_desktop::Later;
use freshcoat_ui::lab;
use freshcoat_update::{Build, Came, Choice, Failure, Kept, Local, NoAnswer, Release, Step, Version, WhyNot};
use gpui::{App, BackgroundExecutor};

const NEW: Version = Version(0, 5, 1);

const NOTES: &str = "- The Library opens a third faster when there are many pictures
- Shuffle: a finish can be held while the colours go on changing
- Fixed: with three displays the middle one could keep its old picture after sleep";

const LONG: &str = "## New
- The Library opens a third faster when there are many pictures
- Shuffle: a finish can be held while the colours go on changing
- Two new shapes, Sheets and Pours, each with four palettes made for it, and both of them move on the lock screen without a seam
- Collections can begin at a certain hour
## Fixed
- With three displays the middle one could keep its old picture after sleep
- A very long name no longer runs under the menu
- The sun was an hour early in places that don’t change their clocks
- Export says how large the file will be
## Good to know
Libraries from every older version open as before.";

pub struct Pretend {
    answer: RefCell<Result<Release, NoAnswer>>,
    tell: RefCell<Option<Sender<Said>>>,
    timer: BackgroundExecutor,
    kept: RefCell<Vec<Kept>>,
}

fn build(at: usize) -> Kept {
    let name = ["main · e3b7fba", "main · 1f09c2d with changes", "a-branch-with-a-very-long-name-that-goes-on · 77ab012"][at % 3];
    let built = format!("2026-12-{:02}T17:{:02}:00Z", 29 - at, 12 + at);
    Kept::made_up(Build { version: Version(0, 5, 0), local: Some(Local { name: name.into(), built }) })
}

enum Said {
    Step(Step),
    Done(Result<(), Failure>),
}

impl Pretend {
    pub fn new(cx: &App) -> Self {
        Self {
            answer: RefCell::new(Err(NoAnswer::Nothing)),
            tell: RefCell::default(),
            timer: cx.background_executor().clone(),
            kept: RefCell::default(),
        }
    }

    fn follow(&self, tell: Box<dyn Fn(Step)>) -> Later<Result<(), Failure>> {
        let (say, said): (_, Receiver<Said>) = async_channel::unbounded();
        *self.tell.borrow_mut() = Some(say);
        Box::pin(async move {
            while let Ok(said) = said.recv().await {
                match said {
                    Said::Step(step) => tell(step),
                    Said::Done(result) => return result,
                }
            }
            Err(Failure::BrokeOff)
        })
    }
}

impl Updater for Pretend {
    fn this_copy(&self) -> Result<Version, WhyNot> {
        Ok(Version(0, 5, 0))
    }

    fn latest(&self) -> Later<Result<Release, NoAnswer>> {
        let (answer, wait) = (self.answer.borrow().clone(), self.timer.timer(Duration::from_millis(900)));
        Box::pin(async move {
            wait.await;
            answer
        })
    }

    fn get(&self, _: Release, _: PathBuf, tell: Box<dyn Fn(Step)>) -> Later<Result<(), Failure>> {
        self.follow(tell)
    }

    fn kept(&self, _: PathBuf) -> Later<Vec<Kept>> {
        freshcoat_desktop::now(self.kept.borrow().clone())
    }

    fn switch(&self, _: Choice, _: PathBuf, tell: Box<dyn Fn(Step)>) -> Later<Result<(), Failure>> {
        self.follow(tell)
    }

    fn discard(&self, kept: Kept, _: PathBuf) -> Later<()> {
        self.kept.borrow_mut().retain(|own| *own != kept);
        freshcoat_desktop::now(())
    }

    fn leave(&self, _: &mut App) {
        println!("would end and open again");
    }
}

pub fn install(updater: Rc<Pretend>, cx: &mut App) {
    lab::command("update", cx, move |words, _, cx| {
        let updates = cx.global::<Shell>().updates.clone();
        let (what, rest) = words.split_once(' ').unwrap_or((words, ""));
        let say = |said| {
            if let Some(tell) = updater.tell.borrow().as_ref() {
                tell.try_send(said).ok();
            }
        };
        let mut answer = |answer| {
            *updater.answer.borrow_mut() = answer;
            updates.update(cx, |updates, cx| updates.ask(true, cx));
        };
        match what {
            "newer" => answer(Ok(Release::made_up(NEW, NOTES))),
            "long" => answer(Ok(Release::made_up(NEW, LONG))),
            "newest" => answer(Ok(Release::made_up(Version(0, 5, 0), ""))),
            "offline" => answer(Err(NoAnswer::NoConnection)),
            "nothing" => answer(Err(NoAnswer::Nothing)),
            "later" => answer(Err(NoAnswer::Later)),
            "get" => updates.update(cx, |updates, cx| updates.get(cx)),
            "shelf" => {
                *updater.kept.borrow_mut() = (0..rest.parse().unwrap_or(2)).map(build).collect();
                updates.update(cx, |updates, cx| updates.look(cx));
            }
            "local" => updates.update(cx, |updates, cx| {
                (updates.local, updates.why_not) = (build(0).build.local, Some(WhyNot::Local));
                cx.notify();
            }),
            "to" => {
                let choice = rest.parse().map_or(Choice::Stable, |at| Choice::Local(build(at)));
                updates.update(cx, |updates, cx| updates.switch(choice, cx));
            }
            "call" => updates.update(cx, |updates, cx| updates.call(cx)),
            "loads" => say(Said::Step(Step::Loading(rest.parse().unwrap_or(0.5)))),
            "checks" => say(Said::Step(Step::Checking)),
            "done" => say(Said::Done(Ok(()))),
            "fails" => say(Said::Done(Err(match rest {
                "full" => Failure::NoRoom(158_000_000),
                "stranger" => Failure::NotOurs,
                "folder" => Failure::Refused("Operation not permitted".into()),
                _ => Failure::BrokeOff,
            }))),
            "back" => {
                let came = Came::Back { to: NEW.into(), why: "It closed again right away".into() };
                updates.update(cx, |updates, cx| updates.arrive(came, cx));
            }
            "may" => {
                let why = match rest {
                    "own" => Some(WhyNot::OwnBuild),
                    "visiting" => Some(WhyNot::Visiting),
                    "elsewhere" => Some(WhyNot::Elsewhere),
                    "locked" => Some(WhyNot::Locked),
                    _ => None,
                };
                updates.update(cx, |updates, cx| {
                    updates.why_not = why;
                    cx.notify();
                });
            }
            _ => println!("no update {what}"),
        }
    });
}
