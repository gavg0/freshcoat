//! Several pictures on one sheet with their names under them, for somebody who can't look at the window.

use freshcoat_kit::{PixelSize, RGB};
use objc2::rc::autoreleasepool;
use objc2_core_graphics::CGContext;

use crate::{
    Bitmap, RenderError,
    cg::{self, OPAQUE_BGRA, Space},
    fonts, text_drawing,
};

/// One picture of it. None: it can't be shown, and the words say why.
pub struct Cell {
    pub picture: Option<Bitmap>,
    pub words: String,
}

const GAP: usize = 16;
const LINE: usize = 34;
const LETTERS: f64 = 21.0;
const GROUND: RGB = RGB::code(0x121110);
const EMPTY: RGB = RGB::code(0x242120);

/// `cell` is how large each picture is. They stand in rows from the left, the first one at the top.
pub fn sheet(cells: &[Cell], across: usize, cell: PixelSize) -> Result<Bitmap, RenderError> {
    let (wide, high) = (cell.width as usize, cell.height as usize);
    let across = across.clamp(1, cells.len().max(1));
    let rows = cells.len().div_ceil(across).max(1);
    let (width, height) = (across * (wide + GAP) + GAP, rows * (high + LINE + GAP) + GAP);
    if width.max(height) > 8192 {
        return Err(RenderError::TooLarge);
    }
    autoreleasepool(|_| {
        Bitmap::filled(width, height, Space::srgb()?, |pixels, space| {
            {
                let canvas = cg::context(pixels, width, height, 4, space.get(), OPAQUE_BGRA)?;
                let context = canvas.get();
                fill(context, GROUND, cg::rect(0.0, 0.0, width as f64, height as f64));
                for (at, Cell { picture, words }) in cells.iter().enumerate() {
                    let left = GAP + at % across * (wide + GAP);
                    let top = GAP + at / across * (high + LINE + GAP);
                    let place = cg::rect(left as f64, (height - top - high) as f64, wide as f64, high as f64);
                    match picture {
                        Some(picture) => canvas.draw(&*picture.image()?, place),
                        None => fill(context, EMPTY, place),
                    }
                    let line = fitted(words, wide as f64);
                    CGContext::set_rgb_fill_color(Some(context), 0.95, 0.93, 0.88, 1.0);
                    CGContext::set_text_position(Some(context), left as f64, (height - top - high) as f64 - LETTERS * 1.15);
                    // SAFETY: both live until it returns.
                    unsafe { line.draw(context) };
                }
            }
            pixels.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel[3] = 255);
            Ok(())
        })
    })
}

fn fill(context: &CGContext, color: RGB, place: objc2_core_foundation::CGRect) {
    CGContext::set_rgb_fill_color(Some(context), color.r.into(), color.g.into(), color.b.into(), 1.0);
    CGContext::fill_rect(Some(context), place);
}

/// Shorter until it fits, with an ellipsis.
fn fitted(words: &str, room: f64) -> objc2_core_foundation::CFRetained<objc2_core_text::CTLine> {
    let font = fonts::named("HelveticaNeue-Medium", LETTERS);
    let mut letters: Vec<char> = words.chars().filter(|c| !c.is_control()).take(200).collect();
    let mut line = text_drawing::line(&letters.iter().collect::<String>(), &font, None);
    while text_drawing::width(&line) > room && !letters.is_empty() {
        letters.pop();
        line = text_drawing::line(&format!("{}…", letters.iter().collect::<String>().trim_end()), &font, None);
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn pictures_stand_in_rows_from_the_top_left() {
        let plain = |ink: [u8; 4]| Bitmap::new(40, 20, Arc::from(ink.repeat(800)), Space::srgb().unwrap());
        let cell = |ink| Cell { picture: Some(plain(ink)), words: "A name that is much too long for it".into() };
        let empty = Cell { picture: None, words: "None".into() };
        let sheet = sheet(&[cell([0, 0, 255, 255]), cell([0, 255, 0, 255]), empty], 2, PixelSize::new(40, 20)).unwrap();
        assert_eq!((sheet.width, sheet.height), (2 * 56 + 16, 2 * 70 + 16));
        let drawn = sheet.drawn().unwrap();
        assert_eq!(drawn.pixel(36, 26), [0, 0, 255, 255]);
        assert_eq!(drawn.pixel(92, 26), [0, 255, 0, 255]);
        assert_eq!(drawn.pixel(36, 96), [0x20, 0x21, 0x24, 255]);
        assert_eq!(drawn.pixel(92, 96), [0x10, 0x11, 0x12, 255]);
        // The words stay under their own picture.
        let is_ink = |x: usize| (36..70).any(|y| drawn.pixel(x, y)[1] > 90);
        assert!((16..56).any(is_ink) && !(56..72).any(is_ink));
    }
}
