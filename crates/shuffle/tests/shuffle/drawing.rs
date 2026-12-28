use std::{cell::RefCell, rc::Rc, sync::Arc, time::Duration};

use freshcoat_kit::{Base, PhotoBase, Recipe, Samples};
use freshcoat_render::RenderError;
use freshcoat_shuffle::{TilePicture, WallPainter, WallTile};
use gpui::{AsyncApp, RenderImage, Task};
use image::{Frame, Rgba, RgbaImage};

use crate::{
    desk::{Desk, lone_tree, pixel},
    tests,
};

tests!(
    a_wall_is_drawn_small_first_then_sharp,
    a_cancelled_wall_gets_no_more_pictures,
    a_new_crop_replaces_every_old_drawing,
    a_missing_photo_is_noticed,
    what_another_page_shows_stays,
    a_picture_knows_how_light_it_is_under_its_name,
);

impl Desk {
    fn paint(&self, tiles: &[WallTile]) -> Task<()> {
        self.go(|wall, cx| wall.painter.update(cx, |painter, cx| painter.paint(tiles, 1.5, 640, cx)))
    }

    fn drawn(&self, tile: &WallTile) -> Vec<u32> {
        self.go(|wall, cx| wall.painter.update(cx, |painter, _| painter.picture(tile).borrow().heights()))
    }
}

async fn a_wall_is_drawn_small_first_then_sharp(cx: AsyncApp) {
    let heights = Rc::new(RefCell::new(Vec::new()));
    let log = heights.clone();
    let painter = WallPainter::new(Rc::new(move |_, size, _, _| {
        log.borrow_mut().push(size.height);
        Box::pin(async { Ok(pixel()) })
    }));
    let desk = Desk::with(painter, cx);
    let tiles = desk.fresh(12);
    desk.paint(&tiles).await;
    assert_eq!(*heights.borrow(), [[320; 12], [640; 12]].concat());
    assert!(tiles.iter().all(|tile| desk.drawn(tile) == [320, 640]));
    desk.paint(&tiles).await;
    assert_eq!(heights.borrow().len(), 24);
}

async fn a_cancelled_wall_gets_no_more_pictures(cx: AsyncApp) {
    let (asked, was_asked) = async_channel::unbounded::<()>();
    let (open, gate) = async_channel::unbounded::<()>();
    let painter = WallPainter::new(Rc::new(move |_, _, _, _| {
        let (asked, gate) = (asked.clone(), gate.clone());
        Box::pin(async move {
            asked.send(()).await.ok();
            gate.recv().await.ok();
            Ok(pixel())
        })
    }));
    let desk = Desk::with(painter, cx);
    let old = [WallTile::new(Samples::pictures()[0].recipe.clone())];
    let job = desk.paint(&old);
    was_asked.recv().await.expect("a drawing was asked for");
    drop(job);
    open.send(()).await.ok();
    desk.cx.background_executor().timer(Duration::from_millis(30)).await;
    assert!(desk.drawn(&old[0]).is_empty());
    // The same without the cancelling, so the gate really lets them through.
    let job = desk.paint(&old);
    for _ in 0..2 {
        open.send(()).await.ok();
    }
    job.await;
    assert_eq!(desk.drawn(&old[0]), [320, 640]);
}

async fn a_new_crop_replaces_every_old_drawing(_: AsyncApp) {
    let (mut picture, own) = (TilePicture::default(), lone_tree().photo);
    let mut recipe = Recipe::plain(own.clone());
    picture.add(pixel(), &recipe, 320);
    picture.add(pixel(), &recipe, 640);
    recipe.base = Base::Photo(PhotoBase { zoom: 2.0, ..own });
    picture.add(pixel(), &recipe, 320);
    assert_eq!(picture.heights(), [320]);
}

async fn a_missing_photo_is_noticed(cx: AsyncApp) {
    let desk = Desk::with(WallPainter::new(Rc::new(|_, _, _, _| Box::pin(async { Err(RenderError::PhotoMissing) }))), cx);
    desk.arrive(Some(lone_tree()));
    desk.paint(&desk.read(|wall| wall.tiles().to_vec())).await;
    assert!(desk.read(|wall| wall.photo_is_missing));
    desk.go(|wall, _| wall.photo_arrived());
    assert!(!desk.read(|wall| wall.photo_is_missing));
}

async fn what_another_page_shows_stays(cx: AsyncApp) {
    let desk = Desk::new(cx);
    let tiles = desk.fresh(2);
    let shown = desk.go(|wall, cx| wall.painter.update(cx, |painter, _| painter.picture(&tiles[0])));
    desk.paint(&tiles).await;
    desk.go(|wall, cx| wall.painter.update(cx, |painter, _| painter.tidy()));
    assert_eq!(shown.borrow().heights(), [320, 640]);
    assert!(desk.drawn(&tiles[0]) == [320, 640] && desk.drawn(&tiles[1]).is_empty());
}

async fn a_picture_knows_how_light_it_is_under_its_name(_: AsyncApp) {
    let light = |shade: fn(u32, u32) -> u8| {
        let image = RgbaImage::from_fn(96, 60, |x, y| {
            let shade = shade(x, y);
            Rgba([shade, shade, shade, 255])
        });
        let mut picture = TilePicture::default();
        assert_eq!(picture.light(), None);
        picture.add(Arc::new(RenderImage::new([Frame::new(image)])), &Samples::pictures()[0].recipe, 320);
        picture.light().expect("something is drawn")
    };
    assert!(light(|_, _| 255) > 0.95 && light(|_, _| 0) < 0.05);
    assert!(light(|_, y| if y < 40 { 255 } else { 0 }) < 0.05, "only its lower third counts");
    assert!(light(|x, _| if x < 48 { 255 } else { 0 }) > 0.95, "a light half is enough to lose the letters");
}
