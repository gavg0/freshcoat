//! A word in poster type that can lie on a card.

use freshcoat_kit::RGB;
use objc2_core_graphics::{CGContext, CGImageAlphaInfo, CGImageByteOrderInfo};

use crate::{
    Plate, RenderError,
    cg::{self, Space},
    fonts, text_drawing,
};

/// Of its size: how high its plate is, and where the letters stand in it.
const HIGH: f64 = 1.04;
const BASELINE: f64 = 0.78;
/// Around it, so its edges stay soft when it is turned.
const AROUND: f64 = 0.03;

/// `size` in pixels, `width` as poster type has it.
pub fn word(text: &str, size: f64, width: f64, color: RGB) -> Result<Plate, RenderError> {
    let line = text_drawing::line(text, &fonts::anybody(size, width, 900.0), None);
    let wide = (text_drawing::width(&line) + 2.0 * AROUND * size).ceil().max(1.0) as usize;
    let high = (HIGH * size).ceil().max(1.0) as usize;
    let mut bgra = vec![0; wide * high * 4];
    let layout = CGImageAlphaInfo::PremultipliedFirst.0 | CGImageByteOrderInfo::Order32Little.0;
    {
        let canvas = cg::context(&mut bgra, wide, high, 4, Space::srgb()?.get(), layout)?;
        let context = canvas.get();
        CGContext::set_rgb_fill_color(Some(context), color.r.into(), color.g.into(), color.b.into(), 1.0);
        CGContext::set_text_position(Some(context), AROUND * size, high as f64 - BASELINE * size);
        // SAFETY: both live until it returns.
        unsafe { line.draw(context) };
    }
    Plate::new(wide, high, bgra).ok_or_else(|| RenderError::failed("A word has no size."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_is_ink_with_nothing_around_it() {
        let plate = word("Keep", 100.0, 118.0, RGB::new(1.0, 0.5, 0.0)).expect("a word");
        assert!(plate.aspect() > 2.0 && plate.aspect() < 5.0, "{}", plate.aspect());
        let pixels = plate.bgra();
        assert_eq!(pixels[..4], [0; 4]);
        let inked: Vec<_> = pixels.chunks(4).filter(|pixel| pixel[3] == 255).collect();
        assert!(inked.len() * 5 > pixels.len() / 4);
        assert!(inked.iter().all(|pixel| pixel[2] == 255 && pixel[0] == 0));
    }
}
