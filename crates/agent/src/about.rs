//! How everything looks, for somebody who has only its name. One line each, and the compiler asks for a new one.

use freshcoat_kit::{EffectKind, ShapeKind};

pub fn shape(kind: ShapeKind) -> String {
    let line = match kind {
        ShapeKind::Pools => "soft washes of colour without an edge, like ink in water; mostly light",
        ShapeKind::Cloth => "crumpled satin, glossy, with lit folds and dark creases",
        ShapeKind::Sheets => "wavy sheets that lie over each other like dunes, dark to light; at 90° they stand like curtains",
        ShapeKind::Drops => "a few big glossy drops on an even ground",
        ShapeKind::Pour => "two or three large poured forms with a glowing edge, one half dark and the other light",
        ShapeKind::Halo => "one large glowing ring",
        ShapeKind::Petals => "a fan of petals around one point",
        ShapeKind::Echo => "rings from two points that cross, like waves in a pond",
        ShapeKind::Flame => "tall soft plumes that rise from below into the dark",
        ShapeKind::Arch => "one soft dome in bands of colour, like a low sun in haze, on an even light ground",
        ShapeKind::Foil => "black liquid chrome with a few thin bright reflections; the darkest one",
        ShapeKind::Bubbles => "clear soap bubbles on a light ground",
        ShapeKind::Blocks => "flat blocks and fans in rows, like a Swiss poster",
        ShapeKind::Terrain => "a mountain range in the dark, drawn in points or lines",
        ShapeKind::Lines => "fine parallel lines over hidden hills",
        ShapeKind::Phases => "rows of discs that sink into the dark, like phases of the moon",
        ShapeKind::Shell => "one large spiral that turns inwards",
        ShapeKind::Trails => "dark discs that drag a soft shadow behind them, on a light ground",
        ShapeKind::Pleats => {
            "a sheet of long glossy ribs that swings through the dark, wide where it lies open and narrow where it turns away"
        }
        ShapeKind::Own(own) => {
            return own.file().and_then(|file| file.about.clone()).unwrap_or_else(|| "from a file, nothing more is said".into());
        }
    };
    line.to_owned()
}

pub fn effect(kind: EffectKind) -> String {
    let line = match kind {
        EffectKind::Reeded => "fluted glass in front of it: upright ribs that bend the picture",
        EffectKind::GlassBlocks => "a wall of glass blocks in front of it",
        EffectKind::Frost => "frosted glass, softer and quieter",
        EffectKind::Dots => "printed in dots",
        EffectKind::Dither => "few shades out of fine pixels",
        EffectKind::Lines => "printed in lines that follow the light",
        EffectKind::Engraving => "engraved like a banknote, dark ink on light paper",
        EffectKind::Stipple => "drawn in fine points of ink, the dark places get speckled",
        EffectKind::Riso => "a worn print in two or three inks, a little out of place",
        EffectKind::Spray => "sprayed: edges turn into grains",
        EffectKind::FallOut => "crumbles into falling grains",
        EffectKind::Streaks => "drawn out sideways in bands",
        EffectKind::Paper => "printed on old paper, with specks and wear",
        EffectKind::Recolour => "its light and dark in the five colours, for photos",
        EffectKind::Ascii => "written in characters",
        EffectKind::Swirl => "turned around one point",
        EffectKind::Stretch => "one line of it drawn out to the edge",
        EffectKind::Mirror => "a kaleidoscope",
        EffectKind::Shards => "broken into large pieces",
        EffectKind::Slices => "cut into slices that are shifted",
        EffectKind::Split => "its colours drift apart, like a cheap lens",
        EffectKind::Bloom => "bright places glow",
        EffectKind::Text => "words",
        EffectKind::Own(own) => {
            return own.file().and_then(|file| file.about.clone()).unwrap_or_else(|| "from a file, nothing more is said".into());
        }
    };
    line.to_owned()
}
