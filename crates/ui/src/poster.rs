//! Poster type: Anybody at weight 900 and any width between 50 and 150.
//!
//! gpui can't set the width axis of a font, so the shapes come from ready-made cuts, one for every second width. Their
//! places don't: the typeface has masters at 50, 100 and 150 only and is straight between them, so a line shaped at those
//! three tells where every letter stands at any width, to the thousandth of an em that CoreText gives.

use std::{borrow::Cow, cell::RefCell, collections::HashMap, panic::Location, rc::Rc, sync::Arc};

use gpui::{
    App, Bounds, Element, ElementId, FontId, GlobalElementId, GlyphId, Hsla, InspectorElementId, LayoutId, Pixels, SharedString, Style,
    TextRun, TextSystem, Window, WindowTextSystem, point, px, size,
};

macro_rules! cuts {
    ($($width:literal)*) => {
        const CUTS: &[(u16, &str, &[u8])] =
            &[$(($width, concat!("Freshcoat Poster ", $width), include_bytes!(concat!("../assets/fonts/poster/", $width, ".ttf")))),*];
    };
}
cuts! {
    50 52 54 56 58 60 62 64 66 68 70 72 74 76 78 80 82 84 86 88 90 92 94 96 98 100 102 104 106 108 110 112 114 116 118 120 122 124
    126 128 130 132 134 136 138 140 142 144 146 148 150
}

/// The width a poster word has while there is room.
pub const WIDTH: f32 = 118.0;
/// On Home and in the Library, where the names stand on pictures.
pub const WIDE: f32 = 135.0;
/// How narrow `fit` makes it before it gets smaller, and how small that may be.
pub const NARROWEST: f32 = 56.0;
pub const SMALLEST: f32 = 0.3;
/// Of the size: the height of the box around a line, where the baseline lies in it, and how high a capital is.
pub const HEIGHT: f32 = 0.775;
pub const BASELINE: f32 = 0.665;
pub const CAPITAL: f32 = 0.675;

const MASTERS: [f32; 3] = [50.0, 100.0, 150.0];
/// What the masters are shaped at. Large, because CoreText rounds to 1/64 of a point.
const SHAPED: f32 = 1000.0;

/// `text` in poster type. One line, as wide as it is, in a box of `HEIGHT` times its size.
pub fn poster(text: impl Into<SharedString>, size: f32, width: f32) -> Poster {
    Poster { text: text.into(), size, width, color: None, fit: None }
}

/// How wide `text` runs at that size and width.
pub fn poster_width(text: &str, size: f32, width: f32) -> f32 {
    line(text).width(width) * size
}

/// The width and size at which `text` takes no more than `room`: narrower first, then smaller.
pub fn poster_fit(text: &str, size: f32, width: f32, room: f32) -> (f32, f32) {
    line(text).fit(size, width, room)
}

/// The family of the cut nearest to `width`, for text that is no `Poster`: a field somebody types into.
pub fn poster_family(width: f32) -> SharedString {
    CUTS[nearest(width)].1.into()
}

pub struct Poster {
    text: SharedString,
    size: f32,
    width: f32,
    color: Option<Hsla>,
    fit: Option<f32>,
}

impl Poster {
    /// The colour of the text around it if this isn't said.
    pub fn color(mut self, color: impl Into<Hsla>) -> Self {
        self.color = Some(color.into());
        self
    }

    /// Takes no more than `room`: gets narrower first, then smaller.
    pub fn fit(mut self, room: f32) -> Self {
        self.fit = Some(room);
        self
    }
}

/// A line of poster type at size 1.
#[doc(hidden)]
pub struct Line {
    glyphs: Vec<Glyph>,
    widths: [f32; 3],
}

struct Glyph {
    id: GlyphId,
    /// A font of the system, for a letter the typeface doesn't have.
    other: Option<FontId>,
    emoji: bool,
    at: [f32; 3],
}

/// `at` the three masters, read at `width`.
fn between(at: &[f32; 3], width: f32) -> f32 {
    let t = ((width.clamp(MASTERS[0], MASTERS[2]) - MASTERS[0]) / 50.0).clamp(0.0, 2.0);
    let i = usize::from(t > 1.0);
    at[i] + (at[i + 1] - at[i]) * (t - i as f32)
}

impl Line {
    fn width(&self, width: f32) -> f32 {
        between(&self.widths, width)
    }

    fn fit(&self, size: f32, width: f32, room: f32) -> (f32, f32) {
        let room = room.max(0.0) / size.max(0.01);
        if self.width(width) <= room {
            return (size, width);
        }
        let narrow = NARROWEST.min(width);
        if self.width(narrow) > room {
            return (size * (room / self.width(narrow).max(1e-3)).max(SMALLEST), narrow);
        }
        // Straight on both sides of the middle master.
        let bend = MASTERS[1].clamp(narrow, width);
        let (from, to) = if self.width(bend) > room { (narrow, bend) } else { (bend, width) };
        let (a, b) = (self.width(from), self.width(to));
        (size, if b > a { from + (to - from) * (room - a) / (b - a) } else { from })
    }
}

fn nearest(width: f32) -> usize {
    (((width - MASTERS[0]) / 2.0).round().max(0.0) as usize).min(CUTS.len() - 1)
}

/// Shapes poster type, and remembers what it shaped.
struct Shaper {
    text: Rc<WindowTextSystem>,
    masters: [FontId; 3],
    cuts: Vec<FontId>,
    lines: HashMap<String, Rc<Line>>,
}

thread_local! {
    static SHAPER: RefCell<Option<Shaper>> = const { RefCell::new(None) };
}

/// Beyond this many lines the shaper starts over.
const REMEMBERED: usize = 2000;

pub(crate) fn fonts() -> Vec<Cow<'static, [u8]>> {
    CUTS.iter().map(|(_, _, data)| Cow::Borrowed(*data)).collect()
}

/// Shapes with the fonts of this text system from now on. It has to have `fonts` already.
pub(crate) fn install(text: Arc<TextSystem>) {
    SHAPER.set(Some(Shaper::new(text)));
}

impl Shaper {
    fn new(text: Arc<TextSystem>) -> Self {
        let cuts: Vec<FontId> = CUTS.iter().map(|(_, family, _)| text.resolve_font(&gpui::font(*family))).collect();
        let masters = MASTERS.map(|width| cuts[nearest(width)]);
        Self { text: Rc::new(WindowTextSystem::new(text)), masters, cuts, lines: HashMap::new() }
    }

    /// Without an app, as in a test.
    fn alone() -> Self {
        let text = Arc::new(TextSystem::new(gpui_platform::current_text_system()));
        if let Err(error) = text.add_fonts(fonts()) {
            eprintln!("poster type is missing: {error:#}");
        }
        Self::new(text)
    }

    fn line(&mut self, text: &str) -> Rc<Line> {
        if let Some(line) = self.lines.get(text) {
            return line.clone();
        }
        if self.lines.len() >= REMEMBERED {
            self.lines.clear();
        }
        let line = Rc::new(self.shape(&text.replace(['\n', '\r'], " ")));
        self.lines.insert(text.to_owned(), line.clone());
        line
    }

    fn shape(&self, text: &str) -> Line {
        let shaped = [0, 1, 2].map(|i| {
            let family = CUTS[nearest(MASTERS[i])].1;
            let run = TextRun {
                len: text.len(),
                font: gpui::font(family),
                color: gpui::black(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            self.text.layout_line(text, px(SHAPED), &[run], None)
        });
        let widths = [0, 1, 2].map(|i| f32::from(shaped[i].width) / SHAPED);
        let flat = |i: usize| shaped[i].runs.iter().flat_map(|run| run.glyphs.iter().map(move |glyph| (run.font_id, glyph)));
        let glyphs = flat(1)
            .zip(flat(0).zip(flat(2)))
            .map(|((font, glyph), ((_, narrow), (_, wide)))| Glyph {
                id: glyph.id,
                other: (font != self.masters[1]).then_some(font),
                emoji: glyph.is_emoji,
                at: [narrow, glyph, wide].map(|glyph| f32::from(glyph.position.x) / SHAPED),
            })
            .collect();
        Line { glyphs, widths }
    }
}

fn line(text: &str) -> Rc<Line> {
    SHAPER.with_borrow_mut(|shaper| shaper.get_or_insert_with(Shaper::alone).line(text))
}

fn cut(width: f32) -> FontId {
    SHAPER.with_borrow_mut(|shaper| shaper.get_or_insert_with(Shaper::alone).cuts[nearest(width)])
}

impl Element for Poster {
    /// Its line, and the size and width it is set in.
    type RequestLayoutState = (Rc<Line>, f32, f32);
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }
    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }
    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let line = line(&self.text);
        let (font_size, width) = self.fit.map_or((self.size, self.width), |room| line.fit(self.size, self.width, room));
        // Its box stays as high as it would be at full size, so what lies under it doesn't move while it gets smaller.
        let own = size(px(line.width(width) * font_size).into(), px(self.size * HEIGHT).into());
        (window.request_layout(Style { size: own, flex_shrink: 0.0, ..Default::default() }, [], cx), (line, font_size, width))
    }
    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        _: &mut Window,
        _: &mut App,
    ) {
    }
    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (line, font_size, width): &mut Self::RequestLayoutState,
        _: &mut (),
        window: &mut Window,
        _: &mut App,
    ) {
        let color = self.color.unwrap_or(window.text_style().color);
        let (font, font_size) = (cut(*width), *font_size);
        let baseline = bounds.top() + px(self.size * (BASELINE - CAPITAL / 2.0) + font_size * CAPITAL / 2.0);
        for glyph in &line.glyphs {
            let at = point(bounds.left() + px(between(&glyph.at, *width) * font_size), baseline);
            let painted = match (glyph.emoji, glyph.other) {
                (true, Some(other)) => window.paint_emoji(at, other, glyph.id, px(font_size)),
                (_, other) => window.paint_glyph(at, other.unwrap_or(font), glyph.id, px(font_size), color),
            };
            debug_assert!(painted.is_ok(), "{painted:?}");
        }
    }
}
