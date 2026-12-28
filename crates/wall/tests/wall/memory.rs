//! Where you are on a wall, in what order it hangs and what its keys do. The library alone is in freshcoat-model's tests.

use freshcoat_kit::{DisplayInfo, Mode, PictureID, PixelSize, Rect, Showing};
use freshcoat_model::{WallpaperModel, fixtures::Fixture};
use freshcoat_wall::{Filter, Key, Memory, Only, Shelf, Words};
use gpui::{App, AppContext, AsyncApp, Context, Entity};

use crate::tests;

tests![
    on_now_names_the_display_only_while_each_has_its_own,
    what_leaves_the_filter_is_let_go,
    what_is_on_and_their_own_come_first,
    a_collection_leads_with_what_is_up,
    a_new_collection_is_shown_and_waits_for_its_name,
    keys_move_close_choose_and_delete,
    a_second_click_on_a_tile_leaves_its_picture_open,
    holding_delete_deletes_one,
    sorting_pictures_goes_on_with_the_next_one,
    a_picture_that_goes_while_it_is_open_lets_go_of_the_keys,
    trying_on_brings_the_neighbours,
];

pub const GLASS: &str = "starter-glass-works";
const POSTERS: &str = "starter-posters";
const GOLDEN: &str = "starter-golden-pour";

pub struct Desk {
    pub model: Entity<WallpaperModel>,
    pub page: Memory,
    cx: AsyncApp,
}

impl Desk {
    /// All pictures of the starters, on two displays.
    pub fn new(cx: AsyncApp) -> Self {
        let screen = |id: &str, name: &str, wide, tall| DisplayInfo::new(id, name, PixelSize::new(wide, tall), Rect::ZERO);
        let displays = move || {
            let main = DisplayInfo { is_main: true, ..screen("a", "MacBook Pro", 3456, 2234) };
            vec![main, screen("b", "38-inch", 3840, 1600)]
        };
        let fixture =
            Fixture { displays: std::rc::Rc::new(displays), showing: None, place: None, has_mac_wallpapers: false, ..Default::default() };
        let model = cx.update(|cx| fixture.model(cx));
        let mut desk = Self { model, page: Memory::default(), cx };
        desk.sort();
        desk
    }

    pub fn go<T>(&self, f: impl FnOnce(&mut WallpaperModel, &mut Context<WallpaperModel>) -> T) -> T {
        self.cx.clone().update_entity(&self.model, f)
    }

    pub fn shelf(&self) -> Shelf {
        self.go(|model, _| Shelf::of(model))
    }

    pub fn page<T>(&mut self, f: impl FnOnce(&mut Memory, &Entity<WallpaperModel>, &mut App) -> T) -> T {
        self.cx.clone().update(|cx| f(&mut self.page, &self.model, cx))
    }

    /// What the page does when the library or the filter changed.
    pub fn sort(&mut self) {
        let order = self.shelf().items(&self.page.filter).iter().map(|item| item.id().clone()).collect();
        self.page.set_order(order);
    }

    pub fn press(&mut self, key: Key) -> bool {
        self.page(|page, model, cx| page.press(key, false, model, cx))
    }

    pub fn hold(&mut self, key: Key) -> bool {
        self.page(|page, model, cx| page.press(key, true, model, cx))
    }

    pub fn open(&mut self, id: &str) {
        self.page.open(id, false);
        self.page.is_look_open = true;
    }

    pub fn look(&self) -> Option<&str> {
        self.page.look().map(String::as_str)
    }

    pub fn has(&self, id: &str) -> bool {
        self.go(|model, _| model.picture(id).is_some())
    }

    pub fn count(&self) -> usize {
        self.go(|model, _| model.pictures().len())
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        let root = self.go(|model, _| model.folder.root.clone());
        std::fs::remove_dir_all(root).ok();
    }
}

async fn on_now_names_the_display_only_while_each_has_its_own(cx: AsyncApp) {
    let desk = Desk::new(cx);
    let shows = |id: &str| Showing::Collection(id.into());
    let text = |id: &str| desk.go(|model, _| Words::on_now(&shows(id), model.state(), model.displays()));
    let set = |id: &str, on: Option<&str>| desk.go(|model, cx| model.set(shows(id), on, cx));
    assert_eq!(text(GLASS), None);
    set(GLASS, None);
    assert_eq!((text(GLASS).as_deref(), text(POSTERS)), (Some("On now"), None));
    set(POSTERS, Some("b"));
    assert_eq!((text(GLASS).as_deref(), text(POSTERS).as_deref()), (Some("On MacBook Pro"), Some("On 38-inch")));
    set(POSTERS, Some("a"));
    assert_eq!((text(POSTERS).as_deref(), text(GLASS)), (Some("On now"), None));
}

async fn what_leaves_the_filter_is_let_go(cx: AsyncApp) {
    let mut desk = Desk::new(cx);
    let loose = desk.go(|model, _| model.loose_pictures().iter().map(|picture| picture.id.clone()).collect::<Vec<_>>());
    desk.page.selection.toggle(GOLDEN);
    desk.page.selection.toggle(&loose[0]);
    desk.page.filter = Filter { is_loose: true, ..Filter::default() };
    desk.sort();
    assert!(desk.page.chosen() == loose[..1] && desk.page.order().len() == loose.len());
}

/// What is on, then their own from the newest on, then Freshcoat's, where no two of a collection hang side by side.
async fn what_is_on_and_their_own_come_first(cx: AsyncApp) {
    let desk = Desk::new(cx);
    let (first, second, made) = desk.go(|model, cx| {
        let recipe = |seed: f32| freshcoat_kit::Recipe { seed, ..freshcoat_kit::Samples::pictures()[0].recipe.clone() };
        let first = model.keep(&recipe(41.0), Some("First"), None, cx).id;
        // Dates are kept in milliseconds.
        std::thread::sleep(std::time::Duration::from_millis(3));
        let second = model.keep(&recipe(42.0), Some("Second"), None, cx).id;
        (first.clone(), second, model.new_collection("Mine", vec![first], Mode::Interval, cx).id)
    });
    let ids = |shelf: &Shelf| {
        let items: Vec<PictureID> = shelf.items(&Filter::default()).iter().map(|item| item.id().clone()).collect();
        (shelf.covers(&Filter::default())[0].collection.id.clone(), items)
    };
    let (cover, items) = ids(&desk.shelf());
    assert_eq!((cover, &items[..2]), (made.clone(), &[second.clone(), first.clone()][..]));
    let homes: Vec<Vec<String>> = desk.shelf().items[2..].iter().map(|item| item.homes.clone()).collect();
    assert!(homes[..10].windows(2).all(|pair| pair[0] != pair[1]), "{:?}", &homes[..10]);
    desk.go(|model, cx| model.set(Showing::Collection(GLASS.into()), None, cx));
    assert_eq!(ids(&desk.shelf()).0, GLASS);
    desk.go(|model, cx| model.set(Showing::Picture(GOLDEN.into()), None, cx));
    let (cover, items) = ids(&desk.shelf());
    assert_eq!((cover, &items[..2]), (made, &[GOLDEN.to_owned(), second][..]));
}

/// A collection leads with what it shows, and what comes next follows.
async fn a_collection_leads_with_what_is_up(cx: AsyncApp) {
    let desk = Desk::new(cx);
    let slots = |id: &str| {
        let shelf = desk.shelf();
        let cover = shelf.covers.iter().find(|cover| cover.collection.id == id).unwrap();
        cover.slots.iter().map(|slot| (slot.picture.clone(), slot.light)).collect::<Vec<_>>()
    };
    let pictures = desk.go(|model, _| model.collection(GLASS).unwrap().pictures.clone());
    let picture = |at: usize| (pictures[at % pictures.len()].clone(), None);
    assert_eq!(slots(GLASS)[..2], [picture(0), picture(1)]);
    desk.go(|model, cx| {
        model.set(Showing::Collection(GLASS.into()), None, cx);
        model.skip(None, cx);
    });
    assert_eq!(slots(GLASS)[..2], [picture(1), picture(2)]);
    desk.go(|model, cx| model.adjust_mode(&Showing::Collection(GLASS.into()), Mode::Sun, cx));
    let lights = slots(GLASS);
    assert!(lights.len() > 1 && lights.iter().all(|(id, _)| pictures.contains(id)));
    let only = Filter { only: Only::Pictures, ..Filter::default() };
    assert!(desk.shelf().covers(&only).is_empty());
}

async fn a_new_collection_is_shown_and_waits_for_its_name(cx: AsyncApp) {
    let mut desk = Desk::new(cx);
    desk.page.selection.toggle(GOLDEN);
    let ids = vec![GOLDEN.to_owned(), "starter-echo".to_owned()];
    let id = desk.page(|page, model, cx| page.make_collection(ids.clone(), model, cx)).unwrap();
    let made = desk.go(|model, _| model.collection(&id).cloned()).unwrap();
    assert!(made.pictures == ids && made.dark_only);
    let (page, made) = (&desk.page, Some(Showing::Collection(id)));
    assert!(page.renaming == made && page.target == made && page.selection.is_empty());
}

async fn keys_move_close_choose_and_delete(cx: AsyncApp) {
    let mut desk = Desk::new(cx);
    let order = desk.page.order().to_vec();
    assert!(!desk.press(Key::Escape) && !desk.press(Key::Left) && !desk.press(Key::Delete));
    desk.page.open(&order[1], false);
    // Not before it has grown out of its tile.
    assert!(desk.press(Key::Right) && desk.look() == Some(&order[1]));
    desk.page.is_look_open = true;
    assert!(desk.press(Key::Right) && desk.look() == Some(&order[2]));
    desk.press(Key::Up);
    assert_eq!(desk.look(), Some(order[1].as_str()));
    assert!(desk.press(Key::Delete) && desk.look() == Some(&order[2]) && !desk.has(&order[1]));
    desk.page.drop_look();
    desk.page.set_order(order.clone());
    assert!(desk.look().is_none() && desk.press(Key::All) && desk.page.selection.len() == order.len());
    assert!(desk.press(Key::Escape) && desk.page.selection.is_empty());
}

async fn a_second_click_on_a_tile_leaves_its_picture_open(cx: AsyncApp) {
    let mut desk = Desk::new(cx);
    let order = desk.page.order().to_vec();
    desk.open(&order[1]);
    desk.page.open(&order[1], false);
    assert!(desk.look() == Some(&order[1]) && desk.page.is_look_open);
    desk.page.open(&order[2], false);
    assert!(desk.look() == Some(&order[2]) && !desk.page.is_look_open);
}

async fn holding_delete_deletes_one(cx: AsyncApp) {
    let mut desk = Desk::new(cx);
    let order = desk.page.order().to_vec();
    desk.open(&order[1]);
    assert!(desk.press(Key::Delete));
    assert!((0..10).all(|_| desk.hold(Key::Delete)));
    assert!(desk.count() == order.len() - 1 && desk.look() == Some(&order[2]));
    desk.go(|model, cx| model.perform_notice(cx));
    assert_eq!(desk.count(), order.len());
    // The arrows go on.
    assert!(desk.hold(Key::Right) && desk.look() == Some(&order[3]));
    // On its way back into the tile it isn't the one you mean any more.
    desk.page.is_look_open = false;
    assert!(desk.press(Key::Delete) && desk.count() == order.len());
}

async fn sorting_pictures_goes_on_with_the_next_one(cx: AsyncApp) {
    let mut desk = Desk::new(cx);
    desk.page.filter = Filter { is_loose: true, ..Filter::default() };
    desk.sort();
    let order = desk.page.order().to_vec();
    assert!(order.len() > 6);
    let file = |desk: &mut Desk, id: &str| {
        desk.go(|model, cx| model.add_from_library(&[id.to_owned()], GLASS, cx));
        desk.sort();
        assert!(desk.look() == Some(id) && desk.page.order().iter().all(|other| other != id));
    };
    desk.open(&order[4]);
    file(&mut desk, &order[4]);
    desk.page.step(1);
    assert_eq!(desk.look(), Some(order[5].as_str()));
    file(&mut desk, &order[5]);
    desk.page.step(-1);
    assert_eq!(desk.look(), Some(order[3].as_str()));
    file(&mut desk, &order[3]);
    desk.page(|page, model, cx| page.delete_look(model, cx));
    assert!(desk.look() == Some(&order[6]) && desk.page.is_look_open && !desk.has(&order[3]));
    // The last one: on to the first, and back to the one before.
    let (first, end) = (desk.page.order()[0].clone(), desk.page.order().last().unwrap().clone());
    desk.page.go_to(end.clone());
    file(&mut desk, &end);
    desk.page.step(1);
    assert_eq!(desk.look(), Some(first.as_str()));
}

async fn a_picture_that_goes_while_it_is_open_lets_go_of_the_keys(cx: AsyncApp) {
    let mut desk = Desk::new(cx);
    let mut order = desk.page.order().to_vec();
    desk.page.selection.toggle(&order[3]);
    desk.open(&order[1]);
    desk.go(|model, cx| {
        let open = model.picture(&order[1]).cloned().unwrap();
        model.delete_picture(&open, cx);
    });
    let chosen = order[3].clone();
    order.remove(1);
    desk.page.set_order(order);
    assert!(!desk.press(Key::Right) && desk.look().is_none());
    assert!(desk.press(Key::Delete) && !desk.has(&chosen));
}

async fn trying_on_brings_the_neighbours(cx: AsyncApp) {
    let mut desk = Desk::new(cx);
    let all: Vec<PictureID> =
        desk.cx.read_entity(&desk.model, |model, _| model.newest().iter().map(|picture| picture.id.clone()).collect());
    desk.page.set_order(all.clone());
    let tried = |at: usize| desk.cx.read_entity(&desk.model, |model, _| desk.page.to_try(&all[at], model)).expect("a picture");
    let name =
        |at: usize| desk.cx.read_entity(&desk.model, |model, _| model.picture(&all[at]).map(|picture| picture.name.clone())).unwrap();
    let (first, middle) = (tried(0), tried(40));
    assert_eq!((first.others.len(), &first.others[0].0), (30, &name(1)));
    assert_eq!((middle.others.len(), &middle.others[0].0, &middle.others[30].0), (60, &name(10), &name(41)));
    assert_eq!((&middle.name, middle.picture.as_ref()), (&name(40), Some(&all[40])));
    assert!(desk.cx.read_entity(&desk.model, |model, _| desk.page.to_try("gone", model)).is_none());
}
