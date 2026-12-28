//! What the tools say of the desktop, and what they leave in the settings.

use freshcoat_home::{
    Tool,
    tools::library::{Facts, Hold},
};
use freshcoat_kit::{DesktopState, DesktopStatus, DesktopStatusDisplay, DisplayInfo, Mode, Showing};
use freshcoat_model::fixtures::Fixture;
use gpui::AsyncApp;

use crate::{stand::Stand, tests};

tests![
    the_tool_is_remembered_once_it_stands,
    a_tool_that_was_passed_is_not_remembered,
    it_says_what_is_on_and_until_when,
    with_one_for_each_display_it_names_the_main_one,
    nothing_is_set,
    what_went_wrong_is_short_in_the_strip,
    a_single_picture_has_nothing_to_skip_to,
    what_is_on_can_stay_and_go_on,
    what_was_on_before_comes_back,
    what_was_left_alone_can_go_on,
    a_deleted_one_says_that_its_picture_stays,
];

fn facts(stand: &Stand) -> Facts {
    stand.draw();
    stand.page(|page, _| page.tools().library.facts.clone())
}

fn remembered(stand: &Stand) -> Option<Tool> {
    stand.go(|model, _| model.home_tool().and_then(Tool::from_key))
}

async fn the_tool_is_remembered_once_it_stands(cx: AsyncApp) {
    let stand = Stand::new(cx.clone()).await;
    assert_eq!((stand.open(), remembered(&stand)), (Tool::Shuffle, None));
    stand.page(|page, cx| page.open_tool(Tool::Library, cx));
    stand.draw();
    assert_eq!(remembered(&stand), None);
    stand.until("the tool to settle", |stand| remembered(stand).is_some()).await;
    assert_eq!(remembered(&stand), Some(Tool::Library));
    let again = Stand::on(stand.model.clone(), cx).await;
    assert_eq!(again.open(), Tool::Library);
}

async fn a_tool_that_was_passed_is_not_remembered(cx: AsyncApp) {
    let stand = Stand::new(cx).await;
    stand.page(|page, cx| page.open_tool(Tool::Library, cx));
    stand.draw();
    stand.page(|page, cx| page.open_tool(Tool::Shuffle, cx));
    stand.until("everything to rest", |stand| !stand.page(|page, _| page.tools().is_swinging())).await;
    assert_eq!(remembered(&stand), None);
}

async fn it_says_what_is_on_and_until_when(cx: AsyncApp) {
    let stand = Stand::new(cx).await;
    let facts = facts(&stand);
    let next = facts.next.first().expect("a next one");
    let time = next.time.clone().expect("a time");
    assert_eq!(facts.strip(false), format!("Blue Hour, until {time}"));
    assert_eq!(facts.strip(true), format!("Until {time}"));
    assert_eq!(facts.line(), format!("on your desktop until {time}"));
    assert!(facts.can_skip && facts.next.len() == 3);
    stand.page(|page, cx| page.skip(cx));
    let after = self::facts(&stand);
    assert_eq!(after.look.as_ref(), Some(&next.recipe));
}

async fn with_one_for_each_display_it_names_the_main_one(cx: AsyncApp) {
    let stand = Stand::new(cx).await;
    let (main, other) = stand.go(|model, _| {
        let main = model.main_display();
        let is_other = |display: &&DisplayInfo| display.id != main.id;
        (main.clone(), model.displays().iter().find(is_other).expect("another display").id.clone())
    });
    stand.go(|model, cx| model.set(Showing::Collection("starter-coats".into()), Some(&other), cx));
    let facts = facts(&stand);
    assert_eq!(facts.title, "Blue Hour");
    assert!(facts.line().starts_with(&main.name), "{}", facts.line());
}

async fn nothing_is_set(cx: AsyncApp) {
    let model = cx.update(|cx| Fixture { showing: None, has_mac_wallpapers: false, ..Fixture::default() }.model(cx));
    cx.update(|cx| {
        model.update(cx, |model, cx| {
            let state = DesktopState { place: model.state().place.clone(), ..DesktopState::default() };
            model.folder.save_state(&state).expect("the state");
            model.refresh(cx);
        });
    });
    let stand = Stand::on(model, cx).await;
    let facts = facts(&stand);
    assert!(!facts.on.is_set && facts.next.is_empty() && !facts.can_skip);
    assert_eq!((facts.strip(false), facts.nothing()), ("Nothing is on yet".into(), "Nothing from Freshcoat is on your desktop yet".into()));
    // There is still something to see: the first collection's picture.
    assert!(facts.look.is_some());
}

async fn what_went_wrong_is_short_in_the_strip(cx: AsyncApp) {
    let stand = Stand::new(cx).await;
    let problem = "macOS didn't take the picture";
    stand.go(|model, cx| {
        let shown = DesktopStatusDisplay { problem: Some(problem.into()), ..Default::default() };
        let displays = [(model.main_display().id, shown)].into();
        model.folder.save_status(&DesktopStatus::new(displays, model.now())).expect("the status");
        model.refresh(cx);
    });
    let facts = facts(&stand);
    assert_eq!((facts.strip(false), facts.strip(true)), ("That didn't work".into(), "That didn't work".into()));
    assert_eq!(facts.line(), problem);
}

async fn a_single_picture_has_nothing_to_skip_to(cx: AsyncApp) {
    let stand = Stand::new(cx).await;
    stand.go(|model, cx| model.set(Showing::Picture("starter-tide".into()), None, cx));
    let facts = facts(&stand);
    assert_eq!((facts.title.as_ref(), facts.line()), ("Tide", "on your desktop until you change it".into()));
    assert_eq!((facts.strip(false), facts.strip(true)), ("Tide".into(), "Until you change it".into()));
    assert!(!facts.can_skip && facts.next.is_empty());
    stand.go(|model, cx| {
        model.set(Showing::Collection("starter-coats".into()), None, cx);
        model.set_mode(Mode::Single, None, cx);
    });
    assert!(!self::facts(&stand).can_skip);
}

async fn what_is_on_can_stay_and_go_on(cx: AsyncApp) {
    let stand = Stand::new(cx).await;
    assert_eq!(facts(&stand).hold, Hold::Stay);
    stand.go(|model, cx| model.stay(None, cx));
    let stays = facts(&stand);
    assert_eq!((stays.hold, stays.line()), (Hold::GoOn, "on your desktop until you go on".into()));
    assert!(stays.next.is_empty());
    stand.go(|model, cx| model.go_on(None, cx));
    assert_eq!(facts(&stand).hold, Hold::Stay);
    stand.go(|model, cx| model.set(Showing::Picture("starter-tide".into()), None, cx));
    assert_eq!(facts(&stand).hold, Hold::Nothing);
}

async fn what_was_on_before_comes_back(cx: AsyncApp) {
    let stand = Stand::new(cx).await;
    let first = facts(&stand);
    stand.go(|model, cx| model.set(Showing::Picture("starter-tide".into()), None, cx));
    let after = facts(&stand);
    let (to, name) = after.back.clone().expect("a way back");
    assert_eq!((name, after.before.len()), (first.title.clone(), 1));
    assert!(stand.go(|model, cx| model.go_back(&to, cx)));
    let again = facts(&stand);
    assert_eq!(again.title, first.title);
    // Something comes next again, so that is what stands there.
    assert!(again.before.is_empty() && again.next.len() == 3);
}

async fn what_was_left_alone_can_go_on(cx: AsyncApp) {
    let stand = Stand::new(cx).await;
    let title = facts(&stand).title;
    stand.go(|model, cx| model.stop(cx));
    let left = facts(&stand);
    assert_eq!((left.title.clone(), left.again.clone(), left.strip(false)), (title.clone(), Some(title.clone()), "Left alone".into()));
    assert!(left.look.is_some() && !left.can_skip && left.hold == Hold::Nothing);
    stand.go(|model, cx| model.go_on_again(cx));
    let on = facts(&stand);
    assert!(on.on.is_set && on.left.is_none() && on.title == title);
}

async fn a_deleted_one_says_that_its_picture_stays(cx: AsyncApp) {
    let stand = Stand::new(cx).await;
    stand.go(|model, cx| {
        model.set(Showing::Picture("starter-tide".into()), None, cx);
        let tide = model.picture("starter-tide").expect("Tide").clone();
        model.delete_picture(&tide, cx);
    });
    let left = facts(&stand);
    assert_eq!((left.title.as_ref(), left.strip(false)), ("Tide", "Still up".into()));
    assert_eq!(left.nothing(), "Tide is deleted. It is still up");
    assert!(left.look.is_some() && left.again.is_none() && left.back.is_some());
}
