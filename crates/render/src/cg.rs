//! The few CoreGraphics pieces every module here needs.

use std::ffi::c_void;
use std::path::Path;

use objc2_core_foundation::{CFDictionary, CFRetained, CFString, CFType, CFURL, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGColorSpace, CGColorSpaceModel, CGContext, CGImage, CGImageAlphaInfo, CGImageByteOrderInfo,
    CGInterpolationQuality, kCGColorSpaceSRGB,
};

use crate::RenderError;

/// Blue, green, red, nothing: how `Bitmap` keeps its pixels.
pub const OPAQUE_BGRA: u32 = CGImageAlphaInfo::NoneSkipFirst.0 | CGImageByteOrderInfo::Order32Little.0;

/// Red, green, blue, nothing.
pub const OPAQUE_RGBA: u32 = CGImageAlphaInfo::NoneSkipLast.0;

/// An immutable colour space, which CoreGraphics lets any thread read.
#[derive(Clone)]
pub struct Space(CFRetained<CGColorSpace>);

// SAFETY: colour spaces never change once made, and their reference count is atomic.
unsafe impl Send for Space {}
unsafe impl Sync for Space {}

impl Space {
    pub fn named(name: &CFString) -> Option<Self> {
        CGColorSpace::with_name(Some(name)).map(Self)
    }

    pub fn srgb() -> Result<Self, RenderError> {
        // SAFETY: a constant of CoreGraphics.
        Self::named(unsafe { kCGColorSpaceSRGB }).ok_or_else(|| RenderError::failed("Not enough memory."))
    }

    /// The image's own colours, if pictures can be drawn in them.
    pub fn of(image: &CGImage) -> Option<Self> {
        CGImage::color_space(Some(image))
            .filter(|space| space.supports_output() && CGColorSpace::model(Some(space)) == CGColorSpaceModel::RGB)
            .map(Self)
    }

    pub fn name(&self) -> Option<String> {
        CGColorSpace::name(Some(&self.0)).map(|name| name.to_string())
    }

    pub fn is_srgb(&self) -> bool {
        // SAFETY: as above.
        CGColorSpace::name(Some(&self.0)).is_some_and(|name| *name == *unsafe { kCGColorSpaceSRGB })
    }

    pub fn get(&self) -> &CGColorSpace {
        &self.0
    }
}

/// A context that draws into `pixels`, whose rows are `width * bytes` long.
pub fn context<'a>(
    pixels: &'a mut [u8],
    width: usize,
    height: usize,
    bytes: usize,
    space: &CGColorSpace,
    layout: u32,
) -> Result<Canvas<'a>, RenderError> {
    assert!(pixels.len() >= width * height * bytes);
    // SAFETY: the memory is large enough and borrowed for as long as the context lives.
    let made = unsafe { CGBitmapContextCreate(pixels.as_mut_ptr().cast::<c_void>(), width, height, 8, width * bytes, Some(space), layout) };
    made.map(|context| Canvas { context, _pixels: std::marker::PhantomData }).ok_or_else(|| RenderError::failed("Not enough memory."))
}

pub struct Canvas<'a> {
    context: CFRetained<CGContext>,
    _pixels: std::marker::PhantomData<&'a mut [u8]>,
}

impl Canvas<'_> {
    pub fn get(&self) -> &CGContext {
        &self.context
    }

    pub fn draw(&self, image: &CGImage, rect: CGRect) {
        CGContext::set_interpolation_quality(Some(&self.context), CGInterpolationQuality::High);
        CGContext::draw_image(Some(&self.context), rect, Some(image));
    }
}

pub fn rect(x: f64, y: f64, width: f64, height: f64) -> CGRect {
    CGRect::new(CGPoint::new(x, y), CGSize::new(width, height))
}

pub fn dictionary(entries: &[(&CFString, &CFType)]) -> CFRetained<CFDictionary<CFString, CFType>> {
    let (keys, values): (Vec<&CFString>, Vec<&CFType>) = entries.iter().copied().unzip();
    CFDictionary::from_slices(&keys, &values)
}

pub fn url(file: &Path) -> Result<CFRetained<CFURL>, RenderError> {
    CFURL::from_file_path(file).ok_or_else(|| RenderError::failed(format!("Not a file path: {}", file.display())))
}
