//! Lays out and draws the words of a text layer. Everything is measured in shares of the display, so a poster re-centres
//! on every format.

use freshcoat_kit::{Align, InkItem, Mark, RGB, Rect, Size, TextBlock};
use objc2::rc::autoreleasepool;
use objc2_core_foundation::{CFAttributedString, CFBoolean, CFNumber, CFRetained, CFString, CGPoint, CGRect};
use objc2_core_graphics::{CGBlendMode, CGColor, CGContext, CGRectUnion, CGTextDrawingMode};
use objc2_core_text::{
    CTFont, CTLine, CTLineBoundsOptions, kCTFontAttributeName, kCTForegroundColorFromContextAttributeName, kCTKernAttributeName,
};
use unicode_segmentation::UnicodeSegmentation;

use crate::{cg, fonts};

struct Run {
    line: CFRetained<CTLine>,
    /// Baseline origin, y up.
    origin: CGPoint,
    bounds: CGRect,
}

/// Words in one font, in the colour of the context they are drawn into.
pub fn line(text: &str, font: &CTFont, kern: Option<f64>) -> CFRetained<CTLine> {
    let kern = kern.map(CFNumber::new_f64);
    // SAFETY: the attributes are what CoreText documents for these keys.
    unsafe {
        let mut attributes: Vec<(&CFString, &objc2_core_foundation::CFType)> =
            vec![(kCTFontAttributeName, font), (kCTForegroundColorFromContextAttributeName, CFBoolean::new(true))];
        if let Some(kern) = &kern {
            attributes.push((kCTKernAttributeName, kern));
        }
        let text = CFAttributedString::new(None, Some(&CFString::from_str(text)), Some(cg::dictionary(&attributes).as_opaque()));
        CTLine::with_attributed_string(&text.expect("a string and a dictionary make an attributed string"))
    }
}

pub fn width(line: &CTLine) -> f64 {
    // SAFETY: null means it isn't asked for.
    unsafe { line.typographic_bounds(std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()) }
}

fn runs(item: &InkItem, size: Size) -> Vec<Run> {
    let Mark::Text { text, face, medium } = &item.mark else { return Vec::new() };
    let points = (f64::from(item.size) * size.height).max(0.5);
    let font = fonts::font(*face, points, item.width, *medium, item.cuts);
    let kern = f64::from(item.spacing) * points;
    let set = |text: &str| {
        let line = line(text, &font, Some(kern));
        let width = (width(&line) - kern).max(0.0);
        (line, width)
    };
    let x = f64::from(item.x) * size.width;
    let y = size.height - f64::from(item.y) * size.height;
    if item.align == Align::Upright {
        let step = points * (1.06 + f64::from(item.spacing));
        let columns = item_lines(text).enumerate();
        return columns
            .flat_map(|(column, text)| text.graphemes(true).enumerate().map(move |(row, character)| (column, row, character)))
            .map(|(column, row, character)| {
                let (line, width) = set(character);
                let origin = CGPoint::new(x - column as f64 * points * 1.5 - width / 2.0, y - (row + 1) as f64 * step + points * 0.18);
                Run { line, origin, bounds: cg::rect(origin.x, origin.y - points * 0.12, width, points) }
            })
            .collect();
    }
    // SAFETY: a plain getter.
    let cap = unsafe { font.cap_height() };
    item_lines(text)
        .enumerate()
        .map(|(index, text)| {
            let (line, width) = set(text);
            let shift = match item.align {
                Align::Right => -width,
                Align::Center => -width / 2.0,
                Align::Left | Align::Upright => 0.0,
            };
            let origin = CGPoint::new(x + shift, y - index as f64 * points * f64::from(item.lead));
            let mut bounds = cg::rect(origin.x, origin.y, width, cap);
            // Signs are taller than capitals and reach below the line.
            if text.chars().any(|c| c as u32 >= 0x2E80) {
                // SAFETY: a plain getter.
                let mut glyphs = unsafe { line.bounds_with_options(CTLineBoundsOptions::UseGlyphPathBounds) };
                if glyphs.origin.x.is_finite() && glyphs.origin.y.is_finite() {
                    glyphs.origin.x += origin.x;
                    glyphs.origin.y += origin.y;
                    bounds = CGRectUnion(bounds, glyphs);
                }
            }
            Run { line, origin, bounds }
        })
        .collect()
}

fn item_lines(text: &str) -> impl Iterator<Item = &str> {
    text.split('\n')
}

/// Where the item's words sit, in shares of the display, y down.
pub fn measure(item: &InkItem, size: Size) -> Rect {
    autoreleasepool(|_| {
        let Some(all) = runs(item, size).into_iter().map(|run| run.bounds).reduce(|a, b| CGRectUnion(a, b)) else { return Rect::ZERO };
        let top = all.origin.y + all.size.height;
        Rect::new(all.origin.x / size.width, (size.height - top) / size.height, all.size.width / size.width, all.size.height / size.height)
    })
}

/// Lets `freshcoat-kit` measure words with the fonts they are drawn in. Call it before anything makes a poster.
pub fn set_up() {
    freshcoat_kit::set_measure(measure);
}

/// The box around the main words.
pub(crate) fn block_frame(block: &TextBlock, size: Size) -> Rect {
    let items = block.items(RGB::LIGHT, RGB::LIGHT);
    items.iter().find(|item| matches!(item.mark, Mark::Text { .. })).map_or(Rect::ZERO, |words| measure(words, size))
}

pub fn draw(items: &[InkItem], context: &CGContext, size: Size) {
    let context = Some(context);
    for item in items {
        CGContext::save_g_state(context);
        let color = CGColor::new_srgb(item.color.r.into(), item.color.g.into(), item.color.b.into(), 1.0);
        CGContext::set_fill_color_with_color(context, Some(&color));
        if item.cuts {
            CGContext::set_blend_mode(context, CGBlendMode::DestinationOut);
        }
        let x = f64::from(item.x) * size.width;
        let y = size.height - f64::from(item.y) * size.height;
        match &item.mark {
            Mark::Bar(w, h) => {
                let height = (f64::from(*h) * size.height).max(1.0);
                CGContext::fill_rect(context, cg::rect(x, y - height, f64::from(*w) * size.width, height));
            }
            Mark::Disc => {
                let r = f64::from(item.size) * size.height;
                CGContext::fill_ellipse_in_rect(context, cg::rect(x - r, y - r, 2.0 * r, 2.0 * r));
            }
            Mark::Text { .. } => {
                CGContext::set_text_drawing_mode(context, CGTextDrawingMode::Fill);
                for run in runs(item, size) {
                    CGContext::set_text_position(context, run.origin.x, run.origin.y);
                    if let Some(context) = context {
                        // SAFETY: both live.
                        unsafe { run.line.draw(context) };
                    }
                }
            }
        }
        CGContext::restore_g_state(context);
    }
}
