//! One thing on the board: a picture or a button. A real NSButton, so VoiceOver knows it, that draws itself.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use objc2::{AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, rc::Retained, sel};
use objc2_app_kit::{
    NSAccessibility, NSAttributedStringNSExtendedStringDrawing, NSAttributedStringNSStringDrawing, NSBezierPath, NSButton, NSColor,
    NSCompositingOperation, NSEvent, NSFont, NSFontAttributeName, NSFontWeight, NSFontWeightMedium, NSFontWeightRegular,
    NSFontWeightSemibold, NSForegroundColorAttributeName, NSGradient, NSGraphicsContext, NSImage, NSImageSymbolConfiguration,
    NSLineBreakMode, NSMutableParagraphStyle, NSParagraphStyleAttributeName, NSStringDrawingOptions, NSTextAlignment, NSTrackingArea,
    NSTrackingAreaOptions, NSView, NSWorkspace,
};
use objc2_foundation::{NSAttributedString, NSDictionary, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString};
use objc2_quartz_core::{CAMediaTiming, CATransition, kCATransitionFade};

use super::{
    board::{BoardView, TILE_PICTURE},
    item::Row,
    thumb,
};
use crate::ask::Ask;

pub type Pick = Rc<dyn Fn(Ask)>;

const RADIUS: f64 = 8.0;
/// From the edge of a card to its words. They stand in line with those of the rows below.
const TEXT: f64 = 10.0;
/// Around the collection that is on, and as much again between it and the picture.
const RING: f64 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Card,
    Button,
    Heading,
    Link,
    Tile,
}

pub struct Held {
    kind: Kind,
    row: RefCell<Row>,
    picture: RefCell<Option<Retained<NSImage>>>,
    /// Stands in for a card's detail.
    said: RefCell<Option<String>>,
    is_under: Cell<bool>,
    pick: Pick,
}

define_class!(
    // SAFETY: what is overridden keeps NSButton's signatures, and nothing here implements Drop.
    #[unsafe(super(NSButton))]
    #[thread_kind = MainThreadOnly]
    #[name = "FreshcoatMenuPiece"]
    #[ivars = Held]
    pub struct Piece;

    // SAFETY: NSObjectProtocol has no safety requirements.
    unsafe impl NSObjectProtocol for Piece {}

    impl Piece {
        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _: NSRect) {
            self.draw();
        }

        // Or the menu's material shines through the pictures.
        #[unsafe(method(allowsVibrancy))]
        fn allows_vibrancy(&self) -> bool {
            false
        }

        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, _: &NSEvent) {
            self.under(true);
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _: &NSEvent) {
            self.under(false);
        }

        // Somebody pressed on the menu bar, moved here and let go. A press that began here never gets this far.
        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, _: &NSEvent) {
            if self.isEnabled() {
                self.pressed();
            }
        }

        #[unsafe(method(pressed:))]
        fn pressed_here(&self, _: Option<&NSButton>) {
            self.pressed();
        }
    }
);

impl Piece {
    pub fn new(kind: Kind, row: Row, pick: Pick, main: MainThreadMarker) -> Retained<Self> {
        let held = Held {
            kind,
            row: RefCell::new(row.clone()),
            picture: RefCell::default(),
            said: RefCell::default(),
            is_under: Cell::new(false),
            pick,
        };
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(10.0, 10.0));
        // SAFETY: the signature is NSButton's.
        let this: Retained<Self> = unsafe { msg_send![super(Self::alloc(main).set_ivars(held)), initWithFrame: frame] };
        this.setBordered(false);
        this.setWantsLayer(true);
        // SAFETY: it has the method, and a control doesn't keep its target alive.
        unsafe {
            this.setTarget(Some(&this));
            this.setAction(Some(sel!(pressed:)));
        }
        let options = NSTrackingAreaOptions::MouseEnteredAndExited
            | NSTrackingAreaOptions::ActiveAlways
            | NSTrackingAreaOptions::InVisibleRect
            | NSTrackingAreaOptions::EnabledDuringMouseDrag;
        // SAFETY: the owner is the view itself, which lets go of its areas when it goes.
        let area =
            unsafe { NSTrackingArea::initWithRect_options_owner_userInfo(NSTrackingArea::alloc(), frame, options, Some(&this), None) };
        this.addTrackingArea(&area);
        this.take(row);
        this
    }

    pub fn kind(&self) -> Kind {
        self.ivars().kind
    }

    fn take(&self, row: Row) {
        let own = self.ivars();
        *own.picture.borrow_mut() = row.picture.as_ref().and_then(|picture| thumb::image(picture, 0.0));
        let spoken = match (&row.detail, own.kind) {
            (Some(detail), Kind::Button) => detail.clone(),
            (Some(detail), _) => format!("{}, {detail}", row.title),
            (None, Kind::Tile) if row.is_on => format!("{}, on now", row.title),
            (None, _) => row.title.clone(),
        };
        self.setAccessibilityLabel(Some(&NSString::from_str(&spoken)));
        self.setTitle(&NSString::from_str(&row.title));
        self.setEnabled(row.act.is_some());
        *own.row.borrow_mut() = row;
        self.draw_again();
    }

    fn draw_again(&self) {
        let view: &NSView = self;
        view.setNeedsDisplay(true);
    }

    pub fn renew(&self, row: Row) {
        let is_other = self.ivars().row.borrow().title != row.title;
        if is_other && !NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion() {
            self.fade();
        }
        self.take(row);
    }

    fn fade(&self) {
        let Some(layer) = self.layer() else { return };
        let fade = CATransition::new();
        // SAFETY: the constant is there since macOS 10.5.
        fade.setType(unsafe { kCATransitionFade });
        fade.setDuration(0.22);
        layer.addAnimation_forKey(&fade, None);
    }

    /// What it does in full, while the pointer is on it.
    pub fn hint(&self) -> Option<String> {
        let own = self.ivars();
        let hints = own.kind == Kind::Button && own.is_under.get() && self.isEnabled();
        let row = own.row.borrow();
        row.detail.clone().filter(|detail| hints && *detail != row.title)
    }

    pub fn say(&self, said: Option<String>) {
        if self.ivars().said.replace(said.clone()) != said {
            self.draw_again();
        }
    }

    fn under(&self, is_under: bool) {
        self.ivars().is_under.set(is_under);
        self.draw_again();
        // SAFETY: the board owns its pieces, so it is there as long as they are.
        if let Some(board) = unsafe { self.superview() }.and_then(|view| view.downcast::<BoardView>().ok()) {
            board.hint();
        }
    }

    fn pressed(&self) {
        let own = self.ivars();
        let Some(act) = own.row.borrow().act.clone() else { return };
        // The buttons change the card above them, which is worth staying for. Everything else is a choice.
        if own.kind != Kind::Button
            && let Some(menu) = self.enclosingMenuItem().and_then(|item| unsafe { item.menu() })
        {
            menu.cancelTracking();
        }
        (own.pick)(act);
    }

    // Drawing ----------------------------------------------------------------------------------------------------------

    fn draw(&self) {
        let own = self.ivars();
        let (row, bounds) = (own.row.borrow(), self.bounds());
        let is_under = own.is_under.get() && self.isEnabled();
        match own.kind {
            Kind::Card => self.draw_card(&row, bounds, is_under),
            Kind::Button => self.draw_button(&row, bounds, is_under),
            Kind::Heading => {
                let words = words(&row.title, 11.0, semibold(), &NSColor::secondaryLabelColor(), NSTextAlignment::Left);
                line(&words, bounds);
            }
            Kind::Link => {
                let color = if is_under { NSColor::labelColor() } else { NSColor::secondaryLabelColor() };
                let words = words(&format!("{} ›", row.title), 11.0, semibold(), &color, NSTextAlignment::Right);
                line(&words, bounds);
            }
            Kind::Tile => {
                let place = NSRect::new(bounds.origin, NSSize::new(bounds.size.width, TILE_PICTURE));
                self.draw_picture(place, is_under, row.is_on);
                let is_clear = is_under || row.is_on;
                let color = NSColor::labelColor().colorWithAlphaComponent(if is_clear { 1.0 } else { 0.78 });
                let weight = if row.is_on { semibold() } else { regular() };
                let words = words(&row.title, 11.0, weight, &color, NSTextAlignment::Center);
                let low = TILE_PICTURE + 4.0;
                line(&words, NSRect::new(NSPoint::new(0.0, low), NSSize::new(bounds.size.width, bounds.size.height - low)));
            }
        }
    }

    /// `place` filled with the picture, whatever its proportions, and an edge around it.
    fn draw_picture(&self, place: NSRect, is_under: bool, is_on: bool) {
        let label = NSColor::labelColor();
        if is_on {
            let ring = rounded(inside(place, RING / 2.0), RADIUS - RING / 2.0);
            ring.setLineWidth(RING);
            label.setStroke();
            ring.stroke();
        }
        // Apart from its ring, which would be lost on a dark or a light picture.
        let (place, radius) = if is_on { (inside(place, 2.0 * RING), RADIUS - 2.0 * RING) } else { (place, RADIUS) };
        let path = rounded(place, radius);
        match &*self.ivars().picture.borrow() {
            Some(picture) => {
                let size = picture.size();
                let scale = (place.size.width / size.width).max(place.size.height / size.height);
                let part = NSSize::new(place.size.width / scale, place.size.height / scale);
                let from = NSRect::new(NSPoint::new((size.width - part.width) / 2.0, (size.height - part.height) / 2.0), part);
                NSGraphicsContext::saveGraphicsState_class();
                path.addClip();
                // SAFETY: there are no hints.
                unsafe {
                    picture.drawInRect_fromRect_operation_fraction_respectFlipped_hints(
                        place,
                        from,
                        NSCompositingOperation::SourceOver,
                        1.0,
                        true,
                        None,
                    )
                };
                NSGraphicsContext::restoreGraphicsState_class();
            }
            None => {
                label.colorWithAlphaComponent(0.08).setFill();
                path.fill();
            }
        }
        let (width, alpha) = if is_under { (1.5, 0.55) } else { (0.5, 0.18) };
        let edge = rounded(inside(place, width / 2.0), radius - width / 2.0);
        edge.setLineWidth(width);
        label.colorWithAlphaComponent(alpha).setStroke();
        edge.stroke();
    }

    fn draw_card(&self, row: &Row, bounds: NSRect, is_under: bool) {
        self.draw_picture(bounds, is_under, false);
        let has_picture = self.ivars().picture.borrow().is_some();
        let (high, wide) = (bounds.size.height, bounds.size.width);
        if has_picture {
            shade(bounds);
        }
        let (title, quiet) = if has_picture {
            (NSColor::whiteColor(), NSColor::colorWithWhite_alpha(1.0, 0.82))
        } else {
            (NSColor::labelColor(), NSColor::secondaryLabelColor())
        };
        let said = self.ivars().said.borrow();
        let detail = said.as_ref().or(row.detail.as_ref()).map(String::as_str).unwrap_or_default();
        let detail = wrapped(detail, 11.0, &quiet);
        let inner = wide - 2.0 * TEXT;
        // Two lines at most.
        let tall = tall(&detail, inner).min(28.0);
        let low = high - 10.0 - tall;
        lines(&detail, NSRect::new(NSPoint::new(TEXT, low), NSSize::new(inner, tall)));
        let title = words(&row.title, 15.0, semibold(), &title, NSTextAlignment::Left);
        line(&title, NSRect::new(NSPoint::new(TEXT, low - 20.0), NSSize::new(inner, 19.0)));
    }

    fn draw_button(&self, row: &Row, bounds: NSRect, is_under: bool) {
        let label = NSColor::labelColor();
        let pressed = self.isHighlighted();
        let (fill, ink) = if row.is_on {
            (
                if pressed {
                    0.7
                } else if is_under {
                    1.0
                } else {
                    0.88
                },
                NSColor::textBackgroundColor(),
            )
        } else {
            (
                if pressed {
                    0.24
                } else if is_under {
                    0.17
                } else {
                    0.09
                },
                label.clone(),
            )
        };
        let (fill, ink) = if self.isEnabled() { (fill, ink) } else { (0.05, NSColor::tertiaryLabelColor()) };
        label.colorWithAlphaComponent(fill).setFill();
        rounded(bounds, RADIUS).fill();
        let words = words(&row.title, 13.0, medium(), &ink, NSTextAlignment::Left);
        let wide = words.size().width.ceil();
        let sign = row.symbol.and_then(|name| symbol(name, &ink));
        let taken = sign.as_ref().map_or(0.0, |sign| sign.size().width + 5.0);
        let left = ((bounds.size.width - taken - wide) / 2.0).max(4.0).round();
        if let Some(sign) = sign {
            let size = sign.size();
            let place = NSRect::new(NSPoint::new(left, (bounds.size.height - size.height) / 2.0), size);
            let whole = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(0.0, 0.0));
            // SAFETY: there are no hints.
            unsafe {
                sign.drawInRect_fromRect_operation_fraction_respectFlipped_hints(
                    place,
                    whole,
                    NSCompositingOperation::SourceOver,
                    1.0,
                    true,
                    None,
                )
            };
        }
        let room = bounds.size.width - left - taken;
        line(&words, NSRect::new(NSPoint::new(left + taken, 0.0), NSSize::new(room, bounds.size.height)));
    }
}

fn symbol(name: &str, ink: &NSColor) -> Option<Retained<NSImage>> {
    let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(&NSString::from_str(name), None)?;
    let size = NSImageSymbolConfiguration::configurationWithPointSize_weight(12.0, medium());
    let look = size.configurationByApplyingConfiguration(&NSImageSymbolConfiguration::configurationWithHierarchicalColor(ink));
    image.imageWithSymbolConfiguration(&look)
}

/// Dark towards the bottom, so white words can be read on any picture.
fn shade(bounds: NSRect) {
    let dark = |alpha| NSColor::colorWithSRGBRed_green_blue_alpha(0.07, 0.06, 0.065, alpha);
    NSGraphicsContext::saveGraphicsState_class();
    rounded(bounds, RADIUS).addClip();
    // Whole points, or a line shows where the two parts meet.
    for (up, high, from, to) in [(84.0, 38.0, 0.0, 0.5), (46.0, 46.0, 0.5, 0.74)] {
        let place = NSRect::new(NSPoint::new(0.0, bounds.size.height - up), NSSize::new(bounds.size.width, high));
        if let Some(shade) = NSGradient::initWithStartingColor_endingColor(NSGradient::alloc(), &dark(from), &dark(to)) {
            shade.drawInRect_angle(place, 90.0);
        }
    }
    NSGraphicsContext::restoreGraphicsState_class();
}

fn inside(place: NSRect, by: f64) -> NSRect {
    let size = NSSize::new(place.size.width - 2.0 * by, place.size.height - 2.0 * by);
    NSRect::new(NSPoint::new(place.origin.x + by, place.origin.y + by), size)
}

fn rounded(place: NSRect, radius: f64) -> Retained<NSBezierPath> {
    NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(place, radius, radius)
}

// SAFETY of the three: the constants are there since macOS 10.11.
fn regular() -> NSFontWeight {
    unsafe { NSFontWeightRegular }
}
fn medium() -> NSFontWeight {
    unsafe { NSFontWeightMedium }
}
fn semibold() -> NSFontWeight {
    unsafe { NSFontWeightSemibold }
}

fn words(text: &str, size: f64, weight: NSFontWeight, ink: &NSColor, to: NSTextAlignment) -> Retained<NSAttributedString> {
    set(text, size, weight, ink, to, NSLineBreakMode::ByTruncatingTail)
}

fn wrapped(text: &str, size: f64, ink: &NSColor) -> Retained<NSAttributedString> {
    set(text, size, regular(), ink, NSTextAlignment::Left, NSLineBreakMode::ByWordWrapping)
}

fn set(
    text: &str,
    size: f64,
    weight: NSFontWeight,
    ink: &NSColor,
    to: NSTextAlignment,
    ends: NSLineBreakMode,
) -> Retained<NSAttributedString> {
    let style = NSMutableParagraphStyle::new();
    style.setAlignment(to);
    style.setLineBreakMode(ends);
    let font = NSFont::systemFontOfSize_weight(size, weight);
    // SAFETY: each value has the type its key asks for.
    unsafe {
        let look = NSDictionary::from_slices(
            &[NSFontAttributeName, NSForegroundColorAttributeName, NSParagraphStyleAttributeName],
            &[font.as_ref(), ink.as_ref(), style.as_ref()],
        );
        NSAttributedString::new_with_attributes(&NSString::from_str(text), &look)
    }
}

/// One line in the middle of `place`.
fn line(words: &NSAttributedString, place: NSRect) {
    let high = words.size().height.ceil();
    let y = place.origin.y + ((place.size.height - high) / 2.0).round();
    lines(words, NSRect::new(NSPoint::new(place.origin.x, y), NSSize::new(place.size.width, high)));
}

fn tall(words: &NSAttributedString, wide: f64) -> f64 {
    let size = NSSize::new(wide, 1000.0);
    words.boundingRectWithSize_options_context(size, NSStringDrawingOptions::UsesLineFragmentOrigin, None).size.height.ceil()
}

fn lines(words: &NSAttributedString, place: NSRect) {
    let options = NSStringDrawingOptions::UsesLineFragmentOrigin | NSStringDrawingOptions::TruncatesLastVisibleLine;
    words.drawWithRect_options_context(place, options, None);
}
