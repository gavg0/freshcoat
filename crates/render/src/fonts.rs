//! The typefaces of a poster. Two come with the app and never touch the Mac's own list, the others are macOS's.

use std::collections::HashMap;
use std::ptr::null;
use std::sync::{LazyLock, Mutex, PoisonError};

use freshcoat_kit::TypeFace;
use objc2_core_foundation::{CFData, CFDictionary, CFNumber, CFRetained, CFString, CFType};
use objc2_core_text::{
    CTFont, CTFontDescriptor, CTFontManagerCreateFontDescriptorsFromData, kCTFontNameAttribute, kCTFontVariationAttribute,
};

use crate::cg;

static ANYBODY: &[u8] = include_bytes!("../../ui/assets/fonts/Anybody-Variable.ttf");
static PLEX: &[u8] = include_bytes!("../../ui/assets/fonts/IBMPlexSans-Variable.ttf");

/// 'wdth' and 'wght'
const WIDTH_AXIS: i64 = 2_003_072_104;
const WEIGHT_AXIS: i64 = 2_003_265_652;
const MOST: usize = 500;

/// CoreText's objects never change once made, and any thread may read them.
pub struct Shared<T: objc2_core_foundation::Type>(CFRetained<T>);

impl<T: objc2_core_foundation::Type> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

// SAFETY: see above; only fonts and descriptors are kept in one.
unsafe impl<T: objc2_core_foundation::Type> Send for Shared<T> {}
unsafe impl<T: objc2_core_foundation::Type> Sync for Shared<T> {}

impl<T: objc2_core_foundation::Type> std::ops::Deref for Shared<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}

/// The font of a face, as posters use it. `width` is Anybody's only, `medium` Helvetica's, `heavy` Mincho's.
pub fn font(face: TypeFace, size: f64, width: f32, medium: bool, heavy: bool) -> Shared<CTFont> {
    match face {
        TypeFace::Anybody => anybody(size, f64::from(width), 900.0),
        TypeFace::Didot => named("Didot-Bold", size),
        TypeFace::Helvetica => named(if medium { "HelveticaNeue-Medium" } else { "HelveticaNeue-Bold" }, size),
        TypeFace::Mincho => named(if heavy { "HiraginoSans-W8" } else { "HiraMinProN-W6" }, size),
        TypeFace::Plex => plex(size),
    }
}

pub fn named(name: &str, size: f64) -> Shared<CTFont> {
    // SAFETY: a null matrix is the identity.
    Shared(unsafe { CTFont::with_name(&CFString::from_str(name), size, null()) })
}

/// Anybody with its width and weight axes set, kept by rounded values.
pub fn anybody(size: f64, width: f64, weight: f64) -> Shared<CTFont> {
    type Key = (i64, i64, i64);
    static BASE: LazyLock<Option<Shared<CTFontDescriptor>>> = LazyLock::new(|| bundled(ANYBODY, "Anybody-Thin_Black"));
    static CACHE: LazyLock<Mutex<HashMap<Key, Shared<CTFont>>>> = LazyLock::new(Mutex::default);

    let width = if width.is_finite() { width.clamp(50.0, 150.0) } else { 100.0 };
    let key: Key = ((size * 100.0).round() as i64, (width * 10.0).round() as i64, weight.round() as i64);
    let size = key.0 as f64 / 100.0;
    let mut cache = CACHE.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(font) = cache.get(&key) {
        return font.clone();
    }
    let Some(base) = &*BASE else { return named("HelveticaNeue-Bold", size) };
    let axes = [CFNumber::new_i64(WIDTH_AXIS), CFNumber::new_i64(WEIGHT_AXIS)];
    let values = [CFNumber::new_f64(key.1 as f64 / 10.0), CFNumber::new_f64(key.2 as f64)];
    let variation = CFDictionary::<CFNumber, CFNumber>::from_slices(&[&axes[0], &axes[1]], &[&values[0], &values[1]]);
    let variation: &CFType = variation.as_opaque();
    // SAFETY: the variation is a dictionary of numbers by number, as CoreText asks for.
    let font = Shared(unsafe {
        let attributes = cg::dictionary(&[(kCTFontVariationAttribute, variation)]);
        CTFont::with_font_descriptor(&base.copy_with_attributes(attributes.as_opaque()), size, null())
    });
    if cache.len() >= MOST {
        cache.clear();
    }
    cache.insert(key, font.clone());
    font
}

fn plex(size: f64) -> Shared<CTFont> {
    static BASE: LazyLock<Option<Shared<CTFontDescriptor>>> = LazyLock::new(|| bundled(PLEX, "IBMPlexSans-Bold"));
    match &*BASE {
        // SAFETY: a null matrix is the identity.
        Some(base) => Shared(unsafe { CTFont::with_font_descriptor(base, size, null()) }),
        None => named("HelveticaNeue-Bold", size),
    }
}

/// The cut of a font file with this PostScript name.
fn bundled(bytes: &'static [u8], name: &str) -> Option<Shared<CTFontDescriptor>> {
    // SAFETY: the array holds descriptors.
    unsafe {
        let cuts = CTFontManagerCreateFontDescriptorsFromData(&CFData::from_static_bytes(bytes));
        let cuts = cuts.cast_unchecked::<CTFontDescriptor>();
        cuts.iter().find(|cut| {
            cut.attribute(kCTFontNameAttribute).and_then(|n| n.downcast::<CFString>().ok()).is_some_and(|n| n.to_string() == name)
        })
    }
    .map(Shared)
}
