//! Characters for the ASCII effect: what you type, and in which order they go from dark to light.

use std::{collections::HashMap, ffi::c_void, ptr::null, sync::LazyLock, sync::Mutex, sync::PoisonError};

use objc2_core_foundation::{CFAttributedString, CFBoolean, CFDictionary, CFString, CFType};
use objc2_core_graphics::{CGBitmapContextCreate, CGColorSpace, CGContext, CGImageAlphaInfo};
use objc2_core_text::{CTFont, CTLine, kCTFontAttributeName, kCTForegroundColorFromContextAttributeName};
use unicode_segmentation::UnicodeSegmentation;

/// The renderer needs two to tell dark from light, and takes 64.
pub fn is_enough(typed: &str) -> bool {
    clean(typed).graphemes(true).count() >= 2
}

pub fn clean(typed: &str) -> String {
    typed.graphemes(true).filter(|letter| *letter != " " && !letter.contains(['\n', '\r'])).take(63).collect()
}

/// What the layer keeps: a space for the darkest, then the characters as typed or from thin to heavy.
pub fn ramp(typed: &str, by_weight: bool) -> String {
    let own = clean(typed);
    format!(" {}", if by_weight { ordered(&own) } else { own })
}

/// From the least ink to the most. Equal ones keep their order.
pub fn ordered(text: &str) -> String {
    let mut letters: Vec<&str> = text.graphemes(true).collect();
    letters.sort_by_cached_key(|letter| weight(letter));
    letters.concat()
}

pub fn is_wide(letter: &str) -> bool {
    letter.chars().next().is_some_and(|first| first as u32 > 0x2fff)
}

/// How much of its cell a character fills, measured in the font the renderer uses.
fn weight(letter: &str) -> u64 {
    static KNOWN: LazyLock<Mutex<HashMap<String, u64>>> = LazyLock::new(Mutex::default);
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    *known.entry(letter.to_owned()).or_insert_with(|| ink(letter))
}

fn ink(letter: &str) -> u64 {
    const WIDTH: usize = 32;
    const HEIGHT: usize = 56;
    let (name, size) = if is_wide(letter) { ("HiraginoSans-W6", 31.0) } else { ("Menlo-Bold", 49.0) };
    let mut pixels = [0_u8; WIDTH * HEIGHT];
    let grey = CGColorSpace::new_device_gray();
    // SAFETY: `pixels` is as large as the context is told and outlives it, a null matrix is the identity, and the keys get
    // the types CoreText documents.
    unsafe {
        let data = pixels.as_mut_ptr().cast::<c_void>();
        let context = CGBitmapContextCreate(data, WIDTH, HEIGHT, 8, WIDTH, grey.as_deref(), CGImageAlphaInfo::None.0);
        let Some(context) = context else { return 0 };
        let font = CTFont::with_name(&CFString::from_str(name), size, null());
        let keys: [&CFString; 2] = [kCTFontAttributeName, kCTForegroundColorFromContextAttributeName];
        let values: [&CFType; 2] = [&font, CFBoolean::new(true)];
        let attributes = CFDictionary::from_slices(&keys, &values);
        let text = CFAttributedString::new(None, Some(&CFString::from_str(letter)), Some(attributes.as_opaque()));
        let Some(text) = text else { return 0 };
        CGContext::set_gray_fill_color(Some(&context), 1.0, 1.0);
        CGContext::set_text_position(Some(&context), 1.0, 13.0);
        CTLine::with_attributed_string(&text).draw(&context);
    }
    pixels.iter().map(|pixel| u64::from(*pixel)).sum()
}
