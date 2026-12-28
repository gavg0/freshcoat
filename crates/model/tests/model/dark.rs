//! Dark mode. Pictures are really measured here. Of Glass Works' ten, Ember Pour (first) and Lined Drops (ninth) are
//! dark.

use freshcoat_kit::{Mode, PhotoBase, PhotoBaseSource, Picture, PictureSlot, Recipe, SunLight};
use freshcoat_model::HomeText;
use freshcoat_render::ToneMeter;
use gpui::AsyncApp;

use crate::{desk::*, tests};

tests![
    the_library_is_measured_in_the_background,
    what_somebody_looks_at_is_measured_first,
    the_desktop_shows_the_dark_ones_and_the_pages_all,
    skip_goes_to_the_next_dark_one,
    the_toggle_keeps_a_dark_picture_up,
    a_new_dark_picture_doesnt_move_the_one_that_is_up,
    an_edited_picture_stays_up,
    saving_in_dark_mode_loses_no_picture,
    single_again_keeps_the_bright_picture_you_chose,
    the_line_says_what_stays_only_while_it_is_dark,
    skip_does_nothing_when_every_light_is_the_night,
    your_word_on_a_picture_counts,
    a_copy_keeps_the_toggle,
    what_was_measured_is_there_at_once_the_next_time,
    a_photo_that_isnt_here_is_not_dark,
    a_photo_that_arrives_while_it_is_measured_is_measured_again,
    the_sun_shows_the_night_in_bright_lights,
];

/// The last ones in the usual order.
async fn what_somebody_looks_at_is_measured_first(cx: AsyncApp) {
    let desk = desk(cx);
    let wanted = ["starter-soft-grain", "starter-print-room"];
    desk.go(|model, _| model.measure_first(&wanted));
    let is_known = |id: &str| desk.read(|model| model.dark_count(model.collection(id).unwrap()).is_some());
    for id in wanted {
        measured(&desk, id).await;
        assert!(!is_known("starter-after-dark"), "{id}");
    }
}

fn desk(cx: AsyncApp) -> Desk {
    Desk::new(vec![laptop()], true, cx)
}

/// Glass Works with its toggle on, measured.
async fn begin(cx: AsyncApp) -> Desk {
    let desk = desk(cx);
    measured(&desk, GLASS).await;
    dark_only(&desk, true, GLASS);
    desk.set(shows(GLASS), None);
    desk
}

async fn measured(desk: &Desk, id: &str) {
    desk.until(|model| model.dark_count(model.collection(id).unwrap()).is_some()).await;
}

fn dark_only(desk: &Desk, on: bool, id: &str) {
    desk.go(|model, cx| model.set_dark_only(on, id, cx));
}

fn is_dark(desk: &Desk, id: &str) -> Option<bool> {
    desk.read(|model| model.slot_is_dark(&PictureSlot::new(id)))
}

fn skip(desk: &Desk) {
    desk.go(|model, cx| model.skip(None, cx));
}

fn on_desktop(desk: &Desk) -> Vec<String> {
    desk.read(|model| model.on_desktop(model.collection(GLASS).unwrap())).pictures
}

fn choose(desk: &Desk, id: &str) {
    desk.go(|model, cx| model.choose(id, &model.on_now(), cx));
}

fn line(desk: &Desk) -> String {
    desk.read(|model| model.line(&model.on_now()))
}

fn dark_count(desk: &Desk, id: &str) -> Option<usize> {
    desk.read(|model| model.dark_count(model.collection(id).unwrap()))
}

async fn the_library_is_measured_in_the_background(cx: AsyncApp) {
    let desk = desk(cx);
    assert!(desk.read(|model| model.is_dark()) && is_dark(&desk, EMBER).is_none() && dark_count(&desk, GLASS).is_none());
    desk.until_measured().await;
    assert_eq!((is_dark(&desk, EMBER), is_dark(&desk, GOLDEN), is_dark(&desk, "gone")), (Some(true), Some(false), None));
    assert_eq!(dark_count(&desk, GLASS), Some(2));
    // Sunset and the swapped night.
    assert_eq!((dark_count(&desk, HALO), dark_count(&desk, PAPER)), (Some(2), Some(1)));
}

async fn the_desktop_shows_the_dark_ones_and_the_pages_all(cx: AsyncApp) {
    let desk = begin(cx).await;
    let next = || desk.read(|model| model.showing(None)).unwrap().next.unwrap().picture;
    assert_eq!((desk.up().as_str(), next().as_str()), (EMBER, LINED));
    let film = || desk.read(|model| model.film(&model.on_now())).into_iter().map(|tile| tile.slot.picture).collect::<Vec<_>>();
    assert_eq!(desk.read(|model| model.on_now()).collection.unwrap().pictures, [EMBER, LINED]);
    assert_eq!(film(), [EMBER, LINED]);
    let glass = desk.collection(GLASS);
    assert_eq!(desk.read(|model| (model.usable(&glass).pictures.len(), model.strip(&glass).len())), (10, 10));
    desk.darken(false);
    assert!(!desk.read(|model| model.is_dark()) && next() == GOLDEN && film().len() == 10);
}

async fn skip_goes_to_the_next_dark_one(cx: AsyncApp) {
    let desk = begin(cx).await;
    skip(&desk);
    assert_eq!(desk.up(), LINED);
    skip(&desk);
    assert_eq!(desk.up(), EMBER);
}

async fn the_toggle_keeps_a_dark_picture_up(cx: AsyncApp) {
    let desk = begin(cx).await;
    dark_only(&desk, false, GLASS);
    assert_eq!(desk.up(), EMBER);
    (0..8).for_each(|_| skip(&desk));
    let showing = || desk.read(|model| model.showing(None)).unwrap();
    let shown = showing();
    assert_eq!(shown.slot.picture, LINED);
    dark_only(&desk, true, GLASS);
    assert_eq!((showing().slot, showing().until), (shown.slot.clone(), shown.until));
    dark_only(&desk, false, GLASS);
    assert_eq!(showing().slot, shown.slot);
}

async fn a_new_dark_picture_doesnt_move_the_one_that_is_up(cx: AsyncApp) {
    let desk = begin(cx).await;
    skip(&desk);
    let calls = desk.driver.changes.get();
    // Nobody knows yet whether it is dark, so the desktop hears of it when that is measured.
    let mut recipe = desk.read(|model| model.picture(DROPS).unwrap().recipe.clone());
    recipe.seed += 0.01;
    let made = Picture::new("New", recipe);
    desk.go(|model, cx| {
        model.save_picture(&made, cx);
        model.add(std::slice::from_ref(&made.id), GLASS, Some(0), cx);
    });
    assert_eq!(desk.up(), LINED);
    desk.until(|model| model.slot_is_dark(&PictureSlot::new(made.id.clone())).is_some()).await;
    assert_eq!(on_desktop(&desk), [made.id.as_str(), EMBER, LINED]);
    assert_eq!(desk.up(), LINED);
    assert_eq!(desk.folder.read_state(), desk.read(|model| model.state().clone()));
    assert!(desk.driver.changes.get() > calls);
}

async fn an_edited_picture_stays_up(cx: AsyncApp) {
    let desk = begin(cx).await;
    let mut edited = desk.read(|model| model.picture(EMBER).cloned()).unwrap();
    edited.recipe.seed += 0.01;
    desk.go(|model, cx| model.save_picture(&edited, cx));
    assert!(desk.up() == EMBER && dark_count(&desk, GLASS).is_none());
    measured(&desk, GLASS).await;
    assert_eq!(desk.up(), EMBER);
}

async fn saving_in_dark_mode_loses_no_picture(cx: AsyncApp) {
    let desk = begin(cx).await;
    let before = desk.collection(GLASS);
    // What the pages do: change what `usable` gives them, and the actions of the hero and the header.
    let mut page = desk.read(|model| model.usable(model.collection(GLASS).unwrap()));
    page.interval.minutes = 60;
    desk.save(&page);
    choose(&desk, GOLDEN);
    for mode in [Mode::Sun, Mode::Single, Mode::Interval] {
        desk.go(|model, cx| model.set_mode(mode, None, cx));
    }
    skip(&desk);
    let stored = desk.folder.all_collections().into_iter().find(|collection| collection.id == GLASS).unwrap();
    assert_eq!(stored.pictures, before.pictures);
    assert!(stored.dark_only && stored.interval.minutes == 60);
}

async fn single_again_keeps_the_bright_picture_you_chose(cx: AsyncApp) {
    let desk = begin(cx).await;
    let single = || desk.go(|model, cx| model.set_mode(Mode::Single, None, cx));
    choose(&desk, GOLDEN);
    single();
    choose(&desk, GOLDEN);
    assert_eq!(desk.up(), LINED);
    // The segment that is on can be clicked, too: on Home and Screens, and in the header.
    single();
    assert_eq!(desk.collection(GLASS).single.as_deref(), Some(GOLDEN));
    desk.go(|model, cx| {
        let glass = model.collection(GLASS).unwrap().clone();
        let (usable, slot) = (model.usable(&glass), model.slot_now(&glass));
        model.set_mode_of(Mode::Single, &usable, slot.as_ref(), cx);
    });
    assert_eq!(desk.collection(GLASS).single.as_deref(), Some(GOLDEN));
    desk.darken(false);
    assert_eq!(desk.up(), GOLDEN);
}

async fn the_line_says_what_stays_only_while_it_is_dark(cx: AsyncApp) {
    let desk = begin(cx).await;
    let counts = |dark: Option<bool>| desk.go(|model, cx| model.set_counts_as_dark(dark, LINED, cx));
    let stands_in = || desk.read(|model| model.is_standing_in(model.collection(GLASS).unwrap()));
    assert!(line(&desk).starts_with("Until") && !stands_in());
    counts(Some(false));
    assert!(line(&desk) == HomeText::STAND_IN && desk.read(|model| model.skip_target(&model.on_now())).is_none());
    counts(None);
    desk.go(|model, cx| model.set_mode(Mode::Single, None, cx));
    assert!(desk.up() == EMBER && line(&desk) == HomeText::SINGLE);
    choose(&desk, GOLDEN);
    assert!(line(&desk) == HomeText::STAND_IN && stands_in());
    desk.darken(false);
    assert_eq!(line(&desk), HomeText::SINGLE);
}

async fn skip_does_nothing_when_every_light_is_the_night(cx: AsyncApp) {
    let desk = desk(cx);
    measured(&desk, PAPER).await;
    desk.go(|model, cx| model.set_place(Some(frankfurt()), cx));
    dark_only(&desk, true, PAPER);
    desk.set(shows(PAPER), None);
    let before = desk.read(|model| model.state().clone());
    let target = || desk.read(|model| model.skip_target(&model.on_now()));
    assert!(target().is_none() && desk.read(|model| model.skipped(Some("a"))).is_none());
    (0..5).for_each(|_| skip(&desk));
    assert_eq!(desk.read(|model| model.state().clone()), before);
    desk.darken(false);
    assert_eq!(desk.read(|model| model.showing(None)).unwrap().slot.light, Some(SunLight::Sunset));
    assert_eq!(target().as_deref(), Some("Night"));
}

async fn your_word_on_a_picture_counts(cx: AsyncApp) {
    let desk = begin(cx).await;
    let counts = |dark: Option<bool>, id: &str| desk.go(|model, cx| model.set_counts_as_dark(dark, id, cx));
    counts(Some(true), GOLDEN);
    assert!(is_dark(&desk, GOLDEN) == Some(true) && dark_count(&desk, GLASS) == Some(3));
    assert!(on_desktop(&desk) == [EMBER, GOLDEN, LINED] && desk.up() == EMBER);
    // In a light it is still measured.
    assert_ne!(desk.read(|model| model.slot_is_dark(&PictureSlot::lit(GOLDEN, SunLight::Noon))), Some(true));
    counts(Some(false), EMBER);
    assert!(desk.up() != EMBER && on_desktop(&desk) == [GOLDEN, LINED]);
    assert!(desk.folder.all_pictures().iter().any(|picture| picture.id == EMBER && picture.counts_as_dark == Some(false)));
    counts(None, EMBER);
    assert!(is_dark(&desk, EMBER) == Some(true) && desk.read(|model| model.picture(EMBER).unwrap().counts_as_dark).is_none());
}

async fn a_copy_keeps_the_toggle(cx: AsyncApp) {
    let desk = desk(cx);
    dark_only(&desk, true, GLASS);
    let copy = desk.go(|model, cx| {
        let glass = model.collection(GLASS).unwrap().clone();
        model.duplicate(&glass, cx)
    });
    assert!(copy.dark_only && desk.collection(&copy.id).dark_only);
}

async fn what_was_measured_is_there_at_once_the_next_time(cx: AsyncApp) {
    let desk = begin(cx.clone()).await;
    let recipes: Vec<Recipe> =
        desk.collection(GLASS).pictures.iter().map(|id| desk.read(|model| model.picture(id).unwrap().recipe.clone())).collect();
    desk.until(|model| {
        let written = ToneMeter::new(model.folder.clone(), model.cache().shelf.clone(), model.cache().renderer.clone());
        recipes.iter().all(|recipe| written.known(recipe).is_some())
    })
    .await;
    let next = Desk::at(now(), vec![laptop()], true, Some(desk.folder.clone()), cx);
    assert_eq!(dark_count(&next, GLASS), Some(2));
    assert_eq!(next.read(|model| model.showing(None)).unwrap().next.unwrap().picture, LINED);
}

async fn a_photo_that_isnt_here_is_not_dark(cx: AsyncApp) {
    let desk = desk(cx);
    let photo = Picture::new("Later", Recipe::plain(PhotoBase::new(PhotoBaseSource::File("later.heic".into()))));
    let made = desk.go(|model, cx| {
        model.save_picture(&photo, cx);
        model.new_collection("New", vec![photo.id.clone(), EMBER.into()], Mode::Interval, cx)
    });
    measured(&desk, &made.id).await;
    assert!(dark_count(&desk, &made.id) == Some(1) && is_dark(&desk, &photo.id).is_none());
}

async fn a_photo_that_arrives_while_it_is_measured_is_measured_again(cx: AsyncApp) {
    let desk = desk(cx);
    let bytes = std::fs::read(desk.photo("beach.png")).unwrap();
    let source = desk.folder.store_photo(&bytes, "png").unwrap();
    let PhotoBaseSource::File(name) = source.clone() else { panic!() };
    let photo = desk.folder.photo_file(&name).unwrap();
    std::fs::remove_file(&photo).unwrap();
    let picture = Picture::new("Beach", Recipe::plain(PhotoBase::new(source)));
    // With the rest of the library measured, the photo is a batch of its own.
    desk.until_measured().await;
    desk.go(|model, cx| _ = model.save_picture(&picture, cx));
    // One turn for the measuring to start. While this thread sleeps the photo is looked for in vain, and nobody hears of it yet.
    let mut had_a_turn = false;
    std::future::poll_fn(|cx| {
        if std::mem::replace(&mut had_a_turn, true) {
            return std::task::Poll::Ready(());
        }
        cx.waker().wake_by_ref();
        std::task::Poll::Pending
    })
    .await;
    std::thread::sleep(std::time::Duration::from_millis(300));
    std::fs::write(&photo, bytes).unwrap();
    desk.go(|model, cx| model.photos_changed(cx));
    desk.until_measured().await;
    assert!(is_dark(&desk, &picture.id).is_some());
}

async fn the_sun_shows_the_night_in_bright_lights(cx: AsyncApp) {
    let desk = desk(cx);
    measured(&desk, PAPER).await;
    desk.go(|model, cx| model.set_place(Some(frankfurt()), cx));
    dark_only(&desk, true, PAPER);
    // As if it were set, then set.
    assert_eq!(desk.read(|model| model.slot_now(model.collection(PAPER).unwrap())).unwrap().light, Some(SunLight::Night));
    desk.set(shows(PAPER), None);
    let light = || desk.read(|model| model.showing(None)).unwrap().slot.light;
    assert!(light() == Some(SunLight::Night) && desk.read(|model| model.next_light(Some("a"))) == Some(SunLight::Night));
    desk.darken(false);
    assert_eq!(light(), Some(SunLight::Sunset));
}
