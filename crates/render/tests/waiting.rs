//! What a page asks for while you scroll and drag: `PicturePool` and `LivePicture`.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use common::{Library, eventually, starter};
use freshcoat_kit::{Base, EffectKind, Layer, Palette, PhotoBase, PixelSize, Recipe, ShapeKind};
use freshcoat_render::{Cancel, LivePicture, PhotoSource, PictureCache, PicturePool, Priority, Quality, RenderError, WallpaperRenderer};

const SIZE: PixelSize = PixelSize { width: 480, height: 300 };

fn halo(count: f32) -> Recipe {
    Recipe::shaped(ShapeKind::Halo, [], Palette::RING.colors).with_layers([Layer::with(EffectKind::Reeded, [("count", count)])])
}

fn on_photo(name: &str, count: f32) -> Recipe {
    let mut recipe = halo(count);
    recipe.base = Base::Photo(PhotoBase::file(name));
    recipe
}

fn files(cache: &PictureCache) -> usize {
    std::fs::read_dir(cache.thumbnails()).map_or(0, |all| all.count())
}

#[test]
fn a_hundred_thumbnails_and_most_taken_back() {
    let library = Library::new();
    let cache = library.cache();
    let pool = PicturePool::new(cache.clone());
    let mut wishes: Vec<_> = (0..100).map(|n| pool.thumbnail(&halo(4.0 + n as f32), SIZE, true, Priority::Visible)).collect();
    let kept = wishes.split_off(94);
    drop(wishes);
    for wish in kept {
        let drawn = wish.wait().expect("a drawing");
        assert_eq!((drawn.width, drawn.height, drawn.bgra.len()), (480, 300, 480 * 300 * 4));
    }
    eventually("the pool is at rest", || Arc::strong_count(&cache) <= 3);
    std::thread::sleep(Duration::from_millis(100));
    assert!(files(&cache) < 40, "{} were drawn for 6", files(&cache));
}

#[test]
fn a_picture_that_is_there_is_there_at_once() {
    let library = Library::new();
    let cache = library.cache();
    let pool = PicturePool::new(cache.clone());
    let first = pool.thumbnail(&halo(9.0), SIZE, true, Priority::Visible).wait().expect("a drawing");
    let again = pool.thumbnail(&halo(9.0), SIZE, true, Priority::Visible).ready().expect("at once").expect("a drawing");
    assert!(first.id == again.id && Arc::ptr_eq(&first.bgra, &again.bgra));
    assert!(cache.memory_bytes() == first.bytes() && cache.known(&halo(9.0), SIZE).is_some());

    // After a relaunch it comes from its file, and nothing is drawn.
    cache.empty_memory();
    assert!(cache.memory_bytes() == 0 && cache.known(&halo(9.0), SIZE).is_none());
    let read = pool.thumbnail(&halo(9.0), SIZE, true, Priority::Visible).wait().expect("a picture");
    assert!(read.id != first.id && files(&cache) == 1);
}

#[test]
fn whoever_shows_a_picture_has_the_only_copy() {
    let library = Library::new();
    let cache = library.cache();
    let first = cache.thumbnail(&halo(9.0), SIZE, true, &Cancel::new()).expect("a drawing");
    let key = PictureCache::key(&halo(9.0), SIZE);
    cache.hand_over(&key);
    assert!(cache.memory_bytes() == 0 && cache.known_key(&key).is_none());
    let again = cache.read_again(&key).expect("its file");
    assert!(again.bytes() == first.bytes() && cache.memory_bytes() == 0);

    let (one, gone) = (cache.emptied(), cache.emptied());
    drop(gone);
    assert!(one.try_recv().is_err());
    cache.empty_memory();
    cache.empty_memory();
    assert!(one.try_recv().is_ok() && one.try_recv().is_err());
}

#[test]
fn large_ones_wait_for_each_other_and_nobody_else_does() {
    let library = Library::new();
    let pool = PicturePool::new(library.cache());
    let large: Vec<_> = (0..3).map(|n| pool.thumbnail(&halo(40.0 + n as f32), PixelSize::new(2600, 1700), false, Priority::Now)).collect();
    pool.thumbnail(&halo(5.0), SIZE, false, Priority::Ahead).wait().expect("a drawing");
    assert!(large.last().is_some_and(|last| last.ready().is_none()), "a small one came last");
    large.into_iter().for_each(|wish| assert_eq!(wish.wait().expect("a drawing").width, 2600));
}

#[test]
fn two_askers_share_one_drawing() {
    let library = Library::new();
    let pool = PicturePool::new(library.cache());
    let large = PixelSize::new(1600, 1000);
    let busy: Vec<_> = (0..3).map(|n| pool.thumbnail(&halo(40.0 + n as f32), large, false, Priority::Now)).collect();
    let [one, two, three] =
        [Priority::Ahead, Priority::Visible, Priority::Ahead].map(|priority| pool.thumbnail(&halo(5.0), SIZE, false, priority));
    // One that changes its mind doesn't take the picture from the others.
    drop(three);
    let (one, two) = (one.wait().expect("a drawing"), two.wait().expect("a drawing"));
    assert_eq!(one.id, two.id);
    drop(busy);
}

#[test]
fn looked_at_once_leaves_no_file() {
    let library = Library::new();
    let cache = library.cache();
    let pool = PicturePool::new(cache.clone());
    pool.thumbnail(&halo(7.0), SIZE, false, Priority::Visible).wait().expect("a drawing");
    assert_eq!(files(&cache), 0);
}

#[test]
fn a_problem_reaches_every_asker_and_a_closed_pool_answers() {
    let library = Library::new();
    let pool = PicturePool::new(library.cache());
    let missing = on_photo("nope.heic", 3.0);
    let askers = [(); 2].map(|()| pool.thumbnail(&missing, SIZE, true, Priority::Visible));
    for asker in askers {
        assert_eq!(asker.wait().err(), Some(RenderError::PhotoMissing));
    }
    let late: Vec<_> =
        (0..20).map(|n| pool.thumbnail(&halo(60.0 + n as f32), PixelSize::new(1600, 1000), false, Priority::Visible)).collect();
    drop(pool);
    let answers: Vec<_> = late.into_iter().map(|wish| wish.wait()).collect();
    assert!(answers.iter().any(|answer| answer.as_ref().err() == Some(&RenderError::Cancelled)));
}

/// What the pointer is on goes before everything else, and what came last before what came first.
#[test]
fn the_most_urgent_comes_first() {
    let library = Library::new();
    let pool = PicturePool::new(library.cache());
    let large = PixelSize::new(2400, 1500);
    let busy: Vec<_> = (0..3).map(|n| pool.thumbnail(&halo(80.0 + n as f32), large, false, Priority::Now)).collect();
    std::thread::sleep(Duration::from_millis(5));
    let done = AtomicUsize::new(0);
    let places = std::thread::scope(|scope| {
        let ask = |count: f32, priority| {
            let wish = pool.thumbnail(&halo(count), large, false, priority);
            let done = &done;
            scope.spawn(move || wish.wait().map(|_| done.fetch_add(1, Ordering::SeqCst)).expect("a drawing"))
        };
        let ahead: Vec<_> = (0..6).map(|n| ask(100.0 + n as f32, Priority::Ahead)).collect();
        let first = ask(110.0, Priority::Visible);
        for n in 0..6 {
            ask(120.0 + n as f32, Priority::Visible);
        }
        let now = ask(130.0, Priority::Now);
        let place = |handle: std::thread::ScopedJoinHandle<'_, usize>| handle.join().expect("no panic");
        (place(now), place(first), ahead.into_iter().map(place).min().expect("six"))
    });
    let (now, first, ahead) = places;
    assert!(now <= 3 && first > now && ahead >= 5, "{places:?}");
    drop(busy);
}

/// Counts drawings by the looks at its photo.
struct Counted(Arc<dyn PhotoSource>, AtomicUsize);

impl PhotoSource for Counted {
    fn file(&self, source: &freshcoat_kit::PhotoBaseSource) -> Option<std::path::PathBuf> {
        self.1.fetch_add(1, Ordering::SeqCst);
        self.0.file(source)
    }
}

#[test]
fn a_drag_shows_drafts_and_ends_sharp() {
    let library = Library::new();
    let live = LivePicture::new(WallpaperRenderer::shared(), library.shelf());
    let size = PixelSize::new(3456, 2234);
    let draft = LivePicture::draft_size(size);
    assert!(draft.width * draft.height <= 1152 * 720 + 2000 && (draft.aspect() - size.aspect()).abs() < 0.002, "{draft:?}");

    let (mut frames, mut last, mut recipe) = (Vec::new(), 0, halo(6.0));
    // Half a second is plenty on a quiet Mac. On a busy one the drag goes on until there were enough.
    for step in 0..600 {
        if step >= 60 && frames.len() > 5 {
            break;
        }
        recipe = halo(6.0 + step as f32 * 0.025);
        last = live.show(&recipe, size, false);
        assert_eq!(last, live.show(&recipe, size, false), "the same again is no new wish");
        std::thread::sleep(Duration::from_millis(8));
        frames.extend(live.frames.try_recv());
    }
    assert!(frames.len() > 5, "{} drafts in the whole drag", frames.len());
    assert!(frames.iter().all(|frame| !frame.is_sharp && !frame.fades));
    assert!(frames.windows(2).all(|pair| pair[0].wish < pair[1].wish));

    let end = loop {
        let frame = live.frames.recv_blocking().expect("a picture");
        if frame.is_sharp {
            break frame;
        }
        let picture = frame.picture.expect("a draft");
        assert_eq!((picture.width as u32, picture.height as u32), (draft.width, draft.height));
    };
    let picture = end.picture.expect("a drawing");
    assert!(end.wish == last && end.fades && (picture.width as u32, picture.height as u32) == (size.width, size.height));
    let straight = common::draw(&recipe, size, &*library.shelf()).expect("a drawing");
    assert!(*picture.bgra == *straight.bgra);
}

/// While the hand moves, only drafts are drawn, and never more than one is waited for.
#[test]
fn steps_nobody_saw_are_left_out() {
    let library = Library::new();
    let file = library.0.photos().join("photo.heic");
    std::fs::create_dir_all(library.0.photos()).expect("a folder");
    // SAFETY: a constant of CoreGraphics.
    common::photo(&file, "public.heic", 1600, 1000, unsafe { objc2_core_graphics::kCGColorSpaceSRGB });
    let photos = Arc::new(Counted(library.shelf(), AtomicUsize::new(0)));
    let live = LivePicture::new(WallpaperRenderer::shared(), photos.clone());
    let recipe = |step: usize| on_photo("photo.heic", 6.0 + step as f32 * 0.1);
    for step in 0..500 {
        live.show(&recipe(step), PixelSize::new(1728, 1117), false);
    }
    let last = loop {
        let frame = live.frames.recv_blocking().expect("a picture");
        if frame.is_sharp {
            break frame;
        }
    };
    assert!(last.picture.is_ok() && photos.1.load(Ordering::SeqCst) < 20, "{} drawings", photos.1.load(Ordering::SeqCst));
    // Nothing more comes, and nothing more is drawn.
    let drawn = photos.1.load(Ordering::SeqCst);
    std::thread::sleep(LivePicture::REST * 2);
    assert!(live.frames.try_recv().is_err() && photos.1.load(Ordering::SeqCst) == drawn);
    live.again();
    assert!(live.frames.recv_blocking().is_ok_and(|frame| frame.fades && !frame.is_sharp));
}

#[test]
fn closing_it_stops_the_large_drawing() {
    let library = Library::new();
    let live = LivePicture::new(WallpaperRenderer::shared(), library.shelf());
    let frames = live.frames.clone();
    live.show(&starter("deep-field").recipe, PixelSize::new(3456, 2234), true);
    assert!(frames.recv_blocking().is_ok_and(|frame| !frame.is_sharp));
    std::thread::sleep(LivePicture::REST + Duration::from_millis(60));
    let closed = Instant::now();
    drop(live);
    while frames.recv_blocking().is_ok() {}
    assert!(closed.elapsed() < Duration::from_millis(800), "{:?}", closed.elapsed());
}

#[test]
fn a_draft_is_the_same_picture_smaller() {
    let library = Library::new();
    let renderer = WallpaperRenderer::shared();
    let recipe = starter("slow-halo").recipe;
    let look = |quality| renderer.image(&recipe, SIZE, quality, &*library.shelf(), &freshcoat_render::Cancel::new()).expect("a drawing");
    let (draft, full) = (look(Quality::Draft), look(Quality::Full));
    let away: u64 = draft.bgra.iter().zip(&*full.bgra).map(|(a, b)| u64::from(a.abs_diff(*b))).sum();
    assert!(draft.bgra != full.bgra && away / (480 * 300 * 4) < 6);
}
