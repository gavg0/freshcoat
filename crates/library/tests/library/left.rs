//! What stays on the desktop without being on, what stays because you said so, and what lost its photo.

use freshcoat_kit::{DesktopState, Mode, PhotoBase, Showing};
use freshcoat_library::{Hold, Still, What};
use freshcoat_model::{LockScreenNow, LockScreenPicture, LockScreenState, LoopState, PhotoInHand};
use gpui::AsyncApp;

use crate::{stand::Stand, tests};

tests!(
    left_alone_and_on_again,
    deleted_and_back_to_the_one_before,
    nothing_was_ever_on,
    staying_and_going_on,
    one_whose_photo_is_missing,
    only_the_display_that_stands_still_says_so,
);

fn line(stand: &Stand) -> String {
    stand.page(|page, _| page.shown().state.line.clone())
}

async fn left_alone_and_on_again(cx: AsyncApp) {
    let stand = Stand::new(1, cx);
    let up = stand.page(|page, _| page.shown().recipe.clone());
    stand.go(|model, cx| model.stop(cx));
    let (what, title, recipe) = stand.page(|page, _| (page.shown().what, page.shown().title.clone(), page.shown().recipe.clone()));
    assert_eq!((what, title.as_str(), recipe), (What::Left, "Desk", up), "its last picture stays, under its name");
    assert_eq!(line(&stand), "Left alone since today");
    assert_eq!(stand.page(|page, _| page.shown().again.clone()).as_deref(), Some("Desk"));
    assert_eq!(stand.page(|page, _| page.shown().state.hold), Hold::Nothing);
    stand.go(|model, cx| model.go_on_again(cx));
    assert_eq!(stand.what(), (What::On, Some(stand.desk())));
    assert_eq!(stand.page(|page, _| page.shown().again.clone()), None);
}

async fn deleted_and_back_to_the_one_before(cx: AsyncApp) {
    let stand = Stand::new(1, cx);
    let late = stand.go(|model, cx| {
        let late = model.new_collection("Late", stand.ids[4..7].to_vec(), Mode::Interval, cx).id;
        model.put_on(Showing::Collection(late.clone()), None, cx);
        late
    });
    assert!(stand.page(|page, _| page.shown().back.is_some()));
    stand.go(|model, cx| model.delete_collection(&late, cx));
    assert_eq!(stand.page(|page, _| page.shown().back.clone()).map(|(_, name)| name).as_deref(), Some("Desk"));
    let shown = stand.page(|page, _| (page.shown().what, page.shown().title.clone(), page.shown().recipe.is_some()));
    assert_eq!(shown, (What::Left, "Late".to_owned(), true));
    assert_eq!(line(&stand), "Deleted. Its last picture is still up");
    stand.page(|page, cx| page.go_back(cx));
    assert_eq!(stand.what(), (What::On, Some(stand.desk())));
}

async fn nothing_was_ever_on(cx: AsyncApp) {
    let stand = Stand::new(1, cx);
    stand.go(|model, cx| {
        model.folder.save_state(&DesktopState::default()).unwrap();
        model.refresh(cx);
    });
    let shown = stand.page(|page, _| page.shown().clone());
    assert_eq!((shown.what, shown.recipe, shown.again), (What::Nothing, None, None));
    assert!(shown.title.ends_with("yet") && shown.first.is_some(), "one button, and it does something");
}

async fn staying_and_going_on(cx: AsyncApp) {
    let stand = Stand::new(1, cx);
    let before = stand.whole();
    let hold = || stand.page(|page, _| page.shown().state.hold);
    let times = || stand.page(|page, _| page.shown().next.iter().filter(|tile| tile.time.is_some()).count());
    assert_eq!((hold(), times()), (Hold::Stay, 3));
    stand.page(|page, cx| page.hold(Hold::Stay, cx));
    assert_eq!((hold(), times()), (Hold::GoOn, 0), "nothing comes by itself any more");
    assert_eq!(line(&stand), "On your desktop until you go on");
    stand.page(|page, cx| page.hold(Hold::GoOn, cx));
    assert_eq!((hold(), times()), (Hold::Stay, 3));
    stand.page(|page, cx| page.hold(Hold::Stay, cx));
    stand.undo();
    assert_eq!((hold(), stand.whole().collections), (Hold::Stay, before.collections));
    // One picture has nothing to go on with.
    stand.go(|model, cx| model.set(stand.picture(6), None, cx));
    assert_eq!(hold(), Hold::Nothing);
}

async fn one_whose_photo_is_missing(cx: AsyncApp) {
    let stand = Stand::new(1, cx);
    let lost = stand.go(|model, cx| {
        let hand = PhotoInHand::new(PhotoBase::mac("Not on this Mac"), "Lone tree");
        model.keep_photo(&hand, cx).id
    });
    stand.pick(&Showing::Picture(lost.clone()));
    let shown = stand.page(|page, _| page.shown().clone());
    assert!(shown.is_missing && shown.state.is_problem);
    assert_eq!((shown.title.as_str(), shown.state.line.as_str()), ("Lone tree", "Its photo isn't on this Mac any more"));
    stand.page(|page, cx| page.pick(None, cx));
    let around = stand.go(|model, cx| {
        let around = model.new_collection("Around", vec![lost.clone(), stand.ids[0].clone(), stand.ids[1].clone()], Mode::Interval, cx).id;
        model.set(Showing::Collection(around.clone()), None, cx);
        around
    });
    let shown = stand.page(|page, _| page.shown().clone());
    assert_eq!(shown.showing, Some(Showing::Collection(around)));
    assert!(shown.is_missing);
    assert_eq!(shown.state.hold, Hold::Nothing, "nobody wants to stay with that");
}

async fn only_the_display_that_stands_still_says_so(cx: AsyncApp) {
    let stand = Stand::new(3, cx);
    stand.page(|page, cx| page.set_each(true, cx));
    let still = |display: &str| stand.read(|model| Still::of(model, Some(display)));
    assert!(["mbp", "studio", "38"].iter().all(|id| still(id).is_none()), "it isn't meant to move");
    let take = |taken: &'static [&'static str]| {
        stand.go(|model, cx| {
            let pictures = model.displays().iter().map(|display| LockScreenPicture {
                display: display.id.clone(),
                still: "/up.heic".into(),
                recipe: model.showing(Some(&display.id)).and_then(|now| model.recipe(&now.slot)),
                movement: LoopState::Still,
                is_declined: taken.contains(&display.id.as_str()),
                other_app: None,
            });
            let now = LockScreenNow { state: LockScreenState::On { playing: false }, pictures: pictures.collect(), ..Default::default() };
            stand.driver.say_lock_screen(now);
            model.set_moves_on_lock_screen(true, cx);
            model.refresh(cx);
        });
    };
    take(&["studio"]);
    let one = still("studio").expect("it says so");
    assert!(one.can_use_again() && one.words()[0].contains("Studio Display"), "{:?}", one.words());
    assert!(still("mbp").is_none() && still("38").is_none());
    take(&[]);
    stand.until(|| still("studio").is_none()).await;
}
