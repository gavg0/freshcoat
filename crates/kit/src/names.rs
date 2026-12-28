use crate::{
    effects::EffectKind,
    palette::{Palette, RGB},
    recipe::Recipe,
    shuffler::Shuffler,
};

impl Shuffler {
    /// "Ember Pour", "Slow Halo" for a poster. Colours name themselves after the nearest palette.
    pub fn name(recipe: &Recipe, photo: Option<&str>) -> String {
        let photo = photo.filter(|name| !name.is_empty());
        let shown = || recipe.layers.iter().rev().filter(|layer| layer.is_on);
        // A window or an upright line carries its readable name in the caption.
        let text = shown().find(|layer| layer.kind == EffectKind::Text).and_then(|layer| layer.text.as_ref());
        let words = text.and_then(|text| [&text.caption, &text.words].into_iter().find(|words| words.is_ascii() && words.len() > 1));
        if let Some(words) = words.filter(|words| words.len() <= 24) {
            let line = capitalized(&words.replace('\n', " "));
            // "Slow" becomes "Slow Halo", "Low Tide" says enough.
            return match recipe.shape().map(|shape| shape.title()).or(photo) {
                Some(subject) if !line.contains(' ') => format!("{line} {subject}"),
                _ => line,
            };
        }
        if recipe.photo().is_some() {
            let subject = photo.unwrap_or("Photo");
            return match shown().find(|layer| layer.kind != EffectKind::Text) {
                Some(layer) => format!("{subject}, {}", layer.kind.title().to_lowercase()),
                None => subject.to_owned(),
            };
        }
        let mut nearest = Palette::EMBER;
        for palette in Palette::ALL {
            if distance(&palette.colors, &recipe.colors) < distance(&nearest.colors, &recipe.colors) {
                nearest = palette;
            }
        }
        let shape = recipe.shape().map_or("Picture", |shape| shape.title());
        if nearest.title == shape { format!("Black {shape}") } else { format!("{} {shape}", nearest.title) }
    }
}

fn distance(a: &[RGB; 5], b: &[RGB; 5]) -> f32 {
    a.iter().zip(b).fold(0.0, |sum, (a, b)| {
        let (a, b) = (a.lab(), b.lab());
        let square = |i: usize| (a[i] - b[i]) * (a[i] - b[i]);
        sum + (square(0) + square(1) + square(2))
    })
}

/// Foundation's `capitalized` for ASCII: every letter after something that isn't one is large, except after an apostrophe in a word.
fn capitalized(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let (mut before, mut last) = (' ', ' ');
    for c in text.chars() {
        let inside = last.is_ascii_alphabetic() || (last == '\'' && before.is_ascii_alphabetic());
        out.push(if inside { c.to_ascii_lowercase() } else { c.to_ascii_uppercase() });
        (before, last) = (last, c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{photo_base::PhotoBase, recipe::Layer, shapes::ShapeKind, text_block::PosterLayout};

    #[test]
    fn names_say_what_the_picture_is() {
        let of = |shape, palette: Palette| Recipe::shaped(shape, [], palette.colors);
        assert_eq!(Shuffler::name(&of(ShapeKind::Pour, Palette::EMBER), None), "Ember Pour");
        assert_eq!(Shuffler::name(&of(ShapeKind::Foil, Palette::FOIL), None), "Black Foil");
        let poster = of(ShapeKind::Halo, Palette::RING).with_layers([Layer::text(PosterLayout::Cropped.block(Some("slow"), None))]);
        assert_eq!(Shuffler::name(&poster, None), "Slow Halo");
        assert_eq!(Shuffler::name(&Recipe::plain(PhotoBase::mac("Tree")), Some("Tree")), "Tree");
        assert_eq!(Shuffler::name(&Recipe::plain(PhotoBase::mac("Tree")), None), "Photo");
        let reeded = Recipe::plain(PhotoBase::mac("Tree")).with_layers([Layer::new(EffectKind::Reeded)]);
        assert_eq!(Shuffler::name(&reeded, Some("Tree")), "Tree, reeded glass");
    }

    /// Right-hand sides printed by Swift.
    #[test]
    fn words_are_capitalized_as_in_swift() {
        for (text, expected) in [
            ("low tide", "Low Tide"),
            ("DEEP FIELD", "Deep Field"),
            ("don't stop", "Don't Stop"),
            ("low-tide", "Low-Tide"),
            ("a.b c_d", "A.B C_D"),
            ("x1y 2nd", "X1Y 2Nd"),
            ("o'neil", "O'neil"),
            ("foo(bar)", "Foo(Bar)"),
            ("\"quote\"", "\"Quote\""),
            ("e.g. this", "E.G. This"),
        ] {
            assert_eq!(capitalized(text), expected);
        }
    }
}
