use std::ffi::c_void;
use std::fs;
use std::path::Path;
use std::ptr::{NonNull, null};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

use freshcoat_kit::PixelSize;
use objc2::rc::autoreleasepool;
use objc2_core_foundation::{CFMutableData, CFNumber, CFRetained, CFString};
use objc2_core_graphics::{CGBitmapInfo, CGColorRenderingIntent, CGDataProvider, CGImage};
use objc2_image_io::{CGImageDestination, CGImageSource, kCGImageDestinationLossyCompressionQuality, kCGImageSourceShouldCache};

use crate::RenderError;
use crate::cg::{self, OPAQUE_BGRA, OPAQUE_RGBA, Space};

/// What a picture can be written as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageFormat {
    Heic,
    Png,
    Jpeg,
}

impl ImageFormat {
    /// By the ending of a file: "png", "JPG".
    pub fn of(ending: &str) -> Option<Self> {
        match ending.to_ascii_lowercase().as_str() {
            "png" => Some(Self::Png),
            "jpg" | "jpeg" => Some(Self::Jpeg),
            "heic" => Some(Self::Heic),
            _ => None,
        }
    }

    fn kind(self) -> &'static str {
        match self {
            Self::Heic => "public.heic",
            Self::Png => "public.png",
            Self::Jpeg => "public.jpeg",
        }
    }
}

/// A drawn picture ready for the screen: premultiplied BGRA in sRGB, rows without padding, always opaque.
#[derive(Clone)]
pub struct Drawn {
    pub width: usize,
    pub height: usize,
    pub bgra: Arc<[u8]>,
    /// Another one for every drawing, the same for its clones: what a texture cache can go by.
    pub id: u64,
}

impl Drawn {
    pub fn new(width: usize, height: usize, bgra: Arc<[u8]>) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self { width, height, bgra, id: NEXT.fetch_add(1, Ordering::Relaxed) }
    }

    pub fn bytes(&self) -> usize {
        self.bgra.len()
    }

    /// The four bytes at a place: blue, green, red, alpha.
    pub fn pixel(&self, x: usize, y: usize) -> [u8; 4] {
        let at = (y * self.width + x) * 4;
        [self.bgra[at], self.bgra[at + 1], self.bgra[at + 2], self.bgra[at + 3]]
    }
}

impl std::fmt::Debug for Drawn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Drawn {{ {} × {}, id {} }}", self.width, self.height, self.id)
    }
}

/// A picture's pixels in their own colour space, for files and for measuring. Opaque BGRA, rows without padding.
#[derive(Clone)]
pub struct Bitmap {
    pub width: usize,
    pub height: usize,
    pub bgra: Arc<[u8]>,
    space: Space,
}

impl Bitmap {
    /// `bgra` must hold four bytes for every pixel, the fourth one 255.
    pub(crate) fn new(width: usize, height: usize, bgra: Arc<[u8]>, space: Space) -> Self {
        assert_eq!(bgra.len(), width * height * 4);
        Self { width, height, bgra, space }
    }

    pub fn size(&self) -> PixelSize {
        PixelSize::new(self.width as u32, self.height as u32)
    }

    /// "kCGColorSpaceDisplayP3". Nil for one without a name.
    pub fn space_name(&self) -> Option<String> {
        self.space.name()
    }

    pub fn is_srgb(&self) -> bool {
        self.space.is_srgb()
    }

    /// Makes room for a picture and lets `fill` write its pixels.
    pub(crate) fn filled(
        width: usize,
        height: usize,
        space: Space,
        fill: impl FnOnce(&mut [u8], &Space) -> Result<(), RenderError>,
    ) -> Result<Self, RenderError> {
        // SAFETY: zeroes are bytes like any other.
        let mut bytes = unsafe { Arc::<[u8]>::new_zeroed_slice(width * height * 4).assume_init() };
        if let Some(pixels) = Arc::get_mut(&mut bytes) {
            fill(pixels, &space)?;
        }
        Ok(Self::new(width, height, bytes, space))
    }

    /// Draws `image` into a picture of this size. `rect` is in its pixels, y up, and must cover all of it.
    pub(crate) fn drawing(image: &CGImage, width: usize, height: usize, rect: objc2_core_foundation::CGRect) -> Result<Self, RenderError> {
        let space = Space::of(image).map_or_else(Space::srgb, Ok)?;
        let is_scaled = (rect.size.width, rect.size.height) != (CGImage::width(Some(image)) as f64, CGImage::height(Some(image)) as f64);
        Self::filled(width, height, space, |pixels, space| {
            if is_scaled {
                // CoreGraphics rounds a scaled photo differently per layout. With another one than this, every picture on a
                // photo would change a little.
                cg::context(pixels, width, height, 4, space.get(), OPAQUE_RGBA)?.draw(image, rect);
                for pixel in pixels.as_chunks_mut::<4>().0 {
                    *pixel = [pixel[2], pixel[1], pixel[0], 255];
                }
            } else {
                cg::context(pixels, width, height, 4, space.get(), OPAQUE_BGRA)?.draw(image, rect);
                close(pixels);
            }
            Ok(())
        })
    }

    /// The whole image at its own size.
    pub(crate) fn from_image(image: &CGImage) -> Result<Self, RenderError> {
        let (width, height) = (CGImage::width(Some(image)), CGImage::height(Some(image)));
        Self::drawing(image, width, height, cg::rect(0.0, 0.0, width as f64, height as f64))
    }

    /// Without copying: the image holds on to the pixels.
    pub(crate) fn image(&self) -> Result<CFRetained<CGImage>, RenderError> {
        unsafe extern "C-unwind" fn release(info: *mut c_void, _: NonNull<c_void>, _: usize) {
            // SAFETY: made by `Box::into_raw` below, and CoreGraphics calls this once.
            drop(unsafe { Box::from_raw(info.cast::<Arc<[u8]>>()) });
        }
        let held = Box::into_raw(Box::new(self.bgra.clone()));
        // SAFETY: the pixels never change and stay until `release`.
        let provider = unsafe { CGDataProvider::with_data(held.cast(), self.bgra.as_ptr().cast(), self.bgra.len(), Some(release)) };
        let Some(provider) = provider else {
            // SAFETY: CoreGraphics didn't take it.
            drop(unsafe { Box::from_raw(held) });
            return Err(RenderError::failed("Not enough memory."));
        };
        let layout = CGBitmapInfo(OPAQUE_BGRA);
        // SAFETY: sizes and layout describe the provider's bytes.
        unsafe {
            CGImage::new(
                self.width,
                self.height,
                8,
                32,
                self.width * 4,
                Some(self.space.get()),
                layout,
                Some(&provider),
                null(),
                true,
                CGColorRenderingIntent::RenderingIntentDefault,
            )
        }
        .ok_or_else(|| RenderError::failed("The picture couldn't be read back."))
    }

    /// For the screen. Shares the pixels when they are sRGB already.
    pub fn drawn(&self) -> Result<Drawn, RenderError> {
        if self.is_srgb() {
            return Ok(Drawn::new(self.width, self.height, self.bgra.clone()));
        }
        autoreleasepool(|_| {
            let image = self.image()?;
            let made = Self::filled(self.width, self.height, Space::srgb()?, |pixels, space| {
                let all = cg::rect(0.0, 0.0, self.width as f64, self.height as f64);
                cg::context(pixels, self.width, self.height, 4, space.get(), OPAQUE_BGRA)?.draw(&image, all);
                close(pixels);
                Ok(())
            })?;
            Ok(Drawn::new(made.width, made.height, made.bgra))
        })
    }

    /// Reads any picture file as it is, decoded. Nil when it can't be read.
    pub fn read(file: &Path) -> Option<Self> {
        autoreleasepool(|_| {
            // It is drawn once into our own pixels. ImageIO would keep its copy, and take longer.
            let no = objc2_core_foundation::CFBoolean::new(false);
            // SAFETY: the options are what ImageIO documents, and `url` is a file.
            unsafe {
                let options = cg::dictionary(&[(kCGImageSourceShouldCache, no)]);
                let source = CGImageSource::with_url(&*cg::url(file).ok()?, None)?;
                let image = source.image_at_index(0, Some(options.as_opaque()))?;
                Self::from_image(&image).ok()
            }
        })
    }

    /// Writes a HEIC in the picture's own colour space, `quality` 0…1.
    ///
    /// Written beside its place and moved in, so nobody ever reads half a picture.
    pub fn write(&self, file: &Path, quality: f64) -> Result<(), RenderError> {
        self.write_as(ImageFormat::Heic, file, quality)
    }

    /// The same as another kind of file. A PNG has no `quality`.
    pub fn write_as(&self, format: ImageFormat, file: &Path, quality: f64) -> Result<(), RenderError> {
        static TURN: AtomicU64 = AtomicU64::new(0);
        let folder = file.parent().ok_or_else(|| RenderError::failed("The picture couldn't be saved."))?;
        fs::create_dir_all(folder).map_err(|error| RenderError::failed(format!("The picture couldn't be saved: {error}")))?;
        let draft = folder.join(format!(".{}-{}.image", std::process::id(), TURN.fetch_add(1, Ordering::Relaxed)));
        let written = cg::url(&draft)
            .and_then(|url| {
                let kind = CFString::from_static_str(format.kind());
                // SAFETY: `url` is a file.
                self.encode(quality, || unsafe { CGImageDestination::with_url(&url, &kind, 1, None) })
            })
            .and_then(|()| {
                fs::rename(&draft, file).map_err(|error| RenderError::failed(format!("The picture couldn't be saved: {error}")))
            });
        if written.is_err() {
            let _ = fs::remove_file(&draft);
        }
        written
    }

    /// A HEIC as bytes.
    pub fn encoded(&self, quality: f64) -> Result<Vec<u8>, RenderError> {
        self.encoded_as(ImageFormat::Heic, quality)
    }

    pub fn encoded_as(&self, format: ImageFormat, quality: f64) -> Result<Vec<u8>, RenderError> {
        let data = CFMutableData::new(None, 0).ok_or_else(|| RenderError::failed("Not enough memory."))?;
        let kind = CFString::from_static_str(format.kind());
        // SAFETY: the data grows as needed.
        self.encode(quality, || unsafe { CGImageDestination::with_data(&data, &kind, 1, None) })?;
        Ok(data.to_vec())
    }

    fn encode(&self, quality: f64, to: impl FnOnce() -> Option<CFRetained<CGImageDestination>>) -> Result<(), RenderError> {
        autoreleasepool(|_| {
            let image = self.image()?;
            let quality = CFNumber::new_f64(quality);
            let out = to().ok_or_else(|| RenderError::failed("The picture couldn't be saved."))?;
            // SAFETY: the option is what ImageIO documents.
            unsafe {
                let options = cg::dictionary(&[(kCGImageDestinationLossyCompressionQuality, &quality)]);
                out.add_image(&image, Some(options.as_opaque()));
                if out.finalize() { Ok(()) } else { Err(RenderError::failed("The picture couldn't be saved. The disk may be full.")) }
            }
        })
    }
}

/// CoreGraphics leaves the fourth byte of an opaque picture alone; whoever shows it reads it as alpha.
fn close(pixels: &mut [u8]) {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel[3] = 255;
    }
}
