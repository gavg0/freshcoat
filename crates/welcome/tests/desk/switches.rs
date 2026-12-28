use std::time::Duration;

use freshcoat_desktop::LoginItemStatus as Status;
use gpui::AsyncApp;

use crate::stand::Stand;

crate::tests![
    macos_is_asked_when_they_come,
    nobody_asks_while_the_window_is_hidden,
    open_at_login_switches_and_comes_back,
    what_macos_refuses_is_said,
    the_lock_screen_moves_or_rests,
];

fn seen(stand: &Stand) -> Status {
    stand.desk(|desk, cx| desk.switches().read(cx).status())
}

fn come(stand: &Stand) {
    stand.desk(|desk, cx| desk.switches().clone().update(cx, |switches, cx| switches.show(true, cx)));
    window_seen(stand, true);
}

/// The one of a test is never shown, and macOS says so sooner or later.
fn window_seen(stand: &Stand, is_seen: bool) {
    stand.desk(|desk, cx| desk.switches().clone().update(cx, |switches, cx| switches.window_seen(is_seen, cx)));
}

fn press(stand: &Stand, on: bool) {
    stand.desk(|desk, cx| desk.switches().clone().update(cx, |switches, cx| switches.open_at_login(on, cx)));
}

async fn macos_is_asked_when_they_come(cx: AsyncApp) {
    for status in [Status::On, Status::NeedsApproval, Status::Unknown] {
        let stand = Stand::new(None, cx.clone()).await;
        stand.login.status.set(status);
        assert_eq!(seen(&stand), Status::Off, "not before");
        come(&stand);
        assert_eq!(seen(&stand), status);
    }
}

async fn nobody_asks_while_the_window_is_hidden(cx: AsyncApp) {
    let stand = Stand::new(None, cx.clone()).await;
    come(&stand);
    window_seen(&stand, false);
    stand.login.status.set(Status::On);
    // Longer than from one look to the next.
    cx.background_executor().timer(Duration::from_millis(5500)).await;
    assert_eq!(seen(&stand), Status::Off);
    come(&stand);
    assert_eq!(seen(&stand), Status::On);
}

async fn open_at_login_switches_and_comes_back(cx: AsyncApp) {
    let stand = Stand::new(None, cx).await;
    come(&stand);
    press(&stand, true);
    assert_eq!((seen(&stand), stand.login.status.get()), (Status::On, Status::On));
    press(&stand, false);
    assert_eq!((seen(&stand), stand.login.status.get()), (Status::Off, Status::Off));
    assert_eq!(stand.notice(), None);
}

async fn what_macos_refuses_is_said(cx: AsyncApp) {
    let stand = Stand::new(None, cx).await;
    stand.login.refuses.set(true);
    come(&stand);
    press(&stand, true);
    assert_eq!(seen(&stand), Status::Off);
    assert_eq!(stand.notice(), Some(("macOS didn't change that: Operation not permitted".to_owned(), true)));
}

async fn the_lock_screen_moves_or_rests(cx: AsyncApp) {
    let stand = Stand::new(None, cx).await;
    assert!(!stand.read(|model| model.moves_on_lock_screen()), "not until somebody wants it");
    for moves in [true, false] {
        stand.desk(|desk, cx| desk.switches().clone().update(cx, |switches, cx| switches.move_on_lock_screen(moves, cx)));
        assert_eq!((stand.read(|model| model.moves_on_lock_screen()), stand.driver.moves_on_lock_screen.get()), (moves, Some(moves)));
    }
}
