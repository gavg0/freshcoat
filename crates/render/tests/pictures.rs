//! Pictures and photos: drawing, thumbnails, and what is kept in memory and on disk.

mod common;

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use common::{Library, OnePhoto, draw, eventually, photo, pixels, starter};
use freshcoat_kit::{EffectKind, Layer, Palette, PhotoBase, PhotoBaseSource, PixelSize, PosterLayout, Recipe, ShapeKind};
use freshcoat_render::{
    Bitmap, Cancel, DrawingFiles, MacPhotos, PhotoFile, PhotoShelf, PhotoSource, PictureCache, Quality, RenderError, WallpaperRenderer,
};
use objc2_core_graphics::{kCGColorSpaceDisplayP3, kCGColorSpaceSRGB};
use objc2_image_io::CGImageSource;

const SIZE: PixelSize = PixelSize { width: 320, height: 200 };

fn on_photo(name: &str) -> Recipe {
    Recipe::new(freshcoat_kit::Base::Photo(PhotoBase::file(name)), Palette::RING.colors)
}

#[test]
fn a_picture_from_a_file_keeps_its_pixels_and_its_colours() {
    // SAFETY: constants of CoreGraphics.
    for space in unsafe { [kCGColorSpaceSRGB, kCGColorSpaceDisplayP3] } {
        let library = Library::new();
        let file = library.file("photo.heic");
        photo(&file, "public.heic", 320, 200, space);
        let image = Bitmap::read(&file).expect("a picture");
        let url = objc2_core_foundation::CFURL::from_file_path(&file).expect("a path");
        // SAFETY: a file, and no options.
        let plain = unsafe { CGImageSource::with_url(&url, None).and_then(|source| source.image_at_index(0, None)) }.expect("a picture");
        assert_eq!(image.space_name(), Some(space.to_string()));
        assert!(*image.bgra == *pixels(&plain));
        assert!(image.bgra.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 255));
    }
}

#[test]
fn for_the_screen_everything_is_srgb() {
    let library = Library::new();
    let file = library.file("photo.heic");
    // SAFETY: a constant of CoreGraphics.
    photo(&file, "public.heic", 320, 200, unsafe { kCGColorSpaceDisplayP3 });
    let wide = Bitmap::read(&file).expect("a picture");
    let drawn = wide.drawn().expect("room");
    assert!(!wide.is_srgb() && (drawn.width, drawn.height) == (320, 200));
    // Full red of Display P3 is out of reach, so it lands on the edge.
    let (theirs, ours) = (wide.bgra[2], drawn.pixel(0, 199)[2]);
    assert!(ours == 255 && theirs >= 250, "{ours} from {theirs}");
    assert_ne!(*wide.bgra, *drawn.bgra);
    let plain = draw(&starter("night-drops").recipe, SIZE, &OnePhoto(file)).expect("a drawing");
    let (one, two) = (plain.drawn().expect("room"), plain.drawn().expect("room"));
    assert!(Arc::ptr_eq(&one.bgra, &plain.bgra) && one.id != two.id && one.id == one.clone().id);
}

#[test]
fn thumbnails_look_the_same_drawn_and_read_again() {
    let library = Library::new();
    let recipe = starter("slow-halo").recipe;
    let straight = draw(&recipe, SIZE, &*library.shelf()).expect("a drawing");
    let drawn = library.cache().thumbnail(&recipe, SIZE, true, &Cancel::new()).expect("a drawing");
    assert!(drawn.bgra == straight.bgra);
    let again = library.cache().thumbnail(&recipe, SIZE, true, &Cancel::new()).expect("a drawing");
    assert!((again.width, again.height) == (320, 200) && again.bgra != drawn.bgra, "read from the file");
    let away: u64 = again.bgra.iter().zip(&*drawn.bgra).map(|(a, b)| u64::from(a.abs_diff(*b))).sum();
    assert!(away / (320 * 200 * 4) < 6);
}

#[test]
fn drawings_of_one_photo_share_one_load() {
    let library = Library::new();
    let file = library.file("photo.heic");
    // SAFETY: a constant of CoreGraphics.
    photo(&file, "public.heic", 1600, 1000, unsafe { kCGColorSpaceSRGB });
    let renderer = WallpaperRenderer::default();
    std::thread::scope(|scope| {
        for count in [8.0, 12.0, 16.0, 20.0] {
            let (renderer, source) = (&renderer, OnePhoto(file.clone()));
            scope.spawn(move || {
                let recipe = on_photo("photo.heic").with_layers([Layer::with(EffectKind::Reeded, [("count", count)])]);
                let image = renderer.image(&recipe, SIZE, Quality::Full, &source, &Cancel::new()).expect("a drawing");
                assert_eq!(image.width, 320);
            });
        }
    });
    assert_eq!(renderer.photos_held(), 1);
    renderer.release_photos();
    assert_eq!(renderer.photos_held(), 0);
}

#[test]
fn a_photo_goes_when_nobody_draws_with_it() {
    let library = Library::new();
    let file = library.file("photo.heic");
    // SAFETY: a constant of CoreGraphics.
    photo(&file, "public.heic", 320, 200, unsafe { kCGColorSpaceSRGB });
    let renderer = WallpaperRenderer::new(Duration::from_millis(50));
    for _ in 0..2 {
        renderer.image(&on_photo("photo.heic"), SIZE, Quality::Full, &OnePhoto(file.clone()), &Cancel::new()).expect("a drawing");
        eventually("the photo goes", || renderer.photos_held() == 0);
    }
}

#[test]
fn a_photo_that_couldnt_be_read_is_read_again() {
    let library = Library::new();
    let file = library.file("arriving.heic");
    fs::write(&file, "half a photo").expect("a file");
    let renderer = WallpaperRenderer::default();
    let look = || renderer.image(&on_photo("arriving.heic"), SIZE, Quality::Full, &OnePhoto(file.clone()), &Cancel::new());
    assert!(look().is_err() && renderer.photos_held() == 0);
    fs::remove_file(&file).expect("gone");
    // SAFETY: a constant of CoreGraphics.
    photo(&file, "public.heic", 320, 200, unsafe { kCGColorSpaceSRGB });
    assert_eq!(look().expect("a drawing").width, 320);
}

#[test]
fn draws_every_shape_and_effect_at_the_asked_size() {
    let library = Library::new();
    let size = PixelSize::new(96, 40);
    let mut recipes: Vec<Recipe> = ShapeKind::ALL.iter().map(|shape| Recipe::shaped(*shape, [], Palette::EMBER.colors)).collect();
    recipes.extend(EffectKind::ALL.iter().map(|kind| {
        let layer = if *kind == EffectKind::Text { Layer::text(PosterLayout::Centre.block(None, None)) } else { Layer::new(*kind) };
        Recipe::shaped(ShapeKind::Halo, [], Palette::RING.colors).with_layers([layer])
    }));
    for recipe in recipes {
        let image = draw(&recipe, size, &*library.shelf()).expect("a drawing");
        assert_eq!((image.width, image.height, image.size()), (96, 40, size));
        assert!(image.bgra.iter().collect::<HashSet<_>>().len() > 8, "flat picture: {recipe:?}");
    }
}

#[test]
fn a_missing_photo_says_so() {
    let library = Library::new();
    let plain = Recipe::plain(PhotoBase::file("nope.heic"));
    assert_eq!(draw(&plain, PixelSize::new(10, 10), &*library.shelf()).err(), Some(RenderError::PhotoMissing));
    assert_eq!(draw(&plain.with_grain(0.1), PixelSize::new(10, 10), &*library.shelf()).err(), Some(RenderError::PhotoMissing));
}

#[test]
fn what_nobody_waits_for_is_not_drawn() {
    let library = Library::new();
    let recipe = starter("deep-field").recipe;
    let renderer = WallpaperRenderer::shared();
    let (cancel, large) = (Cancel::new(), PixelSize::new(3456, 2234));
    cancel.cancel();
    assert_eq!(renderer.image(&recipe, large, Quality::Full, &*library.shelf(), &cancel).err(), Some(RenderError::Cancelled));
    let cancel = Cancel::new();
    std::thread::scope(|scope| {
        let drawing = scope.spawn(|| renderer.image(&recipe, large, Quality::Full, &*library.shelf(), &cancel).err());
        std::thread::sleep(Duration::from_millis(60));
        cancel.cancel();
        assert_eq!(drawing.join().expect("no panic"), Some(RenderError::Cancelled));
    });
    let error = renderer.image(&recipe, PixelSize::new(9000, 10), Quality::Full, &*library.shelf(), &Cancel::new()).err();
    assert_eq!(error, Some(RenderError::TooLarge));
}

#[test]
fn a_photo_is_kept_once_under_its_content() {
    let library = Library::new();
    let (file, folder) = (library.file("in.png"), &library.0);
    // SAFETY: constants of CoreGraphics.
    let (srgb, p3) = unsafe { (kCGColorSpaceSRGB, kCGColorSpaceDisplayP3) };
    photo(&file, "public.png", 64, 40, srgb);
    let first = PhotoFile::import(&file, folder).expect("a photo");
    assert_eq!(Ok(&first), PhotoFile::import(&file, folder).as_ref());
    assert!(library.shelf().file(&first).is_some_and(|file| file.extension().is_some_and(|kind| kind == "png")));
    assert_eq!(library.shelf().file(&PhotoBaseSource::File("../state.json".into())), None);

    // One no display shows as it is becomes a HEIC, in its own colours.
    let scan = library.file("scan.tiff");
    photo(&scan, "public.tiff", 300, 200, p3);
    let stored = PhotoFile::import(&scan, folder).expect("a photo");
    let stored = library.shelf().file(&stored).expect("a file");
    assert_eq!(stored.extension().and_then(|kind| kind.to_str()), Some("heic"));
    let info = PhotoFile::info(&stored).expect("a photo");
    assert_eq!((info.width, info.height, info.frames, info.kind.as_str()), (300, 200, 1, "public.heic"));
    assert_eq!(Bitmap::read(&stored).and_then(|photo| photo.space_name()), Some(p3.to_string()));

    fs::write(&file, "no photo").expect("a file");
    let error = PhotoFile::import(&file, folder).expect_err("no photo");
    assert_eq!(error.to_string(), "in.png isn't a photo Freshcoat can read.");
}

/// macOS's folder, for the test in memory.
#[derive(Default)]
struct Shop {
    there: Mutex<HashMap<String, PathBuf>>,
    seen: Mutex<Option<Arc<HashMap<String, PathBuf>>>>,
}

impl MacPhotos for Shop {
    fn files(&self, again: bool) -> Arc<HashMap<String, PathBuf>> {
        let mut seen = self.seen.lock().expect("no panic");
        if again {
            *seen = None;
        }
        seen.get_or_insert_with(|| Arc::new(self.there.lock().expect("no panic").clone())).clone()
    }
}

#[test]
fn a_wallpaper_downloaded_later_is_found() {
    let library = Library::new();
    let shops: [Arc<Shop>; 2] = Default::default();
    let shelf = PhotoShelf::new(library.0.clone(), shops[0].clone()).with_patience(Duration::ZERO);
    let patient = PhotoShelf::new(library.0.clone(), shops[1].clone());
    let (id, file) = ("Test Wallpaper", library.file("Test Wallpaper.heic"));
    let wanted = PhotoBaseSource::Mac(id.into());
    assert!(shelf.file(&wanted).is_none() && patient.file(&wanted).is_none());
    fs::write(&file, [1]).expect("a file");
    for shop in &shops {
        shop.there.lock().expect("no panic").insert(id.into(), file.clone());
    }
    assert_eq!(shelf.file(&wanted).as_ref(), Some(&file));
    assert!(patient.file(&wanted).is_none(), "one that really is missing isn't searched for at every look");
    fs::remove_file(&file).expect("gone");
    assert!(shelf.file(&wanted).is_none());
}

fn put(file: &Path, bytes: usize, age: u64) {
    fs::create_dir_all(file.parent().expect("a folder")).expect("a folder");
    fs::write(file, vec![0; bytes]).expect("a file");
    set_age(file, age);
}

fn set_age(file: &Path, age: u64) {
    let date = SystemTime::now() - Duration::from_secs(age);
    File::options().append(true).open(file).and_then(|file| file.set_modified(date)).expect("a date");
}

fn names(folder: &Path) -> Vec<String> {
    let mut all: Vec<String> =
        fs::read_dir(folder).expect("a folder").flatten().filter_map(|entry| entry.file_name().into_string().ok()).collect();
    all.sort();
    all
}

#[test]
fn trimming_starts_with_what_was_not_used_the_longest() {
    let library = Library::new();
    let desktop = library.0.desktop();
    for (name, age) in [("old.heic", 500), ("older-but-shown.heic", 900), ("new.heic", 0)] {
        put(&desktop.join(name), 100, age);
    }
    DrawingFiles::trim(&desktop, &HashSet::from(["older-but-shown.heic".to_owned()]), 150);
    assert_eq!(names(&desktop), ["new.heic", "older-but-shown.heic"]);
}

#[test]
fn clearing_leaves_only_what_the_desktops_need() {
    let library = Library::new();
    let (desktop, thumbnails) = (library.0.desktop(), library.file("thumbnails"));
    put(&desktop.join("shown.heic"), 100, 9000);
    put(&desktop.join("yesterday.heic"), 200, 86_400);
    put(&desktop.join("just-drawn.heic"), 40, 2);
    put(&library.0.tones(), 10, 9000);
    put(&thumbnails.join("a.heic"), 7, 1);
    let drawings = DrawingFiles::new(library.0.clone(), thumbnails);
    assert_eq!(drawings.bytes(), 347);
    drawings.clear(&HashSet::from(["shown.heic".to_owned()]));
    assert_eq!(drawings.bytes(), 140);
    assert_eq!(names(&desktop), ["just-drawn.heic", "shown.heic", "tones.json"]);
}

#[test]
fn a_thumbnail_that_is_looked_at_counts_as_used() {
    let library = Library::new();
    let (recipe, size) = (starter("slow-halo").recipe, PixelSize::new(48, 30));
    let cache = library.cache();
    let file = cache.thumbnails().join(format!("{}.heic", PictureCache::key(&recipe, size)));
    cache.thumbnail(&recipe, size, true, &Cancel::new()).expect("a drawing");
    set_age(&file, 9000);
    // As after a relaunch: read from disk, not from memory.
    library.cache().thumbnail(&recipe, size, true, &Cancel::new()).expect("a drawing");
    let used = fs::metadata(&file).and_then(|about| about.modified()).expect("a date");
    assert!(used.elapsed().is_ok_and(|age| age < Duration::from_secs(60)));
}

#[test]
fn a_file_for_a_display_is_drawn_once() {
    let library = Library::new();
    let (recipe, size, cache) = (starter("night-drops").recipe, PixelSize::new(300, 200), library.cache());
    let file = cache.desktop_file(&recipe, size, &library.0, &Cancel::new()).expect("a file");
    assert!(file.starts_with(library.0.desktop()) && names(&library.0.desktop()).len() == 1);
    set_age(&file, 9000);
    let written = fs::metadata(&file).expect("a file").len();
    assert_eq!(cache.desktop_file(&recipe, size, &library.0, &Cancel::new()).as_ref(), Ok(&file));
    let about = fs::metadata(&file).expect("a file");
    assert!(about.len() == written && about.modified().is_ok_and(|date| date.elapsed().is_ok_and(|age| age < Duration::from_secs(60))));
    let info = PhotoFile::info(&file).expect("a picture");
    assert_eq!((info.width, info.height, info.kind.as_str()), (300, 200, "public.heic"));
}
