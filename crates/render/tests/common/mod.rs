#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use freshcoat_kit::{PhotoBaseSource, Picture, PixelSize, Recipe, Samples, WallpaperFolder};
use freshcoat_render::{Bitmap, Cancel, PhotoShelf, PhotoSource, PictureCache, Quality, RenderError, WallpaperRenderer, set_up};
use objc2_core_foundation::{CFRetained, CFString, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGBitmapContextCreate, CGBitmapContextCreateImage, CGColor, CGColorSpace, CGContext, CGImage, CGImageAlphaInfo};
use objc2_image_io::CGImageDestination;

/// A library of its own under `target/lab/render`, gone at the end.
pub struct Library(pub WallpaperFolder);

impl Library {
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        set_up();
        let name = format!("test-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/lab/render").join(name);
        fs::create_dir_all(&root).expect("a folder for the test");
        Self(WallpaperFolder::new(root))
    }

    pub fn shelf(&self) -> Arc<PhotoShelf> {
        Arc::new(PhotoShelf::new(self.0.clone(), Arc::new(())))
    }

    pub fn cache(&self) -> Arc<PictureCache> {
        Arc::new(PictureCache::new(self.shelf(), WallpaperRenderer::shared(), self.0.root.join("thumbnails")))
    }

    pub fn file(&self, name: &str) -> PathBuf {
        self.0.root.join(name)
    }
}

impl Drop for Library {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0.root);
    }
}

pub struct NoPhotos;

impl PhotoSource for NoPhotos {
    fn file(&self, _: &PhotoBaseSource) -> Option<PathBuf> {
        None
    }
}

pub struct OnePhoto(pub PathBuf);

impl PhotoSource for OnePhoto {
    fn file(&self, _: &PhotoBaseSource) -> Option<PathBuf> {
        Some(self.0.clone())
    }
}

/// Diagonal steps between two colours, as a file of this type.
pub fn photo(file: &Path, kind: &str, width: usize, height: usize, space: &CFString) {
    let context = context(width, height, space);
    for step in 0..16 {
        let share = f64::from(step) / 15.0;
        let color = [1.0 - share * 0.8, share * 0.6, 0.2 + share * 0.5, 1.0];
        // SAFETY: four components for a colour space with three.
        let color = unsafe { CGColor::new(CGColorSpace::with_name(Some(space)).as_deref(), color.as_ptr()) };
        CGContext::set_fill_color_with_color(Some(&context), color.as_deref());
        let step = step as usize;
        let origin = CGPoint::new((width * step / 16) as f64, (height * step / 32) as f64);
        CGContext::fill_rect(Some(&context), CGRect::new(origin, CGSize::new(width as f64, height as f64)));
    }
    let image = CGBitmapContextCreateImage(Some(&context)).expect("a picture");
    let url = objc2_core_foundation::CFURL::from_file_path(file).expect("a path");
    // SAFETY: a file, and no options.
    unsafe {
        let out = CGImageDestination::with_url(&url, &CFString::from_str(kind), 1, None).expect("a file");
        out.add_image(&image, None);
        assert!(out.finalize());
    }
}

fn context(width: usize, height: usize, space: &CFString) -> CFRetained<CGContext> {
    let space = CGColorSpace::with_name(Some(space));
    // SAFETY: the context makes its own room.
    unsafe { CGBitmapContextCreate(std::ptr::null_mut(), width, height, 8, 0, space.as_deref(), CGImageAlphaInfo::NoneSkipLast.0) }
        .expect("a context")
}

/// Any image as this crate keeps pictures: BGRA in its own colour space.
pub fn pixels(image: &CGImage) -> Vec<u8> {
    let (width, height) = (CGImage::width(Some(image)), CGImage::height(Some(image)));
    let mut bytes = vec![0_u8; width * height * 4];
    let space = CGImage::color_space(Some(image));
    // SAFETY: the bytes outlive the context.
    let context = unsafe {
        CGBitmapContextCreate(bytes.as_mut_ptr().cast(), width, height, 8, width * 4, space.as_deref(), CGImageAlphaInfo::NoneSkipLast.0)
    };
    let all = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(width as f64, height as f64));
    CGContext::draw_image(context.as_deref(), all, Some(image));
    drop(context);
    for pixel in bytes.as_chunks_mut::<4>().0 {
        *pixel = [pixel[2], pixel[1], pixel[0], 255];
    }
    bytes
}

pub fn starter(name: &str) -> Picture {
    static ALL: LazyLock<Vec<Picture>> = LazyLock::new(|| {
        set_up();
        Samples::pictures().to_vec()
    });
    ALL.iter().find(|picture| picture.id == format!("starter-{name}")).unwrap_or_else(|| panic!("no starter {name}")).clone()
}

pub fn draw(recipe: &Recipe, size: PixelSize, photos: &dyn PhotoSource) -> Result<Bitmap, RenderError> {
    WallpaperRenderer::shared().image(recipe, size, Quality::Full, photos, &Cancel::new())
}

/// Waits a few seconds at most.
pub fn eventually(what: &str, is_so: impl Fn() -> bool) {
    for _ in 0..400 {
        if is_so() {
            return;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    panic!("never: {what}");
}
