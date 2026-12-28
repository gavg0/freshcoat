use std::{path::PathBuf, thread::sleep};

use freshcoat_kit::{PhotoBaseSource, Samples};
use gpui::{Context, Entity, ImageId, IntoElement, Render, TestAppContext, VisualTestContext, point, size};

use super::*;

pub struct NoPhotos;

impl PhotoSource for NoPhotos {
    fn file(&self, _: &PhotoBaseSource) -> Option<PathBuf> {
        None
    }
}

struct Bench(Option<Film>);

impl Render for Bench {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pale = Samples::pictures().iter().find(|picture| picture.id == "starter-sherbet").expect("a starter");
        let shot = Shot::of(Face::Picture(Arc::new(pale.recipe.clone())));
        let film = self.0.as_mut().map(|film| {
            film.step(shot, 1.0, PixelSize::new(320, 200), 0.01, window, cx);
            film.element()
        });
        div().size_full().children(film)
    }
}

fn frame(cx: &mut VisualTestContext) {
    sleep(Duration::from_millis(8));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

/// A window that shows a pale frame, and which.
fn shown(cx: &mut TestAppContext) -> (Entity<Bench>, ImageId, &mut VisualTestContext) {
    cx.executor().allow_parking();
    let (bench, cx) = cx.add_window_view(|_, _| Bench(Some(Film::new(WallpaperRenderer::shared(), Arc::new(NoPhotos)))));
    for _ in 0..2000 {
        frame(cx);
        let image = bench.read_with(cx, |bench, _| match &bench.0.as_ref()?.shown {
            Shown::Frame(print) => Some(print.image.id),
            _ => None,
        });
        if let Some(image) = image.filter(|image| cx.update(|window, _| window.has_image_frame_atlas_entry(*image, 0))) {
            return (bench, image, cx);
        }
    }
    panic!("no frame");
}

fn light(film: &Film) -> f32 {
    film.light(Bounds::new(point(0.0, 0.0), size(1.0, 1.0)))[1]
}

#[gpui::test]
fn without_a_graphics_chip_it_is_as_light_as_the_ground(cx: &mut TestAppContext) {
    let (bench, image, cx) = shown(cx);
    bench.read_with(cx, |bench, _| {
        let film = bench.0.as_ref().expect("a film");
        assert!(light(film) > 0.5);
        film.fail();
    });
    (0..2).for_each(|_| frame(cx));
    bench.read_with(cx, |bench, _| assert_eq!(light(bench.0.as_ref().expect("a film")), ground().l));
    assert!(!cx.update(|window, _| window.has_image_frame_atlas_entry(image, 0)));
}

#[gpui::test]
fn cleared_it_holds_on_to_nothing(cx: &mut TestAppContext) {
    let (bench, image, cx) = shown(cx);
    let film = bench.update(cx, |bench, cx| {
        bench.0.as_mut().expect("a film").clear(cx);
        bench.0.take()
    });
    frame(cx);
    assert!(!cx.update(|window, _| window.has_image_frame_atlas_entry(image, 0)));
    drop(film);
}
