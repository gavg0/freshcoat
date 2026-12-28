//! What a scene of the lab starts with.

use freshcoat_home::HomePage;
use freshcoat_kit::{DesktopState, DesktopStatus, DesktopStatusDisplay, Dice, Mode, PhotoBase, Showing, ShuffleOptions, Shuffler};
use freshcoat_model::{Navigator, PhotoInHand, WallpaperModel, fixtures::Fixture};
use freshcoat_shuffle::{ShuffleWall, Verdict};
use gpui::{App, AppContext, Context, Global, Window};

use crate::Lab;

/// What the dice of the next scene begin with.
pub struct Seed(pub u64);

impl Global for Seed {}

fn collection(id: &str) -> Showing {
    Showing::Collection(id.to_owned())
}

fn unset(model: &mut WallpaperModel, cx: &mut Context<WallpaperModel>) {
    let state = DesktopState { place: model.state().place.clone(), ..DesktopState::default() };
    model.folder.save_state(&state).ok();
    model.refresh(cx);
}

fn keep(count: usize, model: &mut WallpaperModel, cx: &mut Context<WallpaperModel>) -> Vec<String> {
    let fresh = Shuffler::recipes(count, &ShuffleOptions::default(), &mut Dice::new(7));
    fresh.iter().map(|recipe| model.keep(recipe, None, None, cx).id).collect()
}

fn prepare(scene: &str, model: &mut WallpaperModel, cx: &mut Context<WallpaperModel>) {
    let first = model.collections().iter().find(|one| one.mode == Mode::Interval).or(model.collections().first()).map(|one| one.id.clone());
    let first = first.unwrap_or_default();
    match scene {
        "own" => {
            let ids = keep(26, model, cx);
            model.new_collection("Desk blues", ids[..9].to_vec(), Mode::Interval, cx);
            model.new_collection("Evenings with a name that is far too long for it", ids[9..10].to_vec(), Mode::Sun, cx);
            model.new_collection("Two", ids[11..13].to_vec(), Mode::Single, cx);
            model.new_collection("Still empty", Vec::new(), Mode::Interval, cx);
        }
        "many" => _ = keep(300, model, cx),
        "nothing" => unset(model, cx),
        "empty" => {
            unset(model, cx);
            let all: Vec<_> = model.collections().iter().map(|one| one.id.clone()).collect();
            all.iter().for_each(|id| model.delete_collection(id, cx));
            let all: Vec<_> = model.pictures().keys().cloned().collect();
            model.delete_from_library(&all, cx);
        }
        "single" => {
            model.set(collection(&first), None, cx);
            model.set_mode(Mode::Single, None, cx);
        }
        "each" => {
            let ids: Vec<_> = model.collections().iter().map(|one| one.id.clone()).collect();
            model.set(collection(&first), None, cx);
            ids.iter().rev().zip(["38", "studio"]).for_each(|(id, display)| model.set(collection(id), Some(display), cx));
        }
        "problem" => {
            model.set(collection(&first), None, cx);
            let shown = DesktopStatusDisplay { problem: Some("macOS didn't take the picture".into()), ..Default::default() };
            let displays = [(model.main_display().id, shown)].into();
            model.folder.save_status(&DesktopStatus::new(displays, model.now())).ok();
            model.refresh(cx);
        }
        "long" => {
            model.set(collection(&first), None, cx);
            model.rename_collection(&first, "Everything I liked in the winter of 2026, sorted by light", cx);
        }
        "light" => model.set(Showing::Picture("starter-swiss-hours".into()), None, cx),
        "photo" => {
            let photo = PhotoInHand::new(PhotoBase::mac("Tree"), "Lone Tree");
            let picture = model.keep_photo(&photo, cx);
            model.set(Showing::Picture(picture.id), None, cx);
        }
        _ => model.set(collection(&first), None, cx),
    }
    model.dismiss_notice(cx);
}

pub fn start(scene: &str, window: &mut Window, cx: &mut App) -> Lab {
    let has_samples = std::env::var_os("FRESHCOAT_LAB_STARTERS").is_none();
    let model = Fixture { has_samples, ..Fixture::default() }.model(cx);
    model.update(cx, |model, cx| prepare(scene, model, cx));
    let seed = cx.try_global::<Seed>().map_or(8, |seed| seed.0);
    let navigator = cx.new(Navigator::new);
    cx.observe(&navigator, |navigator, cx| println!("at {}", navigator.read(cx).current().key())).detach();
    ShuffleWall::of(&model, false, cx).update(cx, |wall, _| wall.dice = Dice::new(seed));
    let page = cx.new(|cx| HomePage::new(model.clone(), navigator.clone(), window, cx));
    // The first one of these dice is nothing for a picture of the page.
    let taste = model.read(cx).taste().clone();
    page.read(cx).dice().clone().update(cx, |wall, cx| {
        wall.be_ready(&taste);
        wall.answer(Verdict::Next, &model, cx);
    });
    page.update(cx, |page, cx| page.wall().update(cx, |wall, _| wall.seed(7)));
    Lab { model, navigator, page }
}
