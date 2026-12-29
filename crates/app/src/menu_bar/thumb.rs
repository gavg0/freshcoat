//! A drawn picture as one AppKit can show.

use freshcoat_render::Drawn;
use objc2::{AnyThread, rc::Retained};
use objc2_app_kit::{NSBitmapImageRep, NSDeviceRGBColorSpace, NSImage};
use objc2_foundation::NSSize;

/// Points for every pixel of a drawn picture.
const SCALE: f64 = 0.5;

/// `radius` is in points, 0 for square corners.
pub fn image(picture: &Drawn, radius: f32) -> Option<Retained<NSImage>> {
    let (wide, tall) = (picture.width, picture.height);
    // SAFETY: with no planes given AppKit makes the memory itself, and the format is one it knows.
    let bitmap = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            std::ptr::null_mut(),
            wide as isize,
            tall as isize,
            8,
            4,
            true,
            false,
            NSDeviceRGBColorSpace,
            (wide * 4) as isize,
            32,
        )
    }?;
    let bytes = rounded(picture, radius / SCALE as f32);
    let data = bitmap.bitmapData();
    if data.is_null() {
        return None;
    }
    // SAFETY: AppKit made room for `tall` rows of `wide * 4` bytes, as it was told above.
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), data, bytes.len()) };
    let size = NSSize::new(wide as f64 * SCALE, tall as f64 * SCALE);
    let image = NSImage::initWithSize(NSImage::alloc(), size);
    image.addRepresentation(&bitmap);
    Some(image)
}

/// Premultiplied RGBA with rounded corners.
fn rounded(picture: &Drawn, radius: f32) -> Vec<u8> {
    let (wide, tall) = (picture.width, picture.height);
    let mut bytes = Vec::with_capacity(wide * tall * 4);
    for y in 0..tall {
        for x in 0..wide {
            let part = corner(x, wide, radius).hypot(corner(y, tall, radius));
            let cover = if radius > 0.0 { (radius - part + 0.5).clamp(0.0, 1.0) } else { 1.0 };
            let [b, g, r, a] = picture.pixel(x, y);
            bytes.extend([r, g, b, a].map(|value| (f32::from(value) * cover).round() as u8));
        }
    }
    bytes
}

/// How far a pixel's middle is into the corner's square, from where that begins.
fn corner(at: usize, side: usize, radius: f32) -> f32 {
    let (at, side) = (at as f32 + 0.5, side as f32);
    (radius - at).max(at - (side - radius)).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_corners_go() {
        let picture = Drawn::new(20, 12, [10, 20, 30, 255].repeat(240).into());
        let bytes = rounded(&picture, 5.0);
        let pixel = |x: usize, y: usize| bytes[(y * 20 + x) * 4..][..4].to_vec();
        assert_eq!(pixel(0, 0), [0, 0, 0, 0]);
        assert_eq!(pixel(19, 11), [0, 0, 0, 0]);
        assert_eq!(pixel(10, 0), [30, 20, 10, 255]);
        assert_eq!(pixel(0, 6), [30, 20, 10, 255]);
        assert_eq!(rounded(&picture, 0.0), [30, 20, 10, 255].repeat(240));
    }
}
