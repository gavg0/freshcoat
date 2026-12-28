//! Lucide icons, named after the SF Symbol they stand in for where that name is clear.

use bezel::icons::{self, glyph};
use gpui::{
    App, Bounds, Element, ElementId, GlobalElementId, Hitbox, InspectorElementId, LayoutId, Pixels, StyleRefinement, Styled, Svg,
    Transformation, Window, rems,
};

macro_rules! icons {
    ($($(#[$note:meta])* $name:ident = $glyph:ident $(, $solid:ident)?;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Icon { $($(#[$note])* $name),* }

        impl Icon {
            pub const ALL: &[Icon] = &[$(Icon::$name),*];

            fn drawing(self) -> icons::Icon {
                match self { $(Icon::$name => { let icon: icons::Icon = glyph::$glyph.into(); $(let icon = icon.$solid();)? icon })* }
            }
        }
    };
}

icons! {
    Plus = Plus;
    Minus = Minus;
    Checkmark = Check;
    CheckmarkCircle = CircleCheck;
    Xmark = X;
    Shuffle = Shuffle;
    Sun = Sun;
    Sunrise = Sunrise;
    Sunset = Sunset;
    Moon = Moon;
    MoonFill = Moon, solid;
    Sliders = SlidersHorizontal;
    Eye = Eye;
    EyeSlash = EyeOff;
    Ellipsis = Ellipsis;
    Photo = Image;
    Photos = Images;
    PhotoPlus = ImagePlus;
    ForwardEnd = SkipForward;
    PlayFill = Play, solid;
    PauseFill = Pause, solid;
    ChevronRight = ChevronRight;
    ChevronLeft = ChevronLeft;
    ChevronDown = ChevronDown;
    ChevronUp = ChevronUp;
    ArrowRight = ArrowRight;
    ArrowLeft = ArrowLeft;
    ArrowDown = ArrowDown;
    ArrowUp = ArrowUp;
    ArrowLeftRight = ArrowLeftRight;
    Return = CornerDownLeft;
    Undo = Undo2;
    Redo = Redo2;
    Again = RotateCw;
    Grid = Grid3x3;
    MagnifyingGlass = Search;
    Location = MapPin;
    CloudSlash = CloudOff;
    Warning = TriangleAlert;
    Info = Info;
    Display = Monitor;
    Crop = Crop;
    Resize = Scaling;
    /// To the whole window.
    Large = Maximize2;
    Gear = Settings;
    Timer = Timer;
    Clock = Clock;
    Trash = Trash;
    Folder = Folder;
    FolderPlus = FolderPlus;
    Pencil = Pencil;
    Copy = Copy;
    Link = Link;
    Lock = Lock;
    LockOpen = LockOpen;
    Layers = Layers;
    Type = Type;
    Palette = Palette;
    Pipette = Pipette;
    /// Out of the app into a file: SF's `square.and.arrow.up`.
    Export = Share;
    /// SF's `delete.left`.
    Backspace = Delete;
    Droplet = Droplet;
    Sparkles = Sparkles;
    Grip = GripVertical;
    AlignLeft = TextAlignStart;
    AlignCenter = TextAlignCenter;
    AlignRight = TextAlignEnd;
}

/// `size` is that of the square around it. An SF Symbol of 13 points matches 16 here. The colour is that of the text around
/// it, unless it is given one.
pub fn icon(icon: Icon, size: f32) -> Symbol {
    Symbol(icons::icon(icon.drawing()).size(rems(size / 16.0)))
}

/// An icon. gpui's own `Svg` paints nothing without a colour of its own.
pub struct Symbol(Svg);

impl Symbol {
    pub fn with_transformation(self, transformation: Transformation) -> Self {
        Self(self.0.with_transformation(transformation))
    }
}

impl Styled for Symbol {
    fn style(&mut self) -> &mut StyleRefinement {
        self.0.style()
    }
}

impl Element for Symbol {
    type RequestLayoutState = ();
    type PrepaintState = Option<Hitbox>;

    fn id(&self) -> Option<ElementId> {
        self.0.id()
    }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        self.0.source_location()
    }
    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        self.0.request_layout(id, inspector, window, cx)
    }
    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        layout: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Hitbox> {
        self.0.prepaint(id, inspector, bounds, layout, window, cx)
    }
    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        layout: &mut (),
        hitbox: &mut Option<Hitbox>,
        window: &mut Window,
        cx: &mut App,
    ) {
        // Only now: the text around it may have another colour under the mouse.
        let around = window.text_style().color;
        self.0.style().text.color.get_or_insert(around);
        self.0.paint(id, inspector, bounds, layout, hitbox, window, cx);
    }
}
