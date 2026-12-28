//! Freshcoat's sign in the menu bar: a sun that has gone down halfway, its lower half in bands.

use objc2::rc::Retained;
use objc2_app_kit::{NSBezierPath, NSColor, NSImage};
use objc2_foundation::{NSPoint, NSRect, NSSize};

const SIDE: f64 = 18.0;
const RADIUS: f64 = 7.25;
/// The bands from the top: where one begins and ends below the middle, in half points so they fall on whole pixels.
const BANDS: [(f64, f64); 3] = [(1.5, 3.0), (4.0, 5.0), (6.0, 7.0)];

/// One path, in points from the lower left corner.
pub(super) fn path() -> Retained<NSBezierPath> {
    let middle = SIDE / 2.0;
    let path = NSBezierPath::bezierPath();
    // The upper half goes on a little below the middle, or it looks cut off.
    slice(&path, middle, -RADIUS, 0.5);
    for (from, to) in BANDS {
        slice(&path, middle, from, to);
    }
    path
}

/// The part of the disc between two heights below its middle.
fn slice(path: &NSBezierPath, middle: f64, from: f64, to: f64) {
    let degrees = |below: f64| (below / RADIUS).clamp(-1.0, 1.0).asin().to_degrees();
    let (top, low) = (degrees(from), degrees(to));
    let center = NSPoint::new(middle, middle);
    let corner = |angle: f64| {
        let (y, x) = angle.to_radians().sin_cos();
        NSPoint::new(middle + RADIUS * x, middle - RADIUS * y)
    };
    path.moveToPoint(corner(top));
    path.appendBezierPathWithArcWithCenter_radius_startAngle_endAngle_clockwise(center, RADIUS, -top, -low, true);
    path.lineToPoint(corner(180.0 - low));
    path.appendBezierPathWithArcWithCenter_radius_startAngle_endAngle_clockwise(center, RADIUS, low - 180.0, top - 180.0, true);
    path.closePath();
}

/// A template: macOS gives it the menu bar's colour.
pub fn image() -> Retained<NSImage> {
    let size = NSSize::new(SIDE, SIDE);
    let draw = block2::RcBlock::new(|_: NSRect| {
        NSColor::blackColor().set();
        path().fill();
        objc2::runtime::Bool::YES
    });
    let image = NSImage::imageWithSize_flipped_drawingHandler(size, false, &draw);
    image.setTemplate(true);
    image
}

/// Writes the sign into a picture, large and in the size of a menu bar: to look at.
pub fn photograph(to: &std::path::Path) -> Result<(), String> {
    use objc2::AnyThread;
    use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSDeviceRGBColorSpace, NSGraphicsContext};
    const WIDE: isize = 440;
    const TALL: isize = 380;
    // SAFETY: with no planes given AppKit makes the memory itself, and the format is one it knows.
    let bitmap = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(), std::ptr::null_mut(), WIDE, TALL, 8, 4, true, false, NSDeviceRGBColorSpace, WIDE * 4, 32,
        )
    }
    .ok_or("no bitmap")?;
    let context = NSGraphicsContext::graphicsContextWithBitmapImageRep(&bitmap).ok_or("no context")?;
    NSGraphicsContext::saveGraphicsState_class();
    NSGraphicsContext::setCurrentContext(Some(&context));
    NSColor::whiteColor().set();
    NSBezierPath::fillRect(NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(WIDE as f64, TALL as f64)));
    for (x, scale) in [(10.0, 20.0), (384.0, 2.0), (384.0, 1.0)] {
        let sign = path();
        let turn = objc2_foundation::NSAffineTransform::transform();
        turn.translateXBy_yBy(x, if scale == 1.0 { 260.0 } else { 10.0 });
        turn.scaleBy(scale);
        sign.transformUsingAffineTransform(&turn);
        NSColor::blackColor().set();
        sign.fill();
    }
    NSGraphicsContext::restoreGraphicsState_class();
    // SAFETY: no properties are given.
    let bytes = unsafe { bitmap.representationUsingType_properties(NSBitmapImageFileType::PNG, &objc2_foundation::NSDictionary::new()) };
    std::fs::write(to, bytes.ok_or("no picture")?.to_vec()).map_err(|error| error.to_string())
}
