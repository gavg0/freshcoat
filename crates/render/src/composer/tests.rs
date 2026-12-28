use std::path::PathBuf;

use freshcoat_kit::{PhotoBaseSource, Samples};

use super::*;

struct NoPhotos;

impl PhotoSource for NoPhotos {
    fn file(&self, _: &PhotoBaseSource) -> Option<PathBuf> {
        None
    }
}

#[test]
fn only_a_photo_may_be_missing() {
    assert_eq!(without_photo(Ok(1)), Ok(Some(1)));
    for error in [RenderError::PhotoMissing, RenderError::PhotoUnreadable] {
        assert_eq!(without_photo::<()>(Err(error)), Ok(None));
    }
    for error in [RenderError::NoGraphics, RenderError::Cancelled, RenderError::failed("Not enough graphics memory.")] {
        assert_eq!(without_photo::<()>(Err(error.clone())), Err(error));
    }
}

#[test]
fn what_a_still_was_drawn_on_goes_at_once() {
    let mut composer = Composer::new(WallpaperRenderer::shared(), Arc::new(NoPhotos));
    let shot = Shot::of(Face::Picture(Arc::new(Samples::pictures()[0].recipe.clone())));
    for (detail, kept) in [(0.5, 1), (2.0, 0)] {
        composer.compose(&shot, 0.2, PixelSize::new(320, 200), detail, &Cancel::new()).expect("a frame");
        assert_eq!(composer.canvases.free.len().min(1), kept, "{detail}");
    }
}
