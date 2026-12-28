//! Who hides and comes back, in which order.

use std::rc::Rc;

use freshcoat_desktop::TryOnProblem;
use freshcoat_kit::{Recipe, Showing};
use freshcoat_model::TryThis;
use freshcoat_screens::{
    Moment, RecordingBackstage, TryOnSession, init_with,
    try_on::{End, current},
};
use gpui::{AppContext, AsyncApp, Empty, WindowHandle, WindowOptions};

use crate::{
    desk::{Desk, HALO, POSTERS, Session, fresh, starter},
    tests,
};

tests!(
    windows_go_and_come_back_in_order,
    every_page_reaches_it_through_the_model,
    what_a_page_gives_arrives,
    what_ends_it_from_outside,
    a_picture_that_cannot_be_put_back_is_offered_to_set,
    behind_a_full_screen_app_nothing_is_offered,
    its_own_full_screen_is_left_and_entered_again,
    a_window_stuck_in_full_screen_stays,
    full_screen_is_left_for_nothing_when_it_cannot_be_put_back,
    another_one_takes_its_place,
    setting_something_else_brings_the_windows_back,
    // Last: nothing hears of quitting a second time.
    quitting_brings_the_others_back_while_it_closes,
);

const AWAY: [&str; 2] = ["hide others", "take off"];
const BACK: [&str; 2] = ["bring others back", "bring back"];

struct Stage {
    desk: Desk,
    backstage: Rc<RecordingBackstage>,
    home: WindowHandle<Empty>,
}

impl Drop for Stage {
    fn drop(&mut self) {
        self.home.update(&mut self.desk.cx.clone(), |_, window, _| window.remove_window()).ok();
    }
}

impl Stage {
    async fn new(cx: AsyncApp) -> Self {
        let backstage = Rc::new(RecordingBackstage::default());
        cx.update(|cx| init_with(backstage.clone(), cx));
        let options = WindowOptions { show: false, focus: false, ..Default::default() };
        let home = cx.update(|cx| cx.open_window(options, |_, cx| cx.new(|_| Empty))).await.expect("a window");
        Self { desk: Desk::new(cx), backstage, home }
    }

    fn try_on(&self, recipe: Recipe) {
        let (this, model) = (TryThis::new(recipe, "Fresh"), self.desk.model.clone());
        self.home.update(&mut self.desk.cx.clone(), |_, window, cx| freshcoat_model::try_on(this, &model, window, cx)).expect("a window");
    }

    fn session(&self) -> Option<Session> {
        self.desk.cx.update(|cx| current(cx)).map(|session| Session::of(session, self.desk.cx.clone()))
    }

    fn acts(&self) -> Vec<&'static str> {
        self.backstage.acts.borrow().clone()
    }

    async fn until_acts(&self, wanted: &[&[&str]]) {
        let wanted = wanted.concat();
        self.desk.until(|| self.backstage.acts.borrow().len() >= wanted.len()).await;
        assert_eq!(self.acts(), wanted);
    }

    /// The try-on is up and the windows are away.
    async fn up(&self) -> Session {
        self.try_on(fresh());
        self.until_acts(&[&AWAY]).await;
        self.session().expect("a session")
    }
}

async fn windows_go_and_come_back_in_order(cx: AsyncApp) {
    let stage = Stage::new(cx).await;
    let session = stage.up().await;
    assert_eq!((stage.desk.tried(), session.end()), (Some(fresh()), None));
    session.go(TryOnSession::escape);
    stage.until_acts(&[&AWAY, &BACK]).await;
    stage.desk.until(|| stage.session().is_none()).await;
    assert_eq!((stage.desk.tried(), stage.desk.shows()), (None, Some(Showing::Collection(HALO.into()))));
    // And once more, now that it is all put away.
    stage.try_on(fresh());
    stage.until_acts(&[&AWAY, &BACK, &AWAY]).await;
}

async fn every_page_reaches_it_through_the_model(cx: AsyncApp) {
    let stage = Stage::new(cx).await;
    let (halo, model) = (starter("starter-ice-halo"), stage.desk.model.clone());
    let recipe = halo.recipe.clone();
    stage
        .home
        .update(&mut stage.desk.cx.clone(), |_, window, cx| freshcoat_model::try_on_recipe(&recipe, &model, window, cx))
        .expect("a window");
    stage.until_acts(&[&AWAY]).await;
    let look = stage.session().expect("a session").read(|session| session.look().clone());
    assert_eq!((look.name, look.picture), (halo.name, Some(halo.id)));
}

async fn what_a_page_gives_arrives(cx: AsyncApp) {
    let stage = Stage::new(cx).await;
    let (halo, model) = (starter("starter-ice-halo"), stage.desk.model.clone());
    let this = TryThis { others: vec![(halo.name.clone(), halo.recipe.clone())], ..TryThis::new(fresh(), "From the wall") };
    stage.home.update(&mut stage.desk.cx.clone(), |_, window, cx| freshcoat_model::try_on(this, &model, window, cx)).expect("a window");
    stage.until_acts(&[&AWAY]).await;
    let looks = stage.session().expect("a session").read(|session| session.looks().to_vec());
    let names: Vec<_> = looks.iter().map(|look| (look.name.as_str(), look.picture.as_deref())).collect();
    assert_eq!(names, [("From the wall", None), (halo.name.as_str(), Some(halo.id.as_str()))]);
}

async fn what_ends_it_from_outside(cx: AsyncApp) {
    for (moment, gone) in [(Moment::Sleeps, None), (Moment::WindowIsBack, None), (Moment::DisplaysChanged, Some("a"))] {
        let stage = Stage::new(cx.clone()).await;
        let session = stage.up().await;
        if let Some(gone) = gone {
            stage.desk.unplug(gone);
        }
        stage.backstage.say(moment);
        stage.until_acts(&[&AWAY, &BACK]).await;
        assert_eq!((session.end(), stage.desk.tried()), (Some(End::PutBack), None), "{moment:?}");
    }
}

async fn a_picture_that_cannot_be_put_back_is_offered_to_set(cx: AsyncApp) {
    for problem in [TryOnProblem::MovingLandscape, TryOnProblem::Unnamed, TryOnProblem::FileIsGone] {
        let stage = Stage::new(cx.clone()).await;
        stage.desk.driver.try_on_problem.set(Some(problem));
        stage.try_on(fresh());
        assert!(stage.session().is_none() && stage.acts().is_empty() && stage.desk.tried().is_none());
        assert_eq!(stage.desk.notice(), Some(problem.to_string()));
        stage.desk.go(|model, cx| model.perform_notice(cx));
        let made = stage.desk.read(|model| model.picture_like(&fresh()).cloned()).expect("it is kept");
        assert_eq!((made.name.as_str(), stage.desk.shows()), ("Fresh", Some(Showing::Picture(made.id.clone()))));
        assert_eq!(stage.desk.notice().as_deref(), Some("Fresh is on every display. Slow Halo stopped."));
    }
}

async fn behind_a_full_screen_app_nothing_is_offered(cx: AsyncApp) {
    let stage = Stage::new(cx).await;
    stage.desk.driver.try_on_problem.set(Some(TryOnProblem::FullScreen));
    stage.try_on(fresh());
    assert_eq!(stage.desk.notice(), Some(TryOnProblem::FullScreen.to_string()));
    stage.desk.go(|model, cx| model.perform_notice(cx));
    assert!(stage.acts().is_empty() && stage.desk.shows() == Some(Showing::Collection(HALO.into())));
}

async fn its_own_full_screen_is_left_and_entered_again(cx: AsyncApp) {
    let stage = Stage::new(cx).await;
    stage.backstage.full_screen.set(true);
    stage.try_on(fresh());
    stage.until_acts(&[&["toggle full screen"], &AWAY]).await;
    stage.session().expect("a session").go(TryOnSession::put_back);
    stage.until_acts(&[&["toggle full screen"], &AWAY, &BACK, &["toggle full screen"]]).await;
    assert!(stage.backstage.full_screen.get());
}

async fn a_window_stuck_in_full_screen_stays(cx: AsyncApp) {
    let stage = Stage::new(cx).await;
    stage.backstage.full_screen.set(true);
    stage.backstage.is_stuck.set(true);
    stage.try_on(fresh());
    stage.desk.until(|| stage.desk.notice().is_some_and(|notice| notice.contains("didn't leave full screen"))).await;
    assert_eq!((stage.acts(), stage.desk.tried()), (vec!["toggle full screen"], None));
    stage.backstage.is_stuck.set(false);
    stage.backstage.full_screen.set(false);
    stage.try_on(fresh());
    stage.until_acts(&[&["toggle full screen"], &AWAY]).await;
}

async fn full_screen_is_left_for_nothing_when_it_cannot_be_put_back(cx: AsyncApp) {
    let stage = Stage::new(cx).await;
    stage.backstage.full_screen.set(true);
    stage.desk.driver.try_on_problem.set(Some(TryOnProblem::FullScreen));
    stage.try_on(fresh());
    // Only behind the window the engine sees what is on.
    stage.desk.driver.try_on_problem.set(Some(TryOnProblem::MovingLandscape));
    stage.until_acts(&[&["toggle full screen"; 2]]).await;
    stage.desk.until(|| stage.desk.notice() == Some(TryOnProblem::MovingLandscape.to_string())).await;
    assert!(stage.desk.tried().is_none() && stage.backstage.full_screen.get());
}

async fn another_one_takes_its_place(cx: AsyncApp) {
    let stage = Stage::new(cx).await;
    let first = stage.up().await;
    let next = starter("starter-ice-halo").recipe;
    stage.try_on(next.clone());
    let second = stage.session().expect("a session");
    assert_eq!((first.end(), second.end(), stage.desk.tried()), (Some(End::Overtaken), None, Some(next)));
    assert_eq!(stage.acts(), AWAY);
    second.go(TryOnSession::put_back);
    stage.until_acts(&[&AWAY, &BACK]).await;
    assert_eq!((stage.desk.tried(), stage.desk.shows()), (None, Some(Showing::Collection(HALO.into()))));
}

async fn setting_something_else_brings_the_windows_back(cx: AsyncApp) {
    let stage = Stage::new(cx).await;
    let session = stage.up().await;
    stage.desk.go(|model, cx| model.set(Showing::Collection(POSTERS.into()), None, cx));
    stage.until_acts(&[&AWAY, &BACK]).await;
    assert_eq!((session.end(), stage.desk.shows()), (Some(End::Overtaken), Some(Showing::Collection(POSTERS.into()))));
}

async fn quitting_brings_the_others_back_while_it_closes(cx: AsyncApp) {
    let stage = Stage::new(cx).await;
    let session = stage.up().await;
    session.go(TryOnSession::put_back);
    stage.desk.cx.update(|cx| cx.shutdown());
    assert_eq!(stage.acts(), [&AWAY[..], &BACK[..1]].concat());
}
