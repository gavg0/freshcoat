//! Photo files: reading them upright and small enough, and bringing one into the library.

use std::fs;
use std::path::Path;

use freshcoat_kit::{ImportError, PhotoBaseSource, WallpaperFolder};
use objc2::rc::autoreleasepool;
use objc2_core_foundation::{CFBoolean, CFNumber, CFRetained, CFString, CFType};
use objc2_core_graphics::CGImage;
use objc2_image_io::{
    CGImageSource, kCGImagePropertyOrientation, kCGImagePropertyPixelHeight, kCGImagePropertyPixelWidth,
    kCGImageSourceCreateThumbnailFromImageAlways, kCGImageSourceCreateThumbnailWithTransform, kCGImageSourceShouldCacheImmediately,
    kCGImageSourceThumbnailMaxPixelSize,
};

use crate::{Bitmap, RenderError, cg};

/// What a file says about itself, read from its header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PhotoInfo {
    /// As one sees it: some photos lie on their side and say so.
    pub width: usize,
    pub height: usize,
    /// More than one in a dynamic wallpaper.
    pub frames: usize,
    /// "public.heic"
    pub kind: String,
}

pub struct PhotoFile;

impl PhotoFile {
    /// Nil when it isn't a picture ImageIO can read.
    pub fn info(file: &Path) -> Option<PhotoInfo> {
        autoreleasepool(|_| {
            // SAFETY: `url` is a file, and the properties are a dictionary with string keys.
            unsafe {
                let source = CGImageSource::with_url(&*cg::url(file).ok()?, None)?;
                let frames = source.count();
                let kind = source.r#type()?.to_string();
                let about = source.properties_at_index(0, None)?;
                let about = about.cast_unchecked::<CFString, CFType>();
                let number = |key: &CFString| about.get(key)?.downcast_ref::<CFNumber>()?.as_i64();
                let (width, height) = (number(kCGImagePropertyPixelWidth)?, number(kCGImagePropertyPixelHeight)?);
                let lies = number(kCGImagePropertyOrientation).is_some_and(|way| way >= 5);
                let (width, height) = if lies { (height, width) } else { (width, height) };
                (frames > 0 && width > 0 && height > 0).then_some(PhotoInfo {
                    width: width as usize,
                    height: height as usize,
                    frames,
                    kind,
                })
            }
        })
    }

    /// Copies a dropped photo into the library, named by its content, so the same photo is kept once. Off the main thread.
    /// Photos larger than any display needs are kept at 8192 pixels.
    pub fn import(file: &Path, folder: &WallpaperFolder) -> Result<PhotoBaseSource, RenderError> {
        const LARGEST: usize = 8192;
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        let no_photo = || RenderError::Failed(ImportError::NotAPhoto(name.to_string()).to_string());
        let unsaved = |error: std::io::Error| RenderError::Failed(format!("{name} couldn't be copied: {error}"));
        let info = Self::info(file).ok_or_else(no_photo)?;
        let longest = info.width.max(info.height);
        let known = match info.kind.as_str() {
            "public.jpeg" => Some("jpeg"),
            "public.heic" => Some("heic"),
            "public.png" => Some("png"),
            _ => None,
        };
        let (bytes, extension) = match known.filter(|_| longest <= LARGEST) {
            Some(extension) => (fs::read(file).map_err(unsaved)?, extension),
            None => (Self::load(file, 0, longest.min(LARGEST)).and_then(|photo| photo.encoded(0.92)).map_err(|_| no_photo())?, "heic"),
        };
        folder.store_photo(&bytes, extension).map_err(unsaved)
    }

    /// Upright, at most `longest` pixels on its long side, in its own colours.
    pub fn load(file: &Path, frame: i64, longest: usize) -> Result<Bitmap, RenderError> {
        autoreleasepool(|_| Bitmap::from_image(&*Self::image(file, frame, longest)?))
    }

    pub(crate) fn image(file: &Path, frame: i64, longest: usize) -> Result<CFRetained<CGImage>, RenderError> {
        let (yes, longest) = (CFBoolean::new(true), CFNumber::new_i64(longest as i64));
        // SAFETY: the options are what ImageIO documents, and `url` is a file.
        unsafe {
            let source = CGImageSource::with_url(&*cg::url(file)?, None).ok_or(RenderError::PhotoMissing)?;
            let last = source.count().saturating_sub(1);
            let options = cg::dictionary(&[
                (kCGImageSourceCreateThumbnailFromImageAlways, yes),
                (kCGImageSourceThumbnailMaxPixelSize, &longest),
                (kCGImageSourceCreateThumbnailWithTransform, yes),
                (kCGImageSourceShouldCacheImmediately, yes),
            ]);
            source.thumbnail_at_index((frame.max(0) as usize).min(last), Some(options.as_opaque())).ok_or(RenderError::PhotoUnreadable)
        }
    }
}
