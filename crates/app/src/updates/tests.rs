use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use freshcoat_model::fixtures::Fixture;
use gpui::{AppContext, TestAppContext};

use super::*;

const OWN: Version = Version(0, 5, 0);
const NEW: Version = Version(0, 5, 1);

/// Answers what it is told, and writes down what it was asked.
struct Pretend {
    may: Cell<Result<Version, WhyNot>>,
    answer: RefCell<Result<Release, NoAnswer>>,
    steps: Vec<Step>,
    end: RefCell<Option<Result<(), Failure>>>,
    log: RefCell<Vec<String>>,
    kept: Vec<Kept>,
    local: Option<Local>,
}

fn build(name: &str) -> Kept {
    Kept::made_up(Build { version: OWN, local: Some(Local { name: name.into(), built: "2026-12-29T18:12:04Z".into() }) })
}

impl Updater for Pretend {
    fn this_copy(&self) -> Result<Version, WhyNot> {
        self.may.get()
    }
    fn latest(&self) -> Later<Result<Release, NoAnswer>> {
        self.log.borrow_mut().push("ask".into());
        freshcoat_desktop::now(self.answer.borrow().clone())
    }
    fn get(&self, release: Release, _: PathBuf, tell: Box<dyn Fn(Step)>) -> Later<Result<(), Failure>> {
        self.log.borrow_mut().push(format!("get {}", release.version));
        self.steps.iter().for_each(|step| tell(*step));
        let end = self.end.borrow_mut().take();
        Box::pin(async move {
            let _tell = tell;
            match end {
                Some(end) => end,
                None => std::future::pending().await,
            }
        })
    }
    fn local(&self) -> Option<Local> {
        self.local.clone()
    }
    fn kept(&self, _: PathBuf) -> Later<Vec<Kept>> {
        freshcoat_desktop::now(self.kept.clone())
    }
    fn switch(&self, to: Choice, _: PathBuf, _: Box<dyn Fn(Step)>) -> Later<Result<(), Failure>> {
        let to = if let Choice::Local(kept) = to { kept.build.to_string() } else { "stable".into() };
        self.log.borrow_mut().push(format!("switch {to}"));
        freshcoat_desktop::now(self.end.borrow_mut().take().unwrap_or(Err(Failure::NoRelease)))
    }
    fn leave(&self, _: &mut App) {
        self.log.borrow_mut().push("leave".into());
    }
}

impl Pretend {
    fn new(answer: Result<Release, NoAnswer>) -> Self {
        Self {
            may: Cell::new(Ok(OWN)),
            answer: RefCell::new(answer),
            steps: Vec::new(),
            end: RefCell::default(),
            log: RefCell::default(),
            kept: Vec::new(),
            local: None,
        }
    }

    fn log(&self) -> String {
        self.log.borrow().join(", ")
    }
}

struct Desk<'a> {
    cx: &'a mut TestAppContext,
    model: Entity<WallpaperModel>,
    updates: Entity<Updates>,
    updater: Rc<Pretend>,
}

impl<'a> Desk<'a> {
    fn new(updater: Pretend, cx: &'a mut TestAppContext) -> Self {
        cx.executor().allow_parking();
        let updater = Rc::new(updater);
        let model = cx.update(|cx| {
            freshcoat_model::init(cx);
            Fixture { has_mac_wallpapers: false, ..Fixture::default() }.model(cx)
        });
        let updates = cx.new(|cx| Updates::new(model.clone(), updater.clone(), cx));
        Self { cx, model, updates, updater }
    }

    /// Freshcoat starts again, as `own`.
    fn again(self, own: Version) -> Self {
        let Self { cx, model, updates, .. } = self;
        // Two of them would argue about the dot.
        drop(updates);
        cx.run_until_parked();
        let updater = Rc::new(Pretend { may: Cell::new(Ok(own)), ..Pretend::new(Err(NoAnswer::NoConnection)) });
        let updates = cx.new(|cx| Updates::new(model.clone(), updater.clone(), cx));
        Self { cx, model, updates, updater }
    }

    fn go<R>(&mut self, act: impl FnOnce(&mut Updates, &mut Context<Updates>) -> R) -> R {
        let done = self.updates.update(self.cx, act);
        self.cx.run_until_parked();
        done
    }

    fn passes(&mut self, seconds: u64) {
        self.cx.executor().advance_clock(Duration::from_secs(seconds));
        self.cx.run_until_parked();
    }

    fn sign(&mut self) -> Option<String> {
        self.model.read_with(self.cx, |model, _| model.newer_version().map(ToString::to_string))
    }

    fn getting(&mut self) -> Option<Getting> {
        self.updates.read_with(self.cx, |updates, _| updates.getting.clone())
    }
}

fn newer() -> Result<Release, NoAnswer> {
    Ok(Release::made_up(NEW, "- A new shape"))
}

#[test]
fn once_a_day() {
    let now = Date::from_second(1_800_000_000).unwrap();
    let ago = |seconds: i64| Some(Date::from_second(now.as_second() - seconds).unwrap());
    assert!(is_due(None, now) && is_due(ago(86_400), now) && is_due(ago(-60), now));
    assert!(!is_due(ago(0), now) && !is_due(ago(86_399), now));
}

#[gpui::test]
fn it_looks_by_itself_and_only_shows_a_dot(cx: &mut TestAppContext) {
    let mut desk = Desk::new(Pretend::new(newer()), cx);
    assert_eq!((desk.updater.log().as_str(), desk.sign()), ("", None));
    desk.passes(21);
    assert_eq!((desk.updater.log().as_str(), desk.sign()), ("ask", Some("0.5.1".into())));
    desk.passes(2 * 3600);
    assert_eq!(desk.updater.log(), "ask", "not again on the same day, and nothing is loaded by itself");
    assert_eq!(desk.getting(), None);

    let mut desk = desk.again(OWN);
    assert_eq!(desk.sign(), Some("0.5.1".into()), "still known after the next start");
    desk.passes(3600);
    assert_eq!(desk.updater.log(), "");
    assert_eq!(desk.again(NEW).sign(), None, "that is the version that runs now");
}

#[gpui::test]
fn it_can_be_told_not_to_look(cx: &mut TestAppContext) {
    let mut desk = Desk::new(Pretend::new(newer()), cx);
    desk.model.update(desk.cx, |model, cx| model.set_looks_for_updates(false, cx));
    desk.passes(2 * 3600);
    assert_eq!(desk.updater.log(), "");
    desk.go(|updates, cx| updates.ask(true, cx));
    assert_eq!(desk.updater.log(), "ask", "a click asks anyway");
    assert!(desk.go(|updates, _| updates.newer().is_some()));
    assert_eq!(desk.sign(), None, "and there is no dot");
    desk.model.update(desk.cx, |model, cx| model.set_looks_for_updates(true, cx));
    desk.cx.run_until_parked();
    assert_eq!(desk.sign(), Some("0.5.1".into()));
}

#[gpui::test]
fn no_answer_is_no_event(cx: &mut TestAppContext) {
    let mut desk = Desk::new(Pretend::new(Err(NoAnswer::NoConnection)), cx);
    desk.passes(21);
    assert_eq!(desk.go(|updates, _| (updates.asked, updates.last_asked())), (Asked::Before, None));
    desk.passes(3600);
    assert_eq!(desk.updater.log(), "ask, ask", "without a connection it tries again within the hour");
    desk.go(|updates, cx| updates.ask(true, cx));
    assert_eq!(desk.go(|updates, _| updates.asked), Asked::Not(NoAnswer::NoConnection), "a click gets an answer");

    *desk.updater.answer.borrow_mut() = Err(NoAnswer::Later);
    desk.passes(3600);
    desk.passes(3600);
    assert_eq!(desk.updater.log().matches("ask").count(), 4, "GitHub isn't asked again on a day it said no");
}

#[gpui::test]
fn while_there_is_no_release_nothing_is_said(cx: &mut TestAppContext) {
    let mut desk = Desk::new(Pretend::new(Err(NoAnswer::Nothing)), cx);
    // gpui's clock moves on, the date stays.
    (0..5).for_each(|_| desk.passes(3600));
    assert_eq!(desk.updater.log(), "ask", "once a day");
    let notice = desk.model.read_with(desk.cx, |model, _| model.notice().is_some());
    assert_eq!((desk.sign(), notice, desk.go(|updates, _| updates.asked)), (None, false, Asked::Before));
    desk.go(|updates, cx| updates.ask(true, cx));
    assert_eq!(desk.go(|updates, _| updates.asked), Asked::Not(NoAnswer::Nothing), "only who clicks is told");
}

#[gpui::test]
fn a_version_that_is_taken_back_is_gone(cx: &mut TestAppContext) {
    let mut desk = Desk::new(Pretend::new(newer()), cx);
    desk.go(|updates, cx| updates.ask(true, cx));
    *desk.updater.answer.borrow_mut() = Err(NoAnswer::Later);
    desk.go(|updates, cx| updates.ask(true, cx));
    assert_eq!(desk.sign(), Some("0.5.1".into()), "no answer changes nothing");
    *desk.updater.answer.borrow_mut() = Err(NoAnswer::Nothing);
    desk.go(|updates, cx| updates.ask(true, cx));
    assert_eq!(desk.sign(), None);
    *desk.updater.answer.borrow_mut() = Ok(Release::made_up(Version(0, 4, 9), ""));
    desk.go(|updates, cx| updates.ask(true, cx));
    assert_eq!((desk.sign(), desk.go(|updates, _| updates.asked)), (None, Asked::Answered), "an older one is none");
}

#[gpui::test]
fn one_click_gets_it(cx: &mut TestAppContext) {
    let steps = vec![Step::Loading(0.4), Step::Checking];
    let mut desk = Desk::new(Pretend { steps, end: RefCell::new(Some(Ok(()))), ..Pretend::new(newer()) }, cx);
    desk.go(|updates, cx| updates.get(cx));
    assert_eq!(desk.updater.log(), "", "there is nothing to get yet");
    desk.go(|updates, cx| updates.ask(true, cx));
    desk.go(|updates, cx| updates.get(cx));
    assert_eq!((desk.updater.log().as_str(), desk.getting()), ("ask, get 0.5.1, leave", Some(Getting::Leaving)));
    desk.go(|updates, cx| updates.get(cx));
    desk.go(|updates, cx| updates.ask(true, cx));
    assert_eq!(desk.updater.log(), "ask, get 0.5.1, leave", "nothing else begins while it ends");
}

#[gpui::test]
fn loading_can_be_stopped_and_putting_in_place_not(cx: &mut TestAppContext) {
    let mut desk = Desk::new(Pretend { steps: vec![Step::Loading(0.4)], ..Pretend::new(newer()) }, cx);
    desk.go(|updates, cx| updates.ask(true, cx));
    desk.go(|updates, cx| updates.get(cx));
    assert_eq!(desk.getting(), Some(Getting::On(Step::Loading(0.4))));
    desk.go(|updates, cx| updates.stop(cx));
    assert_eq!(desk.getting(), None);
    desk.go(|updates, cx| {
        updates.get(cx);
        updates.getting = Some(Getting::On(Step::Checking));
        updates.stop(cx);
    });
    assert!(desk.getting().is_some());
}

#[gpui::test]
fn what_fails_can_be_tried_again(cx: &mut TestAppContext) {
    let mut desk = Desk::new(Pretend { end: RefCell::new(Some(Err(Failure::BrokeOff))), ..Pretend::new(newer()) }, cx);
    desk.go(|updates, cx| updates.ask(true, cx));
    desk.go(|updates, cx| updates.get(cx));
    assert_eq!(desk.getting(), Some(Getting::Failed(Failure::BrokeOff)));
    assert_eq!(desk.updater.log(), "ask, get 0.5.1, ask", "the page may have changed");
    *desk.updater.end.borrow_mut() = Some(Ok(()));
    desk.go(|updates, cx| updates.get(cx));
    assert_eq!(desk.getting(), Some(Getting::Leaving));
}

#[gpui::test]
fn a_version_that_did_not_start_is_not_praised_again(cx: &mut TestAppContext) {
    let mut desk = Desk::new(Pretend::new(newer()), cx);
    desk.go(|updates, cx| updates.ask(true, cx));
    let mut desk = desk.again(OWN);
    desk.go(|updates, cx| updates.arrive(Came::Back { to: NEW.into(), why: "It didn’t open".into() }, cx));
    assert_eq!(desk.sign(), None);
    let mut desk = desk.again(OWN);
    assert_eq!(desk.go(|updates, _| updates.went_back().map(str::to_owned)), Some("It didn’t open".into()), "Settings still says why");
    *desk.updater.answer.borrow_mut() = Ok(Release::made_up(Version(0, 5, 2), ""));
    desk.go(|updates, cx| updates.ask(true, cx));
    assert_eq!((desk.sign(), desk.go(|updates, _| updates.went_back().is_none())), (Some("0.5.2".into()), true));
}

#[gpui::test]
fn a_copy_that_leaves_itself_alone_asks_nobody(cx: &mut TestAppContext) {
    let mut desk = Desk::new(Pretend { may: Cell::new(Err(WhyNot::OwnBuild)), ..Pretend::new(newer()) }, cx);
    desk.passes(2 * 3600);
    desk.go(|updates, cx| updates.ask(true, cx));
    desk.go(|updates, cx| updates.get(cx));
    assert_eq!((desk.updater.log().as_str(), desk.sign()), ("", None));
}

#[gpui::test]
fn a_copy_that_was_moved_meanwhile_says_so_and_loads_nothing(cx: &mut TestAppContext) {
    let mut desk = Desk::new(Pretend::new(newer()), cx);
    desk.go(|updates, cx| updates.ask(true, cx));
    desk.updater.may.set(Err(WhyNot::Elsewhere));
    desk.go(|updates, cx| updates.get(cx));
    assert_eq!((desk.updater.log().as_str(), desk.getting(), desk.sign()), ("ask", None, None));
    assert_eq!(desk.go(|updates, _| updates.why_not), Some(WhyNot::Elsewhere));
}

#[gpui::test]
fn an_answer_that_comes_after_the_click_changes_nothing(cx: &mut TestAppContext) {
    let mut desk = Desk::new(Pretend { steps: vec![Step::Loading(0.4)], ..Pretend::new(newer()) }, cx);
    desk.go(|updates, cx| updates.ask(true, cx));
    *desk.updater.answer.borrow_mut() = Err(NoAnswer::Nothing);
    desk.go(|updates, cx| {
        updates.ask(true, cx);
        updates.get(cx);
    });
    assert_eq!(desk.getting(), Some(Getting::On(Step::Loading(0.4))));
    assert_eq!(desk.go(|updates, _| (updates.asked, updates.newer().is_some())), (Asked::Before, true));
}

#[gpui::test]
fn versions_are_only_offered_where_somebody_builds_them(cx: &mut TestAppContext) {
    let mut desk = Desk::new(Pretend { kept: vec![Kept::made_up(OWN.into())], ..Pretend::new(newer()) }, cx);
    desk.cx.run_until_parked();
    assert!(!desk.go(|updates, _| updates.has_choice()), "a release alone is no choice");
    desk.go(|updates, cx| updates.switch(Choice::Stable, cx));
    assert_eq!(desk.updater.log(), "");
}

#[gpui::test]
fn another_version_takes_its_place(cx: &mut TestAppContext) {
    let end = RefCell::new(Some(Ok(())));
    let mut desk = Desk::new(Pretend { kept: vec![build("main · a")], end, ..Pretend::new(newer()) }, cx);
    desk.cx.run_until_parked();
    desk.go(|updates, cx| updates.switch(Choice::Local(build("main · a")), cx));
    assert_eq!((desk.updater.log().as_str(), desk.getting()), ("switch main · a, leave", Some(Getting::Leaving)));
    assert!(desk.go(|updates, _| updates.getting_newer().is_none()), "it isn't what the page offers as new");
    desk.go(|updates, cx| updates.switch(Choice::Stable, cx));
    assert_eq!(desk.updater.log(), "switch main · a, leave", "one at a time");
}

#[gpui::test]
fn a_local_build_asks_nobody_and_finds_its_way_back(cx: &mut TestAppContext) {
    let (kept, own) = (vec![Kept::made_up(OWN.into()), build("main · a")], build("main · b"));
    let may = Cell::new(Err(WhyNot::Local));
    let mut desk = Desk::new(Pretend { may, kept, local: own.build.local.clone(), ..Pretend::new(newer()) }, cx);
    desk.passes(2 * 3600);
    let names = |updates: &mut Updates, _: &mut Context<Updates>| updates.builds().map(|kept| kept.build.to_string()).collect::<Vec<_>>();
    assert_eq!(desk.go(names), ["main · b", "main · a"], "the one that runs is there too");
    assert_eq!((desk.updater.log().as_str(), desk.go(|updates, _| updates.stable())), ("", Some(OWN)));
    desk.go(|updates, cx| updates.switch(Choice::Stable, cx));
    assert_eq!((desk.updater.log().as_str(), desk.getting()), ("switch stable", Some(Getting::Failed(Failure::NoRelease))));

    desk.go(|updates, cx| updates.arrive(Came::Back { to: build("main · a").build, why: "It didn’t open".into() }, cx));
    assert_eq!(desk.go(|updates, _| updates.memory.went_back.clone()), None, "that is for releases");
}
