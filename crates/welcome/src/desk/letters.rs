//! Letters as shapes, for what gpui can't do with text: give it a rim of its own.

use std::{
    ffi::c_void,
    fmt::Write,
    ptr::{NonNull, null, null_mut},
};

use gpui::{App, Bounds, Hsla, Pixels, SharedString, TransformationMatrix, Window};
use objc2_core_foundation::{CFDictionary, CFNumber, CFRetained};
use objc2_core_graphics::{CGPath, CGPathElement, CGPathElementType};
use objc2_core_text::{CTFont, CTFontDescriptor, CTFontOrientation, CTFontUIFontType, kCTFontVariationAttribute};

/// Shapes are written in so many units to the size of the type.
const EM: f32 = 1000.0;

/// A shape in one colour, drawn once for its size.
#[derive(Clone, Debug)]
pub struct Shape {
    key: SharedString,
    svg: std::rc::Rc<str>,
    /// Of the size of the type.
    pub wide: f32,
    pub high: f32,
}

impl Shape {
    fn new(key: String, body: &str, wide: f32, high: f32) -> Self {
        let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {:.1} {:.1}">{body}</svg>"#, wide * EM, high * EM);
        Self { key: key.into(), svg: svg.into(), wide, high }
    }

    pub fn paint(&self, room: Bounds<Pixels>, ink: Hsla, window: &mut Window, cx: &App) {
        let still = TransformationMatrix::unit();
        window.paint_svg(room, self.key.clone(), Some(self.svg.as_bytes()), still, ink, cx).ok();
    }
}

/// Writes outlines where `place` puts them.
struct Pen<'a> {
    path: &'a mut String,
    place: &'a dyn Fn(f32, f32) -> (f32, f32),
}

unsafe extern "C-unwind" fn write_part(pen: *mut c_void, part: NonNull<CGPathElement>) {
    // SAFETY: `outline` hands its own pen over, and CoreGraphics as many points as each kind of part has.
    let (pen, part) = unsafe { (&mut *pen.cast::<Pen>(), part.as_ref()) };
    let (letter, count) = match part.r#type {
        CGPathElementType::MoveToPoint => ('M', 1),
        CGPathElementType::AddLineToPoint => ('L', 1),
        CGPathElementType::AddQuadCurveToPoint => ('Q', 2),
        CGPathElementType::AddCurveToPoint => ('C', 3),
        _ => ('Z', 0),
    };
    pen.path.push(letter);
    for index in 0..count {
        // SAFETY: as above.
        let at = unsafe { *part.points.as_ptr().add(index) };
        let (x, y) = (pen.place)(at.x as f32, at.y as f32);
        write!(pen.path, "{x:.1} {y:.1} ").ok();
    }
}

fn outline(font: &CTFont, glyph: u16, path: &mut String, place: &dyn Fn(f32, f32) -> (f32, f32)) {
    let mut pen = Pen { path, place };
    // SAFETY: the pen outlives the call, and nothing else is asked for.
    unsafe {
        if let Some(shape) = font.path_for_glyph(glyph, null()) {
            // Its strokes lie over each other, and a rim would show that.
            let shape = CGPath::new_copy_by_normalizing(Some(&shape), false).unwrap_or(shape);
            CGPath::apply(Some(&shape), (&raw mut pen).cast(), Some(write_part));
        }
    }
}

/// The font of macOS in the cut for large type.
fn system(weight: f64) -> Option<CFRetained<CTFont>> {
    let axes = [(*b"wght", weight), (*b"opsz", 96.0)];
    let names = axes.map(|(name, _)| CFNumber::new_i32(i32::from_be_bytes(name)));
    let values = axes.map(|(_, value)| CFNumber::new_f64(value));
    let variation = CFDictionary::from_slices(&names.each_ref().map(|name| &**name), &values.each_ref().map(|value| &**value));
    // SAFETY: a dictionary of numbers by numbers is what this attribute takes.
    unsafe {
        let attributes = CFDictionary::from_slices(&[kCTFontVariationAttribute], &[variation.as_opaque()]);
        let descriptor = CTFontDescriptor::with_attributes(attributes.as_opaque());
        let font = CTFont::new_ui_font_for_language(CTFontUIFontType::System, f64::from(EM), None)?;
        Some(font.copy_with_attributes(f64::from(EM), null(), Some(&descriptor)))
    }
}

/// The clock of the lock screen, in numerals like glass: a light rim, and less of them in the middle.
pub fn glass(time: &str) -> Option<Shape> {
    // As heavy as the lock screen has it.
    let font = system(600.0)?;
    // SAFETY: plain questions about a font.
    let [high, middle] = unsafe { [font.cap_height(), font.x_height()] }.map(|high| high as f32);
    let (mut path, mut along) = (String::new(), EM * EDGE);
    for letter in time.encode_utf16() {
        let (mut letter, mut glyph) = (letter, 0);
        // SAFETY: one letter, one glyph.
        let is_there = unsafe { font.glyphs_for_characters(NonNull::from(&mut letter), NonNull::from(&mut glyph), 1) };
        if !is_there {
            return None;
        }
        // Between numerals it stands in their middle.
        let up = if letter == u16::from(b':') { (high - middle) / 2.0 } else { 0.0 };
        outline(&font, glyph, &mut path, &|x, y| (along + x, high + EM * EDGE - y - up));
        // SAFETY: as above.
        along += unsafe { font.advances_for_glyphs(CTFontOrientation::Default, NonNull::from(&mut glyph), null_mut(), 1) } as f32;
        along -= EM * TIGHT;
    }
    let (wide, high) = (along / EM + TIGHT + EDGE, high / EM + 2.0 * EDGE);
    let body = format!(
        r#"<defs>
        <linearGradient id="f" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-opacity=".88"/><stop offset=".55" stop-opacity=".7"/><stop offset="1" stop-opacity=".8"/></linearGradient>
        <linearGradient id="r" x1="0" y1="0" x2=".25" y2="1"><stop offset="0" stop-opacity="1"/><stop offset=".5" stop-opacity=".75"/><stop offset="1" stop-opacity=".95"/></linearGradient>
        <clipPath id="c"><path d="{path}"/></clipPath></defs>
        <path d="{path}" fill="url(#f)"/><path d="{path}" clip-path="url(#c)" fill="none" stroke="url(#r)" stroke-width="13"/>"#
    );
    Some(Shape::new(format!("glass {time}"), &body, wide, high))
}

/// Round numerals reach a little over the line, and they stand closer than in text.
const EDGE: f32 = 0.02;
const TIGHT: f32 = 0.012;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clock_has_numerals_of_this_mac() {
        let shape = glass("12:48").expect("macOS has its font where it was");
        assert!(shape.wide > 2.0 && shape.wide < 3.2 && shape.high > 0.7 && shape.high < 0.8, "{shape:?}");
        assert!(glass("12:4\u{e123}").is_none());
    }
}
