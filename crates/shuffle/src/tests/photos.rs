use freshcoat_kit::Samples;
use freshcoat_model::{
    PhotoInHand,
    fixtures::{self, Fixture},
};
use gpui::{AppContext, TestAppContext, px, size};

use super::*;

/// Opened from Home or the menu, with nothing in hand.
#[gpui::test]
fn the_page_opens_with_your_newest_photo_and_goes_on_with_others(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    cx.update(freshcoat_ui::init);
    freshcoat_render::set_up();
    let (page, cx) = cx.add_window_view(|window, cx| {
        let model = Fixture { has_mac_wallpapers: false, ..Default::default() }.model(cx);
        model.update(cx, |model, cx| {
            for (at, name) in ["Beach", "Fog"].into_iter().enumerate() {
                let file = model.folder.root.join(format!("{name}.heic"));
                fixtures::photo_file(model, &Samples::pictures()[at].id, &file).expect("a photo");
                let source = freshcoat_render::PhotoFile::import(&file, &model.folder).expect("taken in");
                model.keep_photo(&PhotoInHand::new(freshcoat_kit::PhotoBase::new(source), name), cx);
            }
        });
        let navigator = cx.new(Navigator::new);
        navigator.update(cx, |navigator, cx| navigator.open(Route::Photo, cx));
        PhotoPage::new(model, navigator, window, cx)
    });
    cx.simulate_resize(size(px(1440.0), px(900.0)));
    let (model, wall) = page.read_with(cx, |page, _| (page.around.model.clone(), page.around.wall.clone()));
    let own = model.read_with(cx, |model, _| model.own_photos());
    assert_eq!(own.len(), 2);
    let on_wall =
        |cx: &mut gpui::VisualTestContext| wall.read_with(cx, |wall, _| (wall.photo.as_ref().map(|photo| photo.name.clone()), wall.picker));
    assert_eq!(on_wall(cx), (Some(own[0].name.clone()), Some(Picker::Photos)));
    model.update(cx, |model, cx| {
        model.photo_in_hand = Some(own[1].clone());
        cx.notify();
    });
    cx.run_until_parked();
    // The row stays, so the next one is a click away.
    assert_eq!(on_wall(cx), (Some(own[1].name.clone()), Some(Picker::Photos)));
}
