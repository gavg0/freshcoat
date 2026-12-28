//! What the page says about the next change, against what the desktop really does. Pictures are measured here.
//!
//! gpui's entities need an app, and an app needs the main thread, so this runs its tests itself.

mod download;

use std::{cell::Cell, panic::AssertUnwindSafe, path::Path, pin::Pin, process::exit, rc::Rc, task::Poll, time::Duration};

use freshcoat_kit::{Date, PictureSlot, Showing, SunLight, WallpaperFolder, adding};
use freshcoat_model::{
    WallpaperModel,
    fixtures::{self, Fixture},
};
use freshcoat_stage::{Turn, turn};
use gpui::{AppContext, AsyncApp, Entity};

const HALO: &str = "starter-slow-halo";
const PAPER: &str = "starter-paper-weather";

fn library(folder: Option<WallpaperFolder>, at: Date, is_dark: bool, cx: &AsyncApp) -> Entity<WallpaperModel> {
    let fixture = Fixture {
        showing: None,
        is_dark: Rc::new(Cell::new(is_dark)),
        now: Some(at),
        place: None,
        has_mac_wallpapers: false,
        folder,
        ..Fixture::default()
    };
    cx.update(|cx| fixture.model(cx))
}

async fn until_measured(model: &Entity<WallpaperModel>, cx: &AsyncApp) {
    let is_done = |model: &WallpaperModel, _: &gpui::App| {
        model.is_library_measured() && model.collections().iter().all(|one| model.dark_count(one).is_some())
    };
    for _ in 0..6000 {
        if cx.read_entity(model, is_done) {
            return;
        }
        cx.background_executor().timer(Duration::from_millis(5)).await;
    }
    panic!("the pictures were never measured");
}

/// What is on the desktop at `at`.
fn slot(model: &WallpaperModel, id: &str, at: Date) -> Option<PictureSlot> {
    let shown = model.on_desktop(model.collection(id)?);
    Some(model.schedule().now(model.running(None)?, Some(&shown), at, None)?.slot)
}

fn check(id: &str, at: Date, model: &WallpaperModel) {
    let stored = model.collection(id).expect("the collection");
    let (shown, up) = (model.on_desktop(stored), slot(model, id, at));
    let Turn { light, until, next, .. } = turn(stored, model);
    assert!(up.is_some(), "{id} at {at}");
    assert_eq!(shown.sun_slot(light), up, "{id} at {at}");
    let (Some(until), Some(next)) = (until, next) else {
        assert!(id == PAPER && light == SunLight::Night, "{id} at {at} says nothing changes");
        for hour in 0..24 {
            assert_eq!(slot(model, id, adding(at, f64::from(hour) * 3600.0)), up);
        }
        return;
    };
    assert_eq!(slot(model, id, adding(until, -1.0)), up, "{id} at {at}: it changes before {until}");
    let then = slot(model, id, until);
    assert_ne!(then, up, "{id} at {at}: nothing changes at {until}");
    assert_eq!(then, shown.sun_slot(next), "{id} at {at}");
}

async fn the_line_names_the_next_real_change(cx: AsyncApp) {
    for (id, is_dark) in [(HALO, true), (PAPER, true), (HALO, false)] {
        let first = library(None, fixtures::now(), is_dark, &cx);
        until_measured(&first, &cx).await;
        let folder = cx.clone().update_entity(&first, |model, cx| {
            model.set_dark_only(true, id, cx);
            model.set(Showing::Collection(id.into()), None, cx);
            model.folder.clone()
        });
        for step in 0..8 {
            let at = adding(fixtures::now(), (0.5 + 3.0 * f64::from(step)) * 3600.0);
            let model = library(Some(folder.clone()), at, is_dark, &cx);
            until_measured(&model, &cx).await;
            cx.read_entity(&model, |model, _| check(id, at, model));
        }
    }
}

type Test = Pin<Box<dyn Future<Output = ()>>>;

async fn passes(name: &str, mut test: Test) -> bool {
    let passed = std::future::poll_fn(|context| match std::panic::catch_unwind(AssertUnwindSafe(|| test.as_mut().poll(context))) {
        Ok(poll) => poll.map(|()| true),
        Err(_) => Poll::Ready(false),
    })
    .await;
    println!("test {name} ... {}", if passed { "ok" } else { "FAILED" });
    passed
}

fn main() {
    let support = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/lab/stage/tests");
    // SAFETY: no other thread is there yet.
    unsafe { std::env::set_var("FRESHCOAT_SUPPORT_DIR", &support) };
    gpui_platform::headless().run(move |cx| {
        freshcoat_render::set_up();
        cx.spawn(async move |cx| {
            let tests: [(&str, Test); 2] = [
                ("the_line_names_the_next_real_change", Box::pin(the_line_names_the_next_real_change(cx.clone()))),
                ("a_download_comes_in_without_its_page", Box::pin(download::a_download_comes_in_without_its_page(cx.clone()))),
            ];
            let mut failed = 0;
            for (name, test) in tests {
                failed += i32::from(!passes(name, test).await);
            }
            std::fs::remove_dir_all(&support).ok();
            exit(failed);
        })
        .detach();
    });
}
