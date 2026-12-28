use std::{thread::sleep, time::Duration};

use freshcoat_kit::Samples;
use freshcoat_model::fixtures::{self, Fixture};
use gpui::{AppContext, FileDropEvent, TestAppContext, point, size};

use super::*;

#[gpui::test]
fn the_page_that_asks_for_a_photo_takes_one(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    cx.update(freshcoat_ui::init);
    freshcoat_render::set_up();
    let (page, cx) = cx.add_window_view(|window, cx| {
        let model = Fixture { has_mac_wallpapers: false, ..Default::default() }.model(cx);
        let navigator = cx.new(Navigator::new);
        navigator.update(cx, |navigator, cx| navigator.open(Route::Photo, cx));
        PhotoPage::new(model, navigator, window, cx)
    });
    cx.simulate_resize(size(px(1440.0), px(900.0)));
    let model = page.read_with(cx, |page, _| page.around.model.clone());
    let file = model.read_with(cx, |model, _| {
        assert!(model.photo_in_hand.is_none());
        let file = model.folder.root.join("Walk.heic");
        fixtures::photo_file(model, &Samples::pictures()[0].id, &file).expect("a photo");
        file
    });

    let position = point(px(700.0), px(400.0));
    cx.simulate_event(FileDropEvent::Entered { position, paths: ExternalPaths(vec![file].into()) });
    for _ in 0..3 {
        cx.simulate_event(FileDropEvent::Pending { position });
        sleep(Duration::from_millis(40));
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
    cx.simulate_event(FileDropEvent::Submit { position });
    for _ in 0..100 {
        cx.run_until_parked();
        if model.read_with(cx, |model, _| model.photo_in_hand.is_some()) {
            break;
        }
        sleep(Duration::from_millis(50));
    }
    assert!(model.read_with(cx, |model, _| model.photo_in_hand.is_some()), "nobody took it");

    // Covered by the Studio it stays in hand, and goes once the wall is closed.
    let navigator = page.read_with(cx, |page, _| page.around.navigator.clone());
    navigator.update(cx, |navigator, cx| navigator.open(Route::Studio, cx));
    page.update(cx, |page, cx| page.put_photo_down(cx));
    assert!(model.read_with(cx, |model, _| model.photo_in_hand.is_some()));
    navigator.update(cx, |navigator, cx| {
        navigator.back(cx);
        navigator.back(cx);
    });
    drop(page);
    cx.update(|window, _| window.remove_window());
    cx.run_until_parked();
    assert!(model.read_with(cx, |model, _| model.photo_in_hand.is_none()));
}
